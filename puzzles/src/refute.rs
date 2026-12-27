//! That a white move does *not* win.
//!
//! `suspicious` asks the engine, which is quick and can be wrong. `holds` proves it: it collects a set of positions in
//! which Black always has a move that stays inside the set, whatever White does, and none of which is lost. Then White
//! cannot win from any of them, however long the game. The engine only suggests the moves.

use crate::solve::{moves_of_black, moves_of_white};
use shashki::board::{Black, White};
use shashki::egdb::Outcome;
use shashki::score::is_decisive;
use shashki::{Board, Color, Engine, Limits, Move, Network, Options, Position, Tables};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;

/// A score that an engine only gives when it sees the win: about four men ahead.
const CLEARLY_WON: i32 = 400;

/// How to look for a proof.
#[derive(Clone, Copy, Debug)]
pub struct Attempt {
    /// Decisions of Black after which to give up.
    cap: usize,
    /// Positions that the engine looks at for each.
    nodes: u64,
    /// What a new board in the set costs Black, in hundredths of a man. It keeps Black from wandering about.
    tightness: i32,
    /// Whether the engine uses the network.
    network: bool,
}

pub const fn attempt(cap: usize, nodes: u64, tightness: i32, network: bool) -> Attempt {
    Attempt { cap, nodes, tightness, network }
}

