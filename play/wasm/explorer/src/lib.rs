//! The engine for a person who looks at a position in a browser: public code only, and the networks come as files, so nothing in here
//! is private. `play/explorer.js` runs it in a thread of its own and says how the two talk to the page.
//!
//! A search does not end by itself before the position is solved. Every few milliseconds it calls `rest`, which shows what has been
//! found and says whether to stop. Where the browser can suspend a module, messages are read during that call; elsewhere the search is
//! told to stop, and goes on where it was with the next `analyse`.
use shashki::engine::{Analysis, Line, Study, Wanted, Worth};
use shashki::eval::ends::plies;
use shashki::score::{MAX_PLY, METHOD, TABLE_WIN, WIN, is_decisive};
use shashki::{Engine, Limits, Move, Network, Options, Position, game};
use std::cell::{Cell, RefCell};
use std::fmt::Write;
use std::sync::Arc;

#[link(wasm_import_module = "page")]
unsafe extern "C" {
    /// The time in milliseconds.
    safe fn now() -> f64;
    /// Hands over the newest text, see `written`, and the positions of this call, and says with 1 that the search is to stop.
    safe fn rest(text: *const u8, length: usize, nodes: f64) -> u32;
}

/// So long, in milliseconds, a search goes on between two calls of `rest`.
const PATIENCE: f64 = 15.0;
/// Up to so many pieces the network for endings says how long a win takes, `Options::end_pieces`.
const MEASURED: u32 = 5;
/// The least that a win is worth which is no proof yet: by a principle, by the network for endings, or by a set-up that wins and is
/// to be reached first.
const METHODS: i32 = METHOD - MAX_PLY as i32;
/// So many positions keep what was found, those looked at last: a whole game and the ways off it. One takes about 20 KB.
const KEPT: usize = 1000;

/// A position, and what was found there.
#[derive(Default)]
struct Place {
    /// The FEN and the moves after it: the ones before a position count, as it may come back.
    name: String,
    root: Option<Position>,
    also: Option<Move>,
    study: Option<Study>,
    /// The value of every move at each finished depth.
    past: Vec<(u32, Vec<Worth>)>,
    /// The newest text, see `written`.
    text: String,
}

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static NETWORKS: RefCell<[Option<Arc<Network>>; 2]> = const { RefCell::new([None, None]) };
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    /// The position that the engine is at, and the others, the last one at the end.
    static HERE: RefCell<Place> = RefCell::new(Place::default());
    static OTHERS: RefCell<Vec<Place>> = const { RefCell::new(Vec::new()) };
    /// The text that `past` has made.
    static PAST: RefCell<String> = const { RefCell::new(String::new()) };
    /// The time of the last call of `rest`.
    static RESTED: Cell<f64> = const { Cell::new(0.0) };
}

/// Room for so many bytes, for the next call that reads them.
#[unsafe(no_mangle)]
pub extern "C" fn input(length: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|input| {
        input.clear();
        input.resize(length, 0);
        input.as_mut_ptr()
    })
}

/// Takes the input as a network: number 0 is for all positions, number 1 for endings. False if it is none.
#[unsafe(no_mangle)]
pub extern "C" fn network(number: usize) -> bool {
    let network = Network::from_bytes(&INPUT.take()).ok().map(Arc::new);
    let good = network.is_some();
    NETWORKS.with_borrow_mut(|networks| networks[number] = network);
    good
}

/// Makes an engine with a table of so many KiB from the two networks. False if there is no memory for it: a smaller one may do.
/// `sharp` asks for the search that looks closer at sacrifices, where the engine has one.
#[unsafe(no_mangle)]
pub extern "C" fn open(table: usize, sharp: bool) -> bool {
    // The old one goes first, so that its memory is there for the new one.
    ENGINE.set(None);
    HERE.set(Place::default());
    OTHERS.set(Vec::new());
    let Some([first, endings]) = NETWORKS.with_borrow(|[a, b]| Some([a.clone()?, b.clone()?])) else { return false };
    let mut options = Options { hash_kb: table, ..Options::default() }.champion6(first, endings);
    // An engine that knows no such search says so and is as it was.
    options.params.set("analysis", sharp as i32);
    let engine = Engine::new(&options).ok();
    let good = engine.is_some();
    ENGINE.set(engine);
    good
}

/// Sets the position from the input: a FEN and the moves after it, one in each line. After an empty line there may be a move of the
/// position that is to have a line as well. What is known about the position is the output then. 0 if it cannot be read, 1 if there is
/// something to find, and 2 if the game is over.
#[unsafe(no_mangle)]
pub extern "C" fn position() -> u32 {
    let read = |input: &[u8]| {
        let input = std::str::from_utf8(input).ok()?;
        let (name, also) = input.split_once("\n\n").unwrap_or((input, ""));
        let mut lines = name.lines();
        let mut history = vec![lines.next()?.parse::<Position>().ok()?];
        let mut moves = Vec::new();
        for line in lines {
            let p = history.last()?;
            let m = p.parse_move(line).ok()?;
            moves.push(m);
            history.push(p.make(m));
        }
        let root = *history.last()?;
        let also = if also.is_empty() { None } else { Some(root.parse_move(also).ok()?) };
        ENGINE.with_borrow_mut(|engine| {
            let engine = engine.as_mut()?;
            let mut last = HERE.take();
            last.study = engine.leave();
            OTHERS.with_borrow_mut(|others| {
                if last.study.is_some() {
                    others.push(last);
                }
                let known = others.iter().position(|place| place.name == name);
                let mut place = known.map_or_else(|| Place { name: name.into(), ..Place::default() }, |i| others.remove(i));
                if others.len() >= KEPT {
                    others.remove(0);
                }
                engine.set_position(history[0], &moves);
                if let Some(study) = place.study.take() {
                    engine.resume(study);
                }
                (place.root, place.also) = (Some(root), also);
                HERE.set(place);
            });
            Some(())
        })?;
        Some(if game::result(&history).is_some() { 2 } else { 1 })
    };
    INPUT.with_borrow(|input| read(input)).unwrap_or(0)
}

