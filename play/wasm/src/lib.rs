//! Stateless single-threaded WebAssembly entry point for a private Node function.
//! Requests contain a FEN and zero or more legal moves, separated by newlines.
use shashki::board::{Black, White};
use shashki::eval::endgame::weaker;
use shashki::params::Params;
use shashki::{Engine, Info, Limits, Move, Network, Options, Position, Scale, game, score};
use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock};

/// A network, read when it is first asked for. It stays for the requests that
/// come after in the same instance, and so do some engines, see `KEPT`. No answer
/// depends on those before it.
struct Net {
    bytes: &'static [u8],
    read: OnceLock<Arc<Network>>,
}

impl Net {
    const fn new(bytes: &'static [u8]) -> Net {
        Net { bytes, read: OnceLock::new() }
    }

    fn get(&self) -> Option<Arc<Network>> {
        if self.read.get().is_none() {
            let network = Network::from_static(self.bytes).ok()?;
            let _ = self.read.set(network.into());
        }
        self.read.get().cloned()
    }
}

static NET: Net = Net::new(include_bytes!("../../../shashki/nets/web-champion.bin"));
/// For endings: it says whether one side wins, and how long that takes.
static ENDINGS: Net = Net::new(include_bytes!("../../../shashki/nets/web-endings.bin"));
/// Champions 1 to 5.
static OLDER: [Net; 5] = [
    Net::new(include_bytes!("../../../shashki/nets/bots/champion1.bin")),
    Net::new(include_bytes!("../../../shashki/nets/bots/champion2.bin")),
    Net::new(include_bytes!("../../../shashki/nets/bots/champion3.bin")),
    Net::new(include_bytes!("../../../shashki/nets/bots/champion4.bin")),
    Net::new(include_bytes!("../../../shashki/nets/bots/champion5-plus.bin")),
];

/// Somebody to play against. How much a bot may search is written here and
/// nowhere else, so no request can ask for more.
struct Bot {
    /// `None` is the hand-written evaluation.
    net: Option<&'static Net>,
    /// For a move in its usual time, and when it is asked to think for about one second or two, `times` in bots.mjs. The two
    /// weakest are weak because they look at so little, so more time changes nothing for them.
    nodes: [u64; 3],
    style: Style,
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Plain,
    /// Endgames by principle. They were written after champion 5, so the bots
    /// before it play without.
    Principles,
    /// Also what champion 6 brought: more nodes for a move that is in doubt, and
    /// a network of its own for endings.
    Champion6,
    /// The same with a second look for sacrifices that the search has missed, and with the network for endings asked from every
    /// root. For searches of `LOOKS` nodes and more, see `champion`.
    SecondLook,
    /// The same for somebody who asks what is in a position. It finds sacrifices
    /// sooner and would play worse, see `Params::analysis`.
    Analysis,
}

/// From so many nodes on champion 6.1 takes a second look. With 500,000 it was +2.1 ± 1.2 Elo stronger in 6,000 games and won more of
/// 64 hidden wins (31 December 2026). With 100,000 the look is too short to find much, and nobody has measured it.
const LOOKS: u64 = 500_000;

/// When a bot is asked to think longer, its nodes take about that time on average. A move in doubt and an ending can take several
/// times as long, and after ten seconds the server ends the function: the same question would be asked again, for ever. So after
/// this many times what was asked for, the search ends with the best move so far.
const PATIENCE: f64 = 2.0;