/// The quick ones first. Each finds proofs that others do not.
pub const ATTEMPTS: [Attempt; 12] = [
    attempt(1_000, 3_000, 10, false),
    attempt(2_000, 10_000, 3, false),
    attempt(1_500, 3_000, 30, false),
    attempt(1_500, 1_000, 100, false),
    attempt(4_000, 10_000, 10, false),
    attempt(2_000, 3_000, 10, true),
    attempt(6_000, 3_000, 3, false),
    attempt(2_500, 10_000, 100, true),
    attempt(8_000, 10_000, 3, false),
    attempt(8_000, 10_000, 30, true),
    attempt(8_000, 30_000, 10, false),
    attempt(20_000, 10_000, 10, false),
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Effort {
    pub nodes: u64,
    pub depth: u32,
    pub found: bool,
}

pub struct Judge {
    /// How `holds` looks for proofs.
    pub ways: &'static [Attempt],
    engine: Engine,
    /// The same with a network, if there is one. Each finds proofs that the other does not.
    second: Option<Engine>,
    /// Engines that try to solve the puzzles: with the hand-written evaluation, and with a network if there is one.
    solvers: Vec<Engine>,
    tables: Option<Arc<Tables>>,
    /// Boards with Black to move on which White cannot win, and those where the proof failed within so many decisions.
    safe: HashSet<Board>,
    failed: HashMap<Board, usize>,
    /// After this moment `holds` gives up. The caps of the attempts alone allow minutes.
    pub deadline: Option<Instant>,
    /// Set from outside, it makes `holds` give up at once.
    pub stop: Arc<AtomicBool>,
}

fn position(b: &Board, side: Color) -> Position {
    Position { board: *b, side, quiet_plies: 0 }
}

impl Judge {
    pub fn new(tables: Option<Arc<Tables>>) -> Judge {
        let options = Options { hash_kb: 8 << 10, tables: tables.clone(), ..Default::default() };
        Judge {
            ways: &ATTEMPTS,
            engine: Engine::new(&options).expect("memory for the search"),
            second: None,
            solvers: Vec::new(),
            tables,
            safe: HashSet::new(),
            failed: HashMap::new(),
            deadline: None,
            stop: Arc::default(),
        }
    }

    /// Prepares `effort`, with `hash_kb` of memory for each engine.
    pub fn with_solvers(mut self, network: Option<Arc<Network>>, hash_kb: usize) -> Judge {
        let plain = Options { hash_kb, ..Default::default() };
        self.solvers = vec![Engine::new(&plain).expect("memory for the search")];
        if network.is_some() {
            let options =
                Options { hash_kb: 8 << 10, tables: self.tables.clone(), network: network.clone(), ..Default::default() };
            self.second = Some(Engine::new(&options).expect("memory for the search"));
            self.solvers.push(Engine::new(&Options { network, ..plain }).expect("memory for the search"));
        }
        self
    }

    /// How many positions an engine without tables looks at before it wants to play `first`, sees that it wins, and
    /// does not change its mind within `cap`. The least of all engines, so that a weakness of one does not count.
    pub fn effort(&mut self, b: &Board, first: Move, cap: u64) -> Effort {
        let mut least = Effort { nodes: cap, depth: 0, found: false };
        for engine in &mut self.solvers {
            engine.new_game();
            engine.set_position(position(b, Color::White), &[]);
            let stop = Arc::new(AtomicBool::new(false));
            let limits = Limits { nodes: Some(least.nodes), stop: Some(stop.clone()), ..Default::default() };
            let mut seen: Option<(u64, u32)> = None;
            engine.go(&limits, |info| {
                if info.best() == Some(first) && info.score > CLEARLY_WON {
                    let (since, _) = *seen.get_or_insert((info.nodes, info.depth));
                    // It has stayed with the move long enough.
                    if is_decisive(info.score) || info.nodes > 4 * since {
                        stop.store(true, Relaxed);
                    }
                } else {
                    seen = None;
                }
            });
            if let Some((nodes, depth)) = seen
                && (nodes < least.nodes || !least.found)
            {
                least = Effort { nodes, depth, found: true };
            }
        }
        least
    }

    /// What the tables know: whether White wins.
    fn table_win(&self, b: &Board, side: Color) -> Option<bool> {
        let outcome = self.tables.as_ref()?.outcome(&position(b, side))?;
        Some(match side {
            Color::White => matches!(outcome, Outcome::Win(_)),
            Color::Black => matches!(outcome, Outcome::Loss(_)),
        })
    }

    /// Whether White may be winning on a board with Black to move.
    ///
    /// `margin` is how much better Black has to stand; the clearer, the easier the proof.
    pub fn suspicious(&mut self, b: &Board, nodes: u64, margin: i32) -> bool {
        if let Some(win) = self.table_win(b, Color::Black) {
            return win;
        }
        if moves_of_black(b).is_empty() {
            return true;
        }
        self.engine.set_position(position(b, Color::Black), &[]);
        self.engine.go(&Limits::nodes(nodes), |_| ()).score < margin
    }

    /// Proves that White does not win on a board with Black to move. Returns how many decisions of Black it took, or
    /// `None` if it did not succeed. What is proved once is remembered.
    ///
    /// A proof is either short or never ends, so many short attempts in different styles do better than a long one. `attempts` is how many of them.
    pub fn holds(&mut self, b: &Board, attempts: usize) -> Option<usize> {
        if self.failed.get(b).is_some_and(|&n| n >= attempts) {
            return None;
        }
        if self.safe.len() > 4 << 20 || self.failed.len() > 1 << 20 {
            self.forget();
        }
        for &how in self.ways.iter().take(attempts) {
            if self.late() {
                return None;
            }
            if how.network {
                let Some(second) = &mut self.second else { continue };
                std::mem::swap(&mut self.engine, second);
            }
            self.engine.new_game();
            let proof = self.closed_set(b, how);
            if how.network
                && let Some(second) = &mut self.second
            {
                std::mem::swap(&mut self.engine, second);
            }
            if let Some((inside, decisions)) = proof {
                self.safe.extend(inside);
                return Some(decisions);
            }
        }
        // Out of time is not a failure: with more time the same attempts may succeed.
        if !self.late() {
            self.failed.insert(*b, attempts);
        }
        None
    }

    /// The boards with Black to move on which `holds` has proved that White does not win.
    pub fn proved(&self) -> &HashSet<Board> {
        &self.safe
    }

    fn late(&self) -> bool {
        self.stop.load(Relaxed) || self.deadline.is_some_and(|d| Instant::now() >= d)
    }

    /// Forgets all proofs.
    pub fn forget(&mut self) {
        self.safe.clear();
        self.failed.clear();
    }

    fn closed_set(&mut self, b: &Board, how: Attempt) -> Option<(HashSet<Board>, usize)> {
        // The reply that Black plays on each board, as the board after it.
        let mut choice: HashMap<Board, Board> = HashMap::new();
        // Boards with Black to move on which White wins.
        let mut lost: HashSet<Board> = HashSet::new();
        let mut decisions = 0;
        // Each time a board turns out to be lost, the set is built again with other replies.
        for _ in 0..500 {
            let mut inside = HashSet::from([*b]);
            let mut open = vec![*b];
            let failed = loop {
                let Some(at) = open.pop() else { return Some((inside, decisions)) };
                if self.safe.contains(&at) {
                    continue;
                }
                match self.table_win(&at, Color::Black) {
                    Some(true) => break at,
                    Some(false) => continue,
                    None => (),
                }
                let mut next = choice.get(&at).copied();
                if next.is_none_or(|n| self.is_bad(&n, &lost)) {
                    decisions += 1;
                    if decisions > how.cap || self.late() {
                        return None;
                    }
                    next = self.reply(&at, &inside, &lost, how);
                    let Some(next) = next else { break at };
                    choice.insert(at, next);
                }
                let next = next.unwrap();
                if self.table_win(&next, Color::White).is_none() {
                    for &w in moves_of_white(&next).iter() {
                        let follow = next.make::<White>(w);
                        if inside.insert(follow) {
                            open.push(follow);
                        }
                    }
                }
            };
            if failed == *b {
                return None;
            }
            lost.insert(failed);
        }
        None
    }

    /// Whether White, to move, is known to win.
    fn is_bad(&self, next: &Board, lost: &HashSet<Board>) -> bool {
        match self.table_win(next, Color::White) {
            Some(win) => win,
            None => moves_of_white(next).iter().any(|&w| lost.contains(&next.make::<White>(w))),
        }
    }

    /// The board after a reply by Black that is not known to lose: one that settles it at once, or the engine's.
    fn reply(&mut self, at: &Board, inside: &HashSet<Board>, lost: &HashSet<Board>, how: Attempt) -> Option<Board> {
        let replies = moves_of_black(at);
        let all: Vec<Board> = replies.iter().map(|&m| at.make::<Black>(m)).collect();
        let left: Vec<Board> = all.iter().copied().filter(|n| !self.is_bad(n, lost)).collect();
        let settled = left.iter().find(|next| {
            self.table_win(next, Color::White).is_some()
                || moves_of_white(next).iter().all(|&w| {
                    let follow = next.make::<White>(w);
                    inside.contains(&follow) || self.safe.contains(&follow)
                })
        });
        if settled.is_some() || left.len() < 2 {
            return settled.or(left.first()).copied();
        }
        // Good for Black, but also leaving White few moves to boards that are not in the set yet.
        let each = how.nodes / left.len() as u64 + 100;
        left.into_iter().min_by_key(|next| {
            self.engine.set_position(position(next, Color::White), &[]);
            let score = self.engine.go(&Limits::nodes(each), |_| ()).score;
            let new = moves_of_white(next)
                .iter()
                .map(|&w| next.make::<White>(w))
                .filter(|f| !inside.contains(f) && !self.safe.contains(f) && self.table_win(f, Color::Black).is_none())
                .count();
            score + how.tightness * new as i32
        })
    }
}
