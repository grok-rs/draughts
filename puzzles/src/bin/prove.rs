//! What is proved about a position:
//! `prove FENS [--ms 10000] [--threads 1] [--network FILE] [--endings FILE] [--tables DIR]`.
//!
//! Prints a line of JSON for each position of the file, with a verdict for the side to move: `win`, `loss`, `draw`
//! or `unknown`. A win or a loss is what the tables say, or a search that ends on them; the search alone never
//! ends on a draw. A draw is two proofs by `Judge::holds`, that White cannot win and that Black cannot, and each is
//! checked here once more without the engine. The game before the position is not used, nor a draw counter in the FEN.
//!
//! `--truth DIR` adds what other tables say, to test proofs found with smaller ones.

use puzzles::refute::{ATTEMPTS, Judge};
use puzzles::solve::{moves_of_black, moves_of_white};
use shashki::board::{Black, White};
use shashki::egdb::Outcome;
use shashki::score::is_decisive;
use shashki::{Board, Color, Engine, Limits, Network, Options, Position, Tables};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// That White does not win on `b`. Returns the decisions of Black that the proof took.
fn white_cannot_win(judge: &mut Judge, b: &Board, white_to_move: bool) -> Option<usize> {
    if !white_to_move {
        return judge.holds(b, ATTEMPTS.len());
    }
    let mut decisions = 0;
    for &m in moves_of_white(b).iter() {
        decisions += judge.holds(&b.make::<White>(m), ATTEMPTS.len())?;
    }
    Some(decisions)
}

/// Whether the tables say that White wins; `None` if they do not have the board.
fn table_win(tables: &Tables, b: &Board, side: Color) -> Option<bool> {
    let outcome = tables.outcome(&Position { board: *b, side, quiet_plies: 0 })?;
    Some(matches!((side, outcome), (Color::White, Outcome::Win(_)) | (Color::Black, Outcome::Loss(_))))
}