#[cfg(target_family = "wasm")]
#[link(wasm_import_module = "host")]
unsafe extern "C" {
    /// The time in milliseconds, from any beginning.
    safe fn now() -> f64;
}
#[cfg(not(target_family = "wasm"))]
fn now() -> f64 {
    static BEGIN: OnceLock<std::time::Instant> = OnceLock::new();
    BEGIN.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// For `Limits::ask`.
fn late(_: u64) -> bool {
    now() >= UNTIL.get()
}

/// How champion 6.1 plays with so many nodes.
const fn champion(nodes: u64) -> Style {
    if nodes >= LOOKS { Style::SecondLook } else { Style::Champion6 }
}

/// The weakest first, in the order of bots.mjs.
static BOTS: [Bot; 9] = [
    Bot { net: None, nodes: [60; 3], style: Style::Plain },
    Bot { net: None, nodes: [600; 3], style: Style::Plain },
    Bot { net: None, nodes: [25_000, 4_800_000, 9_600_000], style: Style::Plain },
    Bot { net: Some(&OLDER[0]), nodes: [25_000, 3_300_000, 6_600_000], style: Style::Plain },
    Bot { net: Some(&OLDER[1]), nodes: [25_000, 2_900_000, 5_800_000], style: Style::Plain },
    Bot { net: Some(&OLDER[2]), nodes: [25_000, 2_900_000, 5_800_000], style: Style::Plain },
    Bot { net: Some(&OLDER[3]), nodes: [25_000, 2_900_000, 5_800_000], style: Style::Plain },
    Bot { net: Some(&OLDER[4]), nodes: [100_000, 1_500_000, 3_000_000], style: Style::Principles },
    Bot { net: Some(&NET), nodes: [100_000, 1_050_000, 2_100_000], style: Style::Champion6 },
];

/// What an engine was made with: its network, whether it has the one for endings
/// too, its style, and `pace`.
type Kind = (Option<*const Net>, bool, Style, bool);
/// What champion 6 needs on the front page: with a single move or a choice, and
/// with the network for endings or without; the same two with a second look, which always has that network. And one for Explore.
/// Each takes 6 to 9 MB.
const MOST_KEPT: usize = 7;

/// The nodes for Explore: for the position itself, for each of its moves, and for all moves together, as there can be 70.
/// `Params::pace` makes a quarter of it when nothing is in doubt and twice as many when much is. On 216 positions from
/// games that was 224,000 altogether and 517,000 at most.
const WHOLE: u64 = 150_000;
const EACH: u64 = 10_000;
const MOVES: u64 = 200_000;

const SIZE: usize = 32768;
thread_local! {
    /// Engines of earlier requests, the one asked last at the end. `new_game` empties
    /// all that an answer could depend on. What the networks said about boards stays,
    /// for that is always true, and questions about one game meet many of the same
    /// boards: 5 to 25% less work, more where both sides of a game are asked about.
    /// The bots before champion 5 remember nothing of the kind, so they are not here.
    static KEPT: RefCell<Vec<(Kind, Engine)>> = const { RefCell::new(Vec::new()) };
    /// When the search of a bot that thinks longer has to end.
    static UNTIL: Cell<f64> = const { Cell::new(0.0) };
    static INPUT: RefCell<[u8;SIZE]> = const { RefCell::new([0;SIZE]) };
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn input() -> *mut u8 {
    INPUT.with_borrow_mut(|buf| buf.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with_borrow(|s| s.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn run(len: usize, nodes: u32) -> usize {
    answer(len, |request| solve(request, nodes))
}

/// The move of a bot by its number in `BOTS`, the depth and the nodes it took. `time` is a place in `Bot::nodes`,
/// and for all but the first that many seconds.
#[unsafe(no_mangle)]
pub extern "C" fn think(len: usize, bot: usize, time: usize) -> usize {
    answer(len, |request| {
        let bot = BOTS.get(bot)?;
        let (history, moves) = replay(request)?;
        if game::result(&history).is_some() {
            return None;
        }
        let nodes = *bot.nodes.get(time)?;
        let style = if bot.style == Style::Champion6 { champion(nodes) } else { bot.style };
        UNTIL.set(now() + time as f64 * 1000.0 * PATIENCE);
        let ask: Option<fn(u64) -> bool> = if time > 0 { Some(late) } else { None };
        let limits = Limits { until_won: true, ask, ..Limits::nodes(nodes) };
        let info = lent(history[0], &moves, bot.net, style, |engine| engine.go(&limits, |_| {}))?;
        Some(format!("{}\n{}\n{}", history.last()?.move_text(info.best()?), info.depth, info.nodes))
    })
}

/// For Explore: a line for each move of the position, in the order of `solve`, with its worth to the side that answers it,
/// a score and the kind of it. Where a move ends the game, they mean nothing.
///
/// First comes one search of the position itself. It compares the moves and looks deepest where that matters. What it has
/// learned stays in the table, so a short search will do for each of the other moves. With 25,000 nodes for every move and
/// nothing else, which is as much work, a sacrifice that wins in the end read as the loss of three men (`BOYKO` below). Of
/// 453 hard wins the winning move came first in 91% instead of 87, and with a score of 300 or more in 62% instead of 21.
#[unsafe(no_mangle)]
pub extern "C" fn explore(len: usize) -> usize {
    answer(len, |request| {
        let (history, mut moves) = replay(request)?;
        if game::result(&history).is_some() {
            return None;
        }
        let (start, p) = (history[0], *history.last()?);
        let legal = p.legal_moves();
        let each = EACH.min(MOVES / legal.len() as u64);
        let worth = lent(start, &moves.clone(), Some(&NET), Style::Analysis, |engine| {
            let whole = go(engine, WHOLE);
            // The position after a move is a ply nearer to a win than the one before it.
            let best = -(whole.score + score::per_ply(whole.score));
            legal
                .iter()
                .map(|&m| {
                    if whole.best() == Some(m) {
                        return best;
                    }
                    moves.push(m);
                    engine.set_position(start, &moves);
                    moves.pop();
                    let said = go(engine, each).score;
                    // The longer search found no better move, so this one only looks better. A win or a loss does not.
                    if said < best && !score::is_decisive(said) { best + !score::is_decisive(best) as i32 } else { said }
                })
                .collect::<Vec<_>>()
        })?;
        let line = |score| {
            let (shown, kind) = shown(score);
            format!("{shown} {kind}")
        };
        Some(worth.into_iter().map(line).collect::<Vec<_>>().join("\n"))
    })
}

/// Writes what `work` makes of the request to the output. The length, 0 if
/// there is no answer.
fn answer(len: usize, work: impl FnOnce(&str) -> Option<String>) -> usize {
    let result = INPUT.with_borrow(|buf| work(std::str::from_utf8(buf.get(..len)?).ok()?));
    OUTPUT.with_borrow_mut(|out| {
        *out = result.unwrap_or_default();
        out.len()
    })
}

/// The size of the search for `p`. With few pieces a search is quick, and a won
/// ending has to be won. `lab/exam`, `men`, against a perfect defender, with the
/// network endnet-300-75: king and two men against king and man fail in 6 of 100
/// games at 100,000 nodes; three pieces against king and man in 2 of 175 at
/// 3,200,000. Small searches stay small, for they are asked for to be quick.
fn enough(p: &Position, nodes: u32) -> u64 {
    let least = match p.board.occupied().count_ones() {
        _ if nodes < 100_000 => 0,
        ..=5 => 3_200_000,
        6..=7 => 1_600_000,
        _ => 0,
    };
    nodes.max(least) as u64
}

/// All positions of the game in a request, and its moves.
fn replay(request: &str) -> Option<(Vec<Position>, Vec<Move>)> {
    let mut lines = request.lines();
    let start: Position = lines.next()?.parse().ok()?;
    let mut history = vec![start];
    let mut p = start;
    let mut moves = Vec::new();
    for line in lines {
        if moves.len() >= 512 || game::draw(&history).is_some() {
            return None;
        }
        let m = p.parse_move(line).ok()?;
        moves.push(m);
        p = p.make(m);
        history.push(p);
    }
    Some((history, moves))
}

fn search(start: Position, moves: &[Move], net: Option<&'static Net>, style: Style, nodes: u64) -> Option<Info> {
    lent(start, moves, net, style, |engine| go(engine, nodes))
}

fn go(engine: &mut Engine, nodes: u64) -> Info {
    engine.go(&Limits { until_won: true, ..Limits::nodes(nodes) }, |_| {})
}

/// Lets `work` have an engine at this position, which has learned nothing yet.
fn lent<T>(
    start: Position,
    moves: &[Move],
    net: Option<&'static Net>,
    style: Style,
    work: impl FnOnce(&mut Engine) -> T,
) -> Option<T> {
    let mut params = Params::default();
    let mut end_network = None;
    let mut choice = true;
    let look = style == Style::SecondLook;
    if let Style::Champion6 | Style::SecondLook | Style::Analysis = style {
        let p = moves.iter().fold(start, |p, &m| p.make(m));
        let analysis = style == Style::Analysis;
        // With `pace` a search ends at depth 1 when there is one move. That is
        // enough to play it, but whoever asks for its score needs more: a
        // sacrifice that wins would read as a loss.
        choice = analysis || p.legal_moves().len() > 1;
        params.set("pace", choice as i32);
        params.set("soft_pieces", 24);
        params.set("analysis", analysis as i32);
        params.set("second_look", if look { 25 } else { 0 });
        // Only endings of up to five pieces ask it, and of six with a weaker
        // side, so the others need not wait for it. An analysis and a second look ask always.
        if analysis || look || p.board.piece_count() <= 5 || weaker::<White>(&p.board) || weaker::<Black>(&p.board) {
            end_network = Some(ENDINGS.get()?);
        }
    }
    let kind = (net.map(std::ptr::from_ref), end_network.is_some(), style, choice);
    let kept = KEPT.with_borrow_mut(|all| all.iter().position(|(k, _)| *k == kind).map(|i| all.remove(i).1));
    let mut engine = if let Some(mut engine) = kept {
        engine.new_game();
        engine
    } else {
        let network = match net {
            Some(net) => Some(net.get()?),
            None => None,
        };
        Engine::new(&Options {
            network,
            end_network,
            end_scale: Scale { cap: 110, ..Scale::default() },
            end_weaker: !look,
            end_stronger: true,
            // Three kings win sooner by the network than by Petrov's triangle.
            end_triangle: false,
            params,
            threads: 1,
            hash_kb: 4096,
            endgame: style != Style::Plain,
            ..Options::default()
        })
        .ok()?
    };
    engine.set_position(start, moves);
    let found = work(&mut engine);
    if style != Style::Plain {
        KEPT.with_borrow_mut(|all| {
            if all.len() == MOST_KEPT {
                all.remove(0);
            }
            all.push((kind, engine));
        });
    }
    Some(found)
}

fn solve(request: &str, nodes: u32) -> Option<String> {
    let (history, moves) = replay(request)?;
    let (start, p) = (history[0], *history.last()?);
    let result = game::result(&history).unwrap_or("*");
    if nodes == 0 {
        let legal = p.legal_moves().into_iter().map(|m| p.move_text(m)).collect::<Vec<_>>().join(" ");
        return Some(format!("{p}\n{result}\n{legal}"));
    }
    if result != "*" || nodes > 500_000 {
        return None;
    }
    // Endgames by principle, such as Petrov's triangle, instead of tables.
    let info = search(start, &moves, Some(&NET), champion(nodes as u64), enough(&p, nodes))?;
    let (shown, kind) = shown(info.score);
    Some(format!("{}\n{}\n{shown}\n{kind}", p.move_text(info.best()?), info.depth))
}

/// A score as the page gets it, and of what kind it is.
fn shown(score: i32) -> (i32, &'static str) {
    if score::is_decisive(score) {
        // A win counts plies, as in the protocol of the engine.
        ((score::WIN - score.abs()) * score.signum(), "win")
    } else if score.abs() >= shashki::eval::endgame::WON {
        (score, "method")
    } else {
        (score, "cp")
    }
}

/// check-native.py compares the module with this same code, so a wrong setting would be on both sides there. Here the
/// other side is written out once more, with the networks by the names of their files.
#[cfg(test)]
mod tests {
    use super::*;

    /// An opening, a game, and endings: four with a stronger side, one of them with three kings against one, where
    /// Petrov's triangle is an answer, too. Each has a choice of moves, because with a single one the site does not search.
    const POSITIONS: [&str; 6] = [
        "W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8",
        "W:Wa3,c3,b2,d2,f2,e3,g3,Kh2:Ba7,b8,c7,d6,e7,f6,h6",
        "W:WKa1,Kc1,Ke1:BKh8",
        "W:WKa1,c3,Ke1:Bh6,Kb8",
        "W:WKa1,c3,Ke1,g1:Bh6,Kb8",
        "B:WKa1,c3,g3:BKb8,f6",
    ];
    /// By Sergey Boyko, https://64-100.com/kudesnik-kombinatsiy. Only 2.c1-b2 wins now: White gives four men for one
    /// and the new king, and then every move of Black loses. 2.f4-g5 looks natural and is a draw.
    const BOYKO: &str = "W:Wa1,c1,g1,h2,a3,e3,g3,f4,a5:Bd2,h6,a7,c7,e7,g7,b8,h8\ng1-f2\nd2-e1";

    fn plain(file: Option<&str>) -> Options {
        Options { hash_kb: 4096, network: file.map(read), ..Options::default() }
    }

    fn read(file: &str) -> Arc<Network> {
        let path = format!("{}/../../shashki/nets/{file}", env!("CARGO_MANIFEST_DIR"));
        Arc::new(Network::from_bytes(&std::fs::read(path).unwrap()).unwrap())
    }

    /// Champion 6.1 as everybody else gets it, with the settings of champion 6, from the library or by `Champion=`.
    fn champion6() -> Options {
        plain(None).champion6(read("web-champion.bin"), read("web-endings.bin"))
    }

    /// What won the match of 31 December 2026: `setoption name EndWeaker value false` and `second_look` 25.
    fn second_look() -> Options {
        let mut options = Options { end_weaker: false, ..champion6() };
        assert!(options.params.set("second_look", 25));
        options
    }

    /// The move, the depth and the nodes, as `think` writes them.
    fn found(options: &Options, fen: &str, nodes: u64) -> String {
        let (p, mut engine) = (fen.parse::<Position>().unwrap(), Engine::new(options).unwrap());
        engine.set_position(p, &[]);
        let info = engine.go(&Limits { until_won: true, ..Limits::nodes(nodes) }, |_| {});
        format!("{}\n{}\n{}", p.move_text(info.best().unwrap()), info.depth, info.nodes)
    }

    /// By Sergey Boyko, https://64-100.com/kudesnik-kombinatsiy, after 1.g1-f2 d2-e1. Only 2.c1-b2 wins, and White gives four
    /// men for one and the new king. With 500,000 nodes alone the engine mostly plays 2.f4-g5, a draw. A second look finds the win.
    #[test]
    fn the_site_finds_a_long_sacrifice() {
        let said = asked("W:Wa1,c1,f2,h2,a3,e3,g3,f4,a5:BKe1,h6,a7,c7,e7,g7,b8,h8", |len| run(len, 500_000));
        assert!(said.starts_with("c1-b2\n"), "{said}");
    }

    /// What the server gets for a request.
    fn asked(request: &str, call: impl Fn(usize) -> usize) -> String {
        INPUT.with_borrow_mut(|buf| buf[..request.len()].copy_from_slice(request.as_bytes()));
        let length = call(request.len());
        OUTPUT.with_borrow(|out| out[..length].to_string())
    }

    /// In the order of bots.mjs, which check-bots.mjs holds.
    #[test]
    fn every_bot_is_who_it_says() {
        let bots = [
            ("Beginner", plain(None), 60),
            ("Learner", plain(None), 600),
            ("Handmade", plain(None), 25_000),
            ("Champion 1", plain(Some("bots/champion1.bin")), 25_000),
            ("Champion 2", plain(Some("bots/champion2.bin")), 25_000),
            ("Champion 3", plain(Some("bots/champion3.bin")), 25_000),
            ("Champion 4", plain(Some("bots/champion4.bin")), 25_000),
            ("Champion 5+", Options { endgame: true, ..plain(Some("bots/champion5-plus.bin")) }, 100_000),
            ("Champion 6.1", champion6(), 100_000),
        ];
        assert_eq!(BOTS.len(), bots.len());
        for (i, (name, options, nodes)) in bots.iter().enumerate() {
            for fen in POSITIONS {
                assert_eq!(asked(fen, |len| think(len, i, 0)), found(options, fen, *nodes), "{name} {fen}");
            }
        }
    }

    /// A bot that thinks longer takes more nodes, champion 6.1 with a second look, and stops when its time is over.
    #[test]
    fn longer_is_longer_and_ends() {
        for (i, bot) in BOTS.iter().enumerate() {
            let [usual, one, two] = bot.nodes;
            assert!(if i < 2 { usual == one && one == two } else { 5 * usual < one && 2 * one == two }, "{:?}", bot.nodes);
            assert!(asked(POSITIONS[0], |len| think(len, i, 3)).is_empty());
        }
        let longer = BOTS[8].nodes[1];
        assert!(champion(longer) == Style::SecondLook && champion(BOTS[8].nodes[0]) == Style::Champion6);
        UNTIL.set(now());
        let limits = Limits { ask: Some(late), ..Limits::nodes(longer) };
        let info =
            lent(POSITIONS[0].parse().unwrap(), &[], Some(&NET), champion(longer), |engine| engine.go(&limits, |_| {})).unwrap();
        assert!(info.best().is_some() && info.nodes < 5_000, "{}", info.nodes);
    }

    /// The site itself plays as champion 6.1, and with few pieces it takes the positions that a win needs.
    #[test]
    fn the_site_is_champion_6_and_endings_get_more() {
        for (fen, nodes, most, options) in [
            (POSITIONS[0], 25_000, 25_000, champion6()),
            (POSITIONS[1], 100_000, 100_000, champion6()),
            (POSITIONS[3], 25_000, 25_000, champion6()),
            (POSITIONS[3], 100_000, 3_200_000, champion6()),
            (POSITIONS[4], 100_000, 1_600_000, champion6()),
            (POSITIONS[0], 500_000, 500_000, second_look()),
            (POSITIONS[1], 500_000, 500_000, second_look()),
            (POSITIONS[4], 500_000, 1_600_000, second_look()),
        ] {
            let (said, champion) = (asked(fen, |len| run(len, nodes)), found(&options, fen, most));
            let start = |text: &str| text.lines().take(2).map(String::from).collect::<Vec<_>>();
            assert_eq!(start(&said), start(&champion), "{nodes} {fen}");
        }
    }

    /// Of the best move Explore says what one search of the position says: champion 6.1 with `analysis`. No other looks better.
    #[test]
    fn explore_is_an_analysis_by_champion_6() {
        for request in POSITIONS.into_iter().chain([BOYKO]) {
            let mut options = champion6();
            options.params.set("analysis", 1);
            let ((history, moves), mut engine) = (replay(request).unwrap(), Engine::new(&options).unwrap());
            engine.set_position(history[0], &moves);
            let whole = go(&mut engine, WHOLE);
            let said = asked(request, |len| explore(len));
            let worth: Vec<(i32, &str)> =
                said.lines().map(|line| line.split_once(' ').unwrap()).map(|(n, kind)| (n.parse().unwrap(), kind)).collect();
            let legal = history.last().unwrap().legal_moves();
            assert_eq!(worth.len(), legal.len(), "{request}");
            let best = worth[legal.iter().position(|&m| Some(m) == whole.best()).unwrap()];
            assert_eq!(best, shown(-(whole.score + score::per_ply(whole.score))), "{request}");
            // The scores are those of the other side.
            assert!(worth.iter().all(|&(n, kind)| kind != "cp" || best.1 != "cp" || n >= best.0), "{request}: {said}");
        }
    }

    /// The analysis comes to 2.c1-b2 with 71,000 nodes and sees the win with 155,000; it may take 330,000 here. As in a game
    /// the engine plays 2.f4-g5 with two million, and Explore said -2.85 for 2.c1-b2.
    #[test]
    fn explore_sees_a_sacrifice_that_wins() {
        let said = asked(BOYKO, |len| explore(len));
        let p = *replay(BOYKO).unwrap().0.last().unwrap();
        let worth = |text: &str| -> i32 {
            let at = p.legal_moves().iter().position(|&m| p.move_text(m) == text).unwrap();
            -said.lines().nth(at).unwrap().strip_suffix(" cp").unwrap().parse::<i32>().unwrap()
        };
        assert!(worth("c1-b2") >= 300, "{said}");
        assert!(worth("f4-g5").abs() < 100, "{said}");
    }
}