/// Looks for the best moves of the position, as many as `lines`, or goes on with that, down to `depth`. `every` asks for the value of
/// every move. 0 if it was stopped, 1 if the position is solved, 2 at the largest depth that the engine has, and 3 at `depth`.
#[unsafe(no_mangle)]
pub extern "C" fn analyse(lines: usize, depth: u32, every: bool) -> u32 {
    fn asked(nodes: u64) -> bool {
        if now() - RESTED.get() < PATIENCE {
            return false;
        }
        // Whoever is called may read more, but not write.
        let stop = HERE.with_borrow(|here| rest(here.text.as_ptr(), here.text.len(), nodes as f64)) != 0;
        RESTED.set(now());
        stop
    }
    RESTED.set(now());
    ENGINE.with_borrow_mut(|engine| {
        let Some(engine) = engine else { return 0 };
        let mut wanted = Wanted::from(lines);
        (wanted.also, wanted.every) = (HERE.with_borrow(|here| here.also), every);
        let limits = Limits { ask: Some(asked), ..Limits::depth(depth) };
        let mut write = |found: &Analysis| {
            HERE.with_borrow_mut(|here| {
                let Some(root) = here.root else { return };
                written(&mut here.text, found, &root);
                if here.past.last().map_or(0, |(depth, _)| *depth) < found.depth {
                    here.past.push((found.depth, found.all.clone()));
                }
            });
        };
        let found = engine.analyse(wanted, &limits, &mut write);
        write(&found);
        if found.solved {
            1
        } else if found.depth as usize >= MAX_PLY - 1 {
            2
        } else if found.depth >= depth && wanted.also.is_none_or(|m| found.lines.iter().any(|line| line.pv[0] == m)) {
            3
        } else {
            0
        }
    })
}

/// Where the newest text about the position is, and how long; none if nothing is known.
#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    HERE.with_borrow(|here| here.text.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn length() -> usize {
    HERE.with_borrow(|here| here.text.len())
}

/// Writes what every move was worth at the finished depths after `told`, for `past_output`. The length. `rest` may call it.
#[unsafe(no_mangle)]
pub extern "C" fn past(told: u32) -> usize {
    PAST.with_borrow_mut(|text| {
        text.clear();
        text.push('[');
        HERE.with_borrow(|here| {
            let Some(root) = &here.root else { return };
            for (depth, all) in here.past.iter().filter(|(depth, _)| *depth > told) {
                let _ = write!(text, "{}{{\"depth\":{depth},\"all\":", if text.len() > 1 { "," } else { "" });
                valued(text, all, root);
                text.push('}');
            }
        });
        text.push(']');
        text.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn past_output() -> *const u8 {
    PAST.with_borrow(|text| text.as_ptr())
}

fn written(text: &mut String, found: &Analysis, root: &Position) {
    text.clear();
    let _ = write!(text, "{{\"depth\":{},\"nodes\":{},\"at\":[{},", found.depth, found.nodes, found.searched);
    let _ = write!(text, "{}],\"lines\":[", root.legal_moves().len());
    for (i, line) in found.lines.iter().enumerate() {
        text.push_str(if i > 0 { ",{" } else { "{" });
        described(text, line, root);
        text.push('}');
    }
    text.push_str("],\"all\":");
    valued(text, &found.all, root);
    text.push('}');
}

/// The value of each move, without its line.
fn valued(text: &mut String, all: &[Worth], root: &Position) {
    text.push('[');
    for (i, worth) in all.iter().enumerate() {
        let _ = write!(text, "{}{{\"move\":\"{}\",", if i > 0 { "," } else { "" }, root.move_text(worth.mv));
        value(text, (worth.score, worth.depth), root);
        text.push_str(if worth.most { ",\"most\":true}" } else { "}" });
    }
    text.push(']');
}

fn value(text: &mut String, (score, depth): (i32, u32), root: &Position) {
    let (size, sign) = (score.abs(), score.signum());
    let (kind, shown) = if is_decisive(score) {
        ("win", sign * (if size > TABLE_WIN { WIN } else { TABLE_WIN } - size))
    } else {
        (if size >= METHODS { "method" } else { "cp" }, score)
    };
    let _ = write!(text, "\"kind\":\"{kind}\",\"score\":{shown},\"depth\":{depth}");
    // With more pieces a principle may have spoken, and that counts no plies.
    if kind == "method"
        && root.board.piece_count() <= MEASURED
        && let Some(plies) = plies(score)
    {
        let _ = write!(text, ",\"plies\":{}", sign * plies as i32);
    }
}

fn described(text: &mut String, line: &Line, root: &Position) {
    value(text, (line.score, line.depth), root);
    let mut p = *root;
    for (i, &m) in line.pv.iter().enumerate() {
        let name = p.move_text(m);
        if i == 0 {
            let _ = write!(text, ",\"move\":\"{name}\",\"pv\":[");
        } else {
            text.push(',');
        }
        let _ = write!(text, "\"{name}\"");
        p = p.make(m);
    }
    text.push(']');
}
