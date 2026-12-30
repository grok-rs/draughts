//! Stateless single-threaded WebAssembly entry point for a private Node function.
//! Requests contain a FEN and zero or more legal moves, separated by newlines.
use shashki::board::{Black, White};
use shashki::eval::endgame::weaker;
use shashki::params::Params;
use shashki::{Engine, Info, Limits, Move, Network, Options, Position, Scale, game, score};
use std::cell::RefCell;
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
    nodes: u64,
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
}

/// The weakest first, in the order of bots.mjs.
static BOTS: [Bot; 9] = [
    Bot { net: None, nodes: 60, style: Style::Plain },
    Bot { net: None, nodes: 600, style: Style::Plain },
    Bot { net: None, nodes: 25_000, style: Style::Plain },
    Bot { net: Some(&OLDER[0]), nodes: 25_000, style: Style::Plain },
    Bot { net: Some(&OLDER[1]), nodes: 25_000, style: Style::Plain },
    Bot { net: Some(&OLDER[2]), nodes: 25_000, style: Style::Plain },
    Bot { net: Some(&OLDER[3]), nodes: 25_000, style: Style::Plain },
    Bot { net: Some(&OLDER[4]), nodes: 100_000, style: Style::Principles },
    Bot { net: Some(&NET), nodes: 100_000, style: Style::Champion6 },
];

/// What an engine was made with: its network, whether it has the one for endings
/// too, its style, and `pace`.
type Kind = (Option<*const Net>, bool, Style, bool);
/// What champion 6 needs on the front page: with a single move or a choice, and
/// with the network for endings or without. Each takes 6 or 8 MB.
const MOST_KEPT: usize = 4;

const SIZE: usize = 32768;
thread_local! {
    /// Engines of earlier requests, the one asked last at the end. `new_game` empties
    /// all that an answer could depend on. What the networks said about boards stays,
    /// for that is always true, and questions about one game meet many of the same
    /// boards: 5 to 25% less work, more where both sides of a game are asked about.
    /// The bots before champion 5 remember nothing of the kind, so they are not here.
    static KEPT: RefCell<Vec<(Kind, Engine)>> = const { RefCell::new(Vec::new()) };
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

/// The move of a bot by its number in `BOTS`, the depth and the nodes it took.
#[unsafe(no_mangle)]
pub extern "C" fn think(len: usize, bot: usize) -> usize {
    answer(len, |request| {
        let bot = BOTS.get(bot)?;
        let (history, moves) = replay(request)?;
        if game::result(&history).is_some() {
            return None;
        }
        let info = search(history[0], &moves, bot.net, bot.style, bot.nodes)?;
        Some(format!("{}\n{}\n{}", history.last()?.move_text(info.best()?), info.depth, info.nodes))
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
/// 3,200,000. Small searches stay small, for they rate every move of a game.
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
    let mut params = Params::default();
    let mut end_network = None;
    let mut choice = true;
    if style == Style::Champion6 {
        let p = moves.iter().fold(start, |p, &m| p.make(m));
        // With `pace` a search ends at depth 1 when there is one move. That is
        // enough to play it, but Explore needs its score: a sacrifice that wins
        // would read as a loss.
        choice = p.legal_moves().len() > 1;
        params.set("pace", choice as i32);
        params.set("soft_pieces", 24);
        // Only endings of up to five pieces ask it, and of six with a weaker
        // side, so the others need not wait for it.
        if p.board.piece_count() <= 5 || weaker::<White>(&p.board) || weaker::<Black>(&p.board) {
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
            end_weaker: true,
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
    let info = engine.go(&Limits { until_won: true, ..Limits::nodes(nodes) }, |_| {});
    if style != Style::Plain {
        KEPT.with_borrow_mut(|all| {
            if all.len() == MOST_KEPT {
                all.remove(0);
            }
            all.push((kind, engine));
        });
    }
    Some(info)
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
    let info = search(start, &moves, Some(&NET), Style::Champion6, enough(&p, nodes))?;
    let kind = if score::is_decisive(info.score) {
        "win"
    } else if info.score.abs() >= shashki::eval::endgame::WON {
        "method"
    } else {
        "cp"
    };
    // A win counts plies, as in the protocol of the engine.
    let shown = if kind == "win" { (score::WIN - info.score.abs()) * info.score.signum() } else { info.score };
    Some(format!("{}\n{}\n{shown}\n{kind}", p.move_text(info.best()?), info.depth))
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

    /// The move, the depth and the nodes, as `think` writes them.
    fn found(options: &Options, fen: &str, nodes: u64) -> String {
        let (p, mut engine) = (fen.parse::<Position>().unwrap(), Engine::new(options).unwrap());
        engine.set_position(p, &[]);
        let info = engine.go(&Limits { until_won: true, ..Limits::nodes(nodes) }, |_| {});
        format!("{}\n{}\n{}", p.move_text(info.best().unwrap()), info.depth, info.nodes)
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
                assert_eq!(asked(fen, |len| think(len, i)), found(options, fen, *nodes), "{name} {fen}");
            }
        }
    }

    /// The site itself plays as champion 6.1, and with few pieces it takes the positions that a win needs.
    #[test]
    fn the_site_is_champion_6_and_endings_get_more() {
        for (fen, nodes, most) in [
            (POSITIONS[0], 25_000, 25_000),
            (POSITIONS[1], 100_000, 100_000),
            (POSITIONS[3], 25_000, 25_000),
            (POSITIONS[3], 100_000, 3_200_000),
            (POSITIONS[4], 100_000, 1_600_000),
        ] {
            let (said, champion) = (asked(fen, |len| run(len, nodes)), found(&champion6(), fen, most));
            let start = |text: &str| text.lines().take(2).map(String::from).collect::<Vec<_>>();
            assert_eq!(start(&said), start(&champion), "{nodes} {fen}");
        }
    }
}