/// Checks a proof without the engine and without the code that found it: on every board of `set`, Black to move,
/// either the tables deny a win of White, or Black has a move after which they deny it or every move of White
/// leads back into the set. Then White can never leave the set, and nothing in it is lost.
fn closed(tables: &Tables, set: &HashSet<Board>) -> bool {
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
fn checked(tables: &Tables, set: &HashSet<Board>, b: &Board, white_to_move: bool) -> bool {
    let inside = |b: &Board| set.contains(b) || table_win(tables, b, Color::Black) == Some(false);
    closed(tables, set)
        && if white_to_move { moves_of_white(b).iter().all(|&m| inside(&b.make::<White>(m))) } else { inside(b) }
}

fn main() {
    let mut options = HashMap::new();
    let mut files = Vec::new();
    let mut words = std::env::args().skip(1);
    while let Some(w) = words.next() {
        match w.strip_prefix("--") {
            Some(name) => drop(options.insert(name.to_string(), words.next().expect("a value"))),
            None => files.push(w),
        }
    }
    let number = |name: &str, default: u64| options.get(name).map_or(default, |v| v.parse().expect("a number"));
    let limit = Duration::from_millis(number("ms", 10_000));
    let folder = options.get("tables").cloned().unwrap_or_else(|| "../shashki/db".into());
    let tables = Arc::new(Tables::open(&folder).expect("endgame tables"));
    // Full tables to compare with when the proofs were found with smaller ones.
    let truth = options.get("truth").map(|f| Tables::open(f).expect("tables to compare with"));
    let network = options.get("network").map(|f| Arc::new(Network::load(f).expect("a network")));
    let endings = options.get("endings").map(|f| Arc::new(Network::load(f).expect("a network for endings")));
    let text = std::fs::read_to_string(files.first().expect("a file of positions")).expect("a readable file");
    let positions: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    let (next, out) = (AtomicUsize::new(0), Mutex::new(()));
    std::thread::scope(|scope| {
        for _ in 0..number("threads", 1) {
            scope.spawn(|| {
                let mut judge = Judge::new(Some(tables.clone())).with_solvers(network.clone(), 1 << 10);
                // The settings of `play/play.py`: with the endgame principles the search reaches its proofs sooner.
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
                assert!(search.params.set("pace", 1) && search.params.set("soft_pieces", 24));
                let mut engine = Engine::new(&search).expect("memory for the search");
                while let Some(fen) = positions.get(next.fetch_add(1, Relaxed)) {
                    // A proof is about the position alone, so the plies without progress that led to it do not count.
                    let p = Position { quiet_plies: 0, ..fen.parse().expect("a position") };
                    let white = p.side == Color::White;
                    let start = Instant::now();
                    judge.forget();
                    let mut verdict = match tables.outcome(&p) {
                        Some(Outcome::Win(_)) => "win",
                        Some(Outcome::Loss(_)) => "loss",
                        Some(Outcome::Draw) => "draw",
                        None => "unknown",
                    };
                    let (mut first, mut second, mut best) = (None, None, String::new());
                    if verdict == "unknown" {
                        // The search cannot end on a draw and the draw proof cannot end on a win, so they run side by
                        // side and the one that settles the position stops the other.
                        let stop = Arc::new(AtomicBool::new(false));
                        judge.stop = stop.clone();
                        engine.new_game();
                        engine.set_position(p, &[]);
                        let limits = Limits { move_time: Some(limit), stop: Some(stop.clone()), ..Default::default() };
                        let info = std::thread::scope(|pair| {
                            let search = pair.spawn(|| {
                                engine.go(&limits, |i| if is_decisive(i.score) { stop.store(true, Relaxed) })
                            });
                            judge.deadline = Some(start + limit / 2);
                            first = white_cannot_win(&mut judge, &p.board, white);
                            judge.deadline = Some(start + limit);
                            second = first.and_then(|_| white_cannot_win(&mut judge, &p.board.flipped(), !white));
                            if second.is_some() {
                                stop.store(true, Relaxed);
                            }
                            search.join().expect("a search")
                        });
                        if is_decisive(info.score) {
                            verdict = if info.score > 0 { "win" } else { "loss" };
                            best = info.best().map(|m| p.move_text(m)).unwrap_or_default();
                        }
                    }
                    let ms = start.elapsed().as_millis();
                    let passes = (first.is_none() || checked(&tables, judge.proved(), &p.board, white))
                        && (second.is_none() || checked(&tables, judge.proved(), &p.board.flipped(), !white));
                    if verdict == "unknown" && second.is_some() && passes {
                        verdict = "draw";
                    }
                    let known = truth.as_ref().and_then(|t| t.outcome(&p));
                    let _lock = out.lock();
                    println!(
                        "{{\"fen\": \"{fen}\", \"white_cannot_win\": {}, \"black_cannot_win\": {}, \"decisions\": {}, \"ms\": {ms}, \"verdict\": \"{verdict}\", \"move\": \"{best}\", \"checked\": {passes}, \"boards\": {}, \"truth\": \"{}\"}}",
                        first.is_some(),
                        second.is_some(),
                        first.unwrap_or(0) + second.unwrap_or(0),
                        judge.proved().len(),
                        match known {
                            Some(Outcome::Win(_)) => "win",
                            Some(Outcome::Loss(_)) => "loss",
                            Some(Outcome::Draw) => "draw",
                            None => "",
                        }
                    );
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_proof_is_rejected() {
        let Ok(tables) = Tables::open("../shashki/db") else { return };
        let tables = Arc::new(tables);
        let p: Position = "W:Wb4,a5,h6,Kf8:Bd4,Kf4,Kg5,a7".parse().unwrap();
        let mut judge = Judge::new(Some(tables.clone()));
        assert!(white_cannot_win(&mut judge, &p.board, true).is_some());
        let set = judge.proved().clone();
        assert!(checked(&tables, &set, &p.board, true));
        let needed: Vec<Board> =
            set.iter().copied().filter(|b| table_win(&tables, b, Color::Black).is_none()).collect();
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
}
