//! What is proved about a position:
//! `prove FENS [--ms 10000] [--threads 1] [--network FILE] [--endings FILE] [--tables DIR]`.
//!
//! Prints a line of JSON for each position of the file, with a verdict for the side to move: `win`, `loss`, `draw`
//! or `unknown`, and its `source`. A win or a loss is what the `tables` say, or the `rules` for a side without a
//! move, or a `search` that ends on them at a depth it finished; the search alone never ends on a draw. A draw is
//! a `proof` in two parts by `Judge::holds`, that White cannot win and that Black cannot; the two run side by
//! side, so with the search a position takes three threads. `checked` says whether
//! the two pass a check here without the engine, and is null when there are not both: nothing checks a win or a
//! loss a second time. Of the game before, only the plies without a capture or a man's move are counted, from the
//! counter in the FEN, and no other drawing rule.
//!
//! `--truth DIR` adds what other tables say, to test proofs found with smaller ones.

use puzzles::position;
use puzzles::refute::{ATTEMPTS, Judge};
use puzzles::solve::{Boards, moves_of_black, moves_of_white};
use shashki::board::{Black, White};
use shashki::egdb::Outcome;
use shashki::score::is_decisive;
use shashki::{Board, Color, Engine, Limits, Network, Options, Position, Tables};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Whether the tables say that White wins; `None` if they do not have the board.
fn table_win(tables: &Tables, b: &Board, side: Color) -> Option<bool> {
    let outcome = tables.outcome(&Position { board: *b, side, quiet_plies: 0 })?;
    Some(matches!((side, outcome), (Color::White, Outcome::Win(_)) | (Color::Black, Outcome::Loss(_))))
}

/// Checks a proof without the engine and without the code that found it: on every board of `set`, Black to move,
/// either the tables deny a win of White, or Black has a move after which they deny it or every move of White
/// leads back into the set. Then White can never leave the set, and nothing in it is lost.
fn closed(tables: &Tables, set: &Boards) -> bool {
    let inside = |b: &Board| set.contains(b) || table_win(tables, b, Color::Black) == Some(false);
    set.iter().all(|b| match table_win(tables, b, Color::Black) {
        Some(win) => !win,
        None => moves_of_black(b).iter().any(|&m| {
            let next = b.make::<Black>(m);
            match table_win(tables, &next, Color::White) {
                Some(win) => !win,
                None => moves_of_white(&next).iter().all(|&w| inside(&next.make::<White>(w))),
            }
        }),
    })
}

/// The same for a whole position: the boards that the proof starts from are inside too.
fn checked(tables: &Tables, set: &Boards, b: &Board, white_to_move: bool) -> bool {
    let inside = |b: &Board| set.contains(b) || table_win(tables, b, Color::Black) == Some(false);
    closed(tables, set) && if white_to_move { moves_of_white(b).iter().all(|&m| inside(&b.make::<White>(m))) } else { inside(b) }
}

fn word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Win(_) => "win",
        Outcome::Loss(_) => "loss",
        Outcome::Draw => "draw",
    }
}

/// The search of `play/play.py`: with the endgame principles it reaches its proofs sooner. But its table keeps every
/// number of quiet plies apart: a win found with more plies left must not be taken with fewer.
fn engine(tables: &Arc<Tables>, network: &Option<Arc<Network>>, endings: &Option<Arc<Network>>) -> Engine {
    let mut search = Options {
        hash_kb: 128 << 10,
        tables: Some(tables.clone()),
        network: network.clone(),
        end_network: endings.clone(),
        end_weaker: true,
        endgame: true,
        ..Default::default()
    };
    search.end_scale.cap = 110;
    assert!(search.params.set("pace", 1) && search.params.set("soft_pieces", 24) && search.params.set("end_clock", 2));
    Engine::new(&search).expect("memory for the search")
}

/// The two proofs of a draw: the boards of each, and whether the two pass the check. Without both there is no claim
/// to check. The two run side by side, each with a judge of its own and all the time until `end`: one proves nothing
/// that the other can use, and a share of the time for each made the answer depend on how the time was split.
fn neither_wins(
    judges: &mut [Judge; 2],
    tables: &Tables,
    b: &Board,
    white: bool,
    end: Instant,
) -> (Option<usize>, Option<usize>, Option<bool>) {
    let side = |white| if white { Color::White } else { Color::Black };
    let [one, other] = judges;
    one.prover.deadline = Some(end);
    other.prover.deadline = Some(end);
    let flipped = b.flipped();
    let (first, second) = std::thread::scope(|pair| {
        let second = pair.spawn(|| other.holds(&position(&flipped, side(!white)), ATTEMPTS.len()));
        (one.holds(&position(b, side(white)), ATTEMPTS.len()), second.join().expect("a proof"))
    });
    let passes =
        first.and(second).map(|_| checked(tables, one.proved(), b, white) && checked(tables, other.proved(), &flipped, !white));
    (first, second, passes)
}

