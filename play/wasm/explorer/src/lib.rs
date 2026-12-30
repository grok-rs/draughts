//! The engine for a person who looks at a position in a browser: public code only, and the networks come as files, so nothing in here
//! is private. `play/explorer.js` runs it in a thread of its own and says how the two talk to the page.
//!
//! A search does not end by itself before the position is solved. Every few milliseconds it calls `rest`, which shows what has been
//! found and says whether to stop. Where the browser can suspend a module, messages are read during that call; elsewhere the search is
//! told to stop, and goes on where it was with the next `analyse`.
use shashki::engine::{Analysis, Line};
use shashki::eval::ends::plies;
use shashki::score::{MAX_PLY, METHOD, TABLE_WIN, WIN, is_decisive};
use shashki::{Engine, Limits, Network, Options, Position, game};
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

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static NETWORKS: RefCell<[Option<Arc<Network>>; 2]> = const { RefCell::new([None, None]) };
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    /// What was found last, and the time of the last call of `rest`.
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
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
    let Some([first, endings]) = NETWORKS.with_borrow(|[a, b]| Some([a.clone()?, b.clone()?])) else { return false };
    let mut options = Options { hash_kb: table, ..Options::default() }.champion6(first, endings);
    // An engine that knows no such search says so and is as it was.
    options.params.set("analysis", sharp as i32);
    let engine = Engine::new(&options).ok();
    let good = engine.is_some();
    ENGINE.set(engine);
    good
}

/// Sets the position from the input: a FEN and the moves after it, one in each line. 0 if it cannot be read, 1 if there is something to
/// find, and 2 if the game is over.
#[unsafe(no_mangle)]
pub extern "C" fn position() -> u32 {
    let read = |input: &[u8]| {
        let mut lines = std::str::from_utf8(input).ok()?.lines();
        let mut history = vec![lines.next()?.parse::<Position>().ok()?];
        let mut moves = Vec::new();
        for line in lines {
            let p = history.last()?;
            let m = p.parse_move(line).ok()?;
            moves.push(m);
            history.push(p.make(m));
        }
        ENGINE.with_borrow_mut(|engine| engine.as_mut().map(|engine| engine.set_position(history[0], &moves)))?;
        Some(if game::result(&history).is_some() { 2 } else { 1 })
    };
    OUTPUT.with_borrow_mut(String::clear);
    INPUT.with_borrow(|input| read(input)).unwrap_or(0)
}

/// Looks for the best moves of the position, as many as `lines`, or goes on with that. 0 if it was stopped, 1 if the position is solved,
/// and 2 at the largest depth that the engine has.
#[unsafe(no_mangle)]
pub extern "C" fn analyse(lines: usize) -> u32 {
    fn asked(nodes: u64) -> bool {
        if now() - RESTED.get() < PATIENCE {
            return false;
        }
        let stop = OUTPUT.with_borrow(|text| rest(text.as_ptr(), text.len(), nodes as f64)) != 0;
        RESTED.set(now());
        stop
    }
    RESTED.set(now());
    ENGINE.with_borrow_mut(|engine| {
        let Some(engine) = engine else { return 0 };
        let root = *engine.position();
        let limits = Limits { ask: Some(asked), ..Limits::default() };
        let mut write = |found: &Analysis| OUTPUT.with_borrow_mut(|text| written(text, found, &root));
        let found = engine.analyse(lines, &limits, &mut write);
        write(&found);
        if found.solved {
            1
        } else if found.depth as usize >= MAX_PLY - 1 {
            2
        } else {
            0
        }
    })
}

/// Where the text of the last `analyse` is, and how long.
#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with_borrow(|text| text.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn length() -> usize {
    OUTPUT.with_borrow(String::len)
}

fn written(text: &mut String, found: &Analysis, root: &Position) {
    text.clear();
    let _ = write!(text, "{{\"depth\":{},\"nodes\":{},\"lines\":[", found.depth, found.nodes);
    for (i, line) in found.lines.iter().enumerate() {
        text.push_str(if i > 0 { ",{" } else { "{" });
        described(text, line, root);
        text.push('}');
    }
    text.push_str("]}");
}

fn described(text: &mut String, line: &Line, root: &Position) {
    let (size, sign) = (line.score.abs(), line.score.signum());
    let (kind, score) = if is_decisive(line.score) {
        ("win", sign * (if size > TABLE_WIN { WIN } else { TABLE_WIN } - size))
    } else {
        (if size >= METHODS { "method" } else { "cp" }, line.score)
    };
    let _ = write!(text, "\"kind\":\"{kind}\",\"score\":{score},\"depth\":{}", line.depth);
    // With more pieces a principle may have spoken, and that counts no plies.
    if kind == "method"
        && root.board.piece_count() <= MEASURED
        && let Some(plies) = plies(line.score)
    {
        let _ = write!(text, ",\"plies\":{}", sign * plies as i32);
    }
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