/// What is proved about a position, for the side to move.
struct Answer {
    verdict: &'static str,
    /// What says so: `tables`, `rules`, `search` or `proof`; empty for `unknown`.
    source: &'static str,
    /// The move of a win or a loss that the search found.
    best: String,
    first: Option<usize>,
    second: Option<usize>,
    passes: Option<bool>,
}

fn answer(engine: &mut Engine, judges: &mut [Judge; 2], tables: &Tables, p: Position, limit: Duration) -> Answer {
    let start = Instant::now();
    judges.iter_mut().for_each(Judge::forget);
    let plain = |verdict, source| Answer { verdict, source, best: String::new(), first: None, second: None, passes: None };
    if let Some(outcome) = tables.outcome(&p) {
        return plain(word(outcome), "tables");
    }
    // The search reports no depth for a side without moves.
    if p.legal_moves().is_empty() {
        return plain("loss", "rules");
    }
    // The search cannot end on a draw and the draw proof cannot end on a win, so they run side by side and the one
    // that settles the position stops the other.
    let stop = Arc::new(AtomicBool::new(false));
    judges.iter_mut().for_each(|judge| judge.prover.stop = stop.clone());
    let (settled, (first, second, passes)) = std::thread::scope(|pair| {
        let search = pair.spawn(|| {
            // Here and not before the proofs start, so that clearing the table takes no time from them.
            engine.new_game();
            engine.set_position(p, &[]);
            let left = limit.saturating_sub(start.elapsed());
            let limits = Limits { move_time: Some(left), stop: Some(stop.clone()), ..Default::default() };
            // Only a depth that was finished counts: what `go` returns after a stop may come from one that was not,
            // or from a later depth that no longer sees the win.
            let mut settled = None;
            engine.go(&limits, |i| {
                if is_decisive(i.score) {
                    settled.get_or_insert_with(|| i.clone());
                    stop.store(true, Relaxed);
                }
            });
            settled
        });
        let draw = neither_wins(judges, tables, &p.board, p.side == Color::White, start + limit);
        if draw.2 == Some(true) {
            stop.store(true, Relaxed);
        }
        (search.join().expect("a search"), draw)
    });
    let (verdict, source, best) = match (settled, passes) {
        // One of the two is wrong then, and nothing here can tell which.
        (Some(_), Some(true)) => ("unknown", "", String::new()),
        (Some(info), _) => {
            let best = info.best().map(|m| p.move_text(m)).unwrap_or_default();
            (if info.score > 0 { "win" } else { "loss" }, "search", best)
        }
        (None, Some(true)) => ("draw", "proof", String::new()),
        (None, _) => ("unknown", "", String::new()),
    };
    Answer { verdict, source, best, first, second, passes }
}

/// The options. With another one it does not begin: an answer from other tables than those that were meant looks the same.
const KNOWN: [&str; 6] = ["ms", "threads", "network", "endings", "tables", "truth"];

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2)
}

fn main() {
    let mut options = HashMap::new();
    let mut files = Vec::new();
    let mut words = std::env::args().skip(1);
    while let Some(w) = words.next() {
        match w.strip_prefix("--") {
            Some(name) if !KNOWN.contains(&name) => fail(&format!("no option --{name}, only --{}", KNOWN.join(", --"))),
            Some(name) => drop(options.insert(name.to_string(), words.next().expect("a value"))),
            None => files.push(w),
        }
    }
    let number = |name: &str, default: u64| options.get(name).map_or(default, |v| v.parse().expect("a number"));
    let limit = Duration::from_millis(number("ms", 10_000));
    let threads = number("threads", 1);
    if threads == 0 {
        fail("--threads 0 would answer nothing");
    }
    let [file] = &files[..] else { fail("prove needs one file of positions") };
    let text = std::fs::read_to_string(file).expect("a readable file");
    let mut positions = Vec::new();
    let mut unreadable = false;
    for (n, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        match line.parse::<Position>() {
            // The counter of the FEN stays: a win that needs more plies than it leaves is a draw in that game.
            Ok(p) => positions.push(p),
            Err(e) => {
                eprintln!("line {}: {e}", n + 1);
                unreadable = true;
            }
        }
    }
    // Before any search, so that a long run does not end with answers missing.
    if unreadable {
        std::process::exit(2);
    }
    let folder = options.get("tables").cloned().unwrap_or_else(|| "../shashki/db".into());
    let tables = Arc::new(Tables::open(&folder).expect("endgame tables"));
    // Full tables to compare with when the proofs were found with smaller ones.
    let truth = options.get("truth").map(|f| Tables::open(f).expect("tables to compare with"));
    let network = options.get("network").map(|f| Arc::new(Network::load(f).expect("a network")));
    let endings = options.get("endings").map(|f| Arc::new(Network::load(f).expect("a network for endings")));
    let (next, out) = (AtomicUsize::new(0), Mutex::new(()));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut judges: [Judge; 2] =
                    std::array::from_fn(|_| Judge::new(Some(tables.clone())).with_solvers(network.clone(), 1 << 10));
                let mut engine = engine(&tables, &network, &endings);
                while let Some(&p) = positions.get(next.fetch_add(1, Relaxed)) {
                    let start = Instant::now();
                    let Answer { verdict, source, best, first, second, passes } =
                        answer(&mut engine, &mut judges, &tables, p, limit);
                    let ms = start.elapsed().as_millis();
                    let known = truth.as_ref().and_then(|t| t.outcome(&p));
                    let _lock = out.lock();
                    // The position as the program writes it: the line of the file may hold what JSON does not allow.
                    println!(
                        "{{\"fen\": \"{p}\", \"white_cannot_win\": {}, \"black_cannot_win\": {}, \"decisions\": {}, \"ms\": {ms}, \"verdict\": \"{verdict}\", \"source\": \"{source}\", \"move\": \"{best}\", \"checked\": {}, \"boards\": {}, \"truth\": \"{}\"}}",
                        first.is_some(),
                        second.is_some(),
                        first.unwrap_or(0) + second.unwrap_or(0),
                        passes.map_or("null".to_string(), |passes| passes.to_string()),
                        judges.iter().map(|judge| judge.proved().len()).sum::<usize>(),
                        known.map_or("", word)
                    );
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use shashki::egdb::build::build;
    use std::sync::OnceLock;

    /// Tables of up to three pieces to prove with, and of up to four, which know what is true with four.
    fn tables() -> (Arc<Tables>, Arc<Tables>) {
        static BUILT: OnceLock<(Arc<Tables>, Arc<Tables>)> = OnceLock::new();
        let open = |pieces| {
            let dir = std::env::temp_dir().join(format!("prove-{}-{pieces}", std::process::id()));
            build(&dir, pieces, 2).unwrap();
            let tables = Arc::new(Tables::open(&dir).unwrap());
            std::fs::remove_dir_all(&dir).unwrap();
            tables
        };
        BUILT.get_or_init(|| (open(3), open(4))).clone()
    }

    #[test]
    fn a_damaged_proof_is_rejected() {
        let (_, tables) = tables();
        let p: Position = "W:Wb4,a5,h6,Kf8:Bd4,Kf4,Kg5,a7".parse().unwrap();
        let mut judge = Judge::new(Some(tables.clone()));
        assert!(judge.holds(&p, ATTEMPTS.len()).is_some());
        let set = judge.proved().clone();
        assert!(checked(&tables, &set, &p.board, true));
        let needed: Vec<Board> = set.iter().copied().filter(|b| table_win(&tables, b, Color::Black).is_none()).collect();
        assert!(!needed.is_empty());
        let rejected = needed
            .iter()
            .filter(|b| {
                let mut damaged = set.clone();
                damaged.remove(b);
                !checked(&tables, &damaged, &p.board, true)
            })
            .count();
        println!("{rejected} of {} removals rejected", needed.len());
        assert!(rejected * 2 > needed.len());
    }

    #[test]
    fn the_verdict_is_what_larger_tables_say() {
        let (small, full) = tables();
        let mut judges: [Judge; 2] = std::array::from_fn(|_| Judge::new(Some(small.clone())));
        let mut engine = engine(&small, &None, &None);
        for (fen, source) in [
            ("W:WKa1,b4,Kd6:Bh6", "search"),
            ("B:WKa1:BKb2,d2,h4", "search"),
            ("W:WKb8:BKh2,Ke3,Kh8", "search"),
            ("B:Wc1,Ka3,Kg7:Ba7", "search"),
            ("W:WKa1,Kf4:Bc3,Kf8", "proof"),
            ("B:WKa1,e3:BKc1,d4", "proof"),
            ("W:Wa1,c1:Bh8", "tables"),
            // White has no move.
            ("W:Wa3:Bb4,c5,e7,g7,d8,f8,h8", "rules"),
        ] {
            let p: Position = fen.parse().unwrap();
            let truth = full.outcome(&p).map_or("loss", word);
            let a = answer(&mut engine, &mut judges, &small, p, Duration::from_secs(20));
            assert_eq!((a.verdict, a.source), (truth, source), "{fen}");
            assert_eq!(a.passes, (source == "proof").then_some(true), "{fen}");
            assert_eq!(a.best.is_empty(), source != "search", "{fen}");
        }
    }

    /// Black wins these: that White cannot win is proved at once, and it is no draw.
    #[test]
    fn one_proof_is_not_a_draw() {
        let (small, full) = tables();
        let mut judges: [Judge; 2] = std::array::from_fn(|_| Judge::new(Some(small.clone())));
        for fen in ["B:WKa5:BKa1,b4,a7", "B:WKa5:BKd2,Kf2,c3", "W:WKb8:BKh2,Ke3,Kh8"] {
            let p: Position = fen.parse().unwrap();
            assert_eq!(full.outcome(&p).map(word), Some(if p.side == Color::White { "loss" } else { "win" }));
            let end = Instant::now() + Duration::from_millis(300);
            let proofs = neither_wins(&mut judges, &small, &p.board, p.side == Color::White, end);
            assert!(matches!(proofs, (Some(_), None, None)), "{fen}");
            // The same from the side of the winner: only that the other side cannot win.
            let end = Instant::now() + Duration::from_millis(300);
            let proofs = neither_wins(&mut judges, &small, &p.board.flipped(), p.side != Color::White, end);
            assert!(matches!(proofs, (None, _, None)), "{fen}");
        }
    }

    /// A draw of which one proof takes many times the time it gets first.
    #[test]
    fn a_proof_cut_short_is_none_and_more_time_finds_it() {
        let (small, _) = tables();
        let mut judges: [Judge; 2] = std::array::from_fn(|_| Judge::new(Some(small.clone())));
        let p: Position = "W:WKf4,Kh4:BKh2,g7".parse().unwrap();
        let end = Instant::now() + Duration::from_millis(2);
        let (first, _, passes) = neither_wins(&mut judges, &small, &p.board, true, end);
        assert_eq!((first, passes), (None, None));
        let end = Instant::now() + Duration::from_secs(60);
        assert_eq!(neither_wins(&mut judges, &small, &p.board, true, end).2, Some(true));
    }

    /// With no time the search returns the score that it starts every move with, which reads as a loss.
    #[test]
    fn a_search_cut_short_proves_nothing() {
        let (small, _) = tables();
        let mut judges: [Judge; 2] = std::array::from_fn(|_| Judge::new(Some(small.clone())));
        let mut engine = engine(&small, &None, &None);
        let p = "W:Wc1,Ke1,Kf2,Kc3,Ke3,Kd4,f4,Ka5,Kb6,Kc7,Kh8:BKb2,d2,Kg3,Kg5,Kd6,h6,a7,Ke7,Kg7,Kb8".parse().unwrap();
        assert_eq!(answer(&mut engine, &mut judges, &small, p, Duration::ZERO).verdict, "unknown");
    }

    /// White wins with 20 plies played and no longer with 22: a win found with more plies left is not taken with fewer.
    #[test]
    fn a_win_that_comes_too_late_is_not_claimed() {
        // The position has seven pieces and the search is to answer it, so the tables are opened only up to six.
        let tables = match Tables::open_to("../shashki/db", 6) {
            Ok(tables) if tables.max_pieces() == 6 => Arc::new(tables),
            _ => {
                eprintln!("skipped: no endgame tables of six pieces");
                return;
            }
        };
        let mut judges: [Judge; 2] = std::array::from_fn(|_| Judge::new(Some(tables.clone())));
        let mut engine = engine(&tables, &None, &None);
        // The win gets the time of a slow machine; the false one came at once, so a short limit shows it.
        for (played, verdict, seconds) in [(20, "loss", 20), (22, "unknown", 2)] {
            let p: Position = format!("B:WKa1,Kc1,Ka3:Ba5,c5,d6,Ke7:{played}").parse().unwrap();
            let a = answer(&mut engine, &mut judges, &tables, p, Duration::from_secs(seconds));
            assert_eq!(a.verdict, verdict, "{played}");
        }
    }
}
