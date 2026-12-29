//! That a white move does *not* win.
//!
//! `suspicious` asks the engine, which is quick and can be wrong. `holds` proves it: it collects a set of positions in
//! which Black always has a move that stays inside the set, whatever White does, and none of which is lost. Then White
//! cannot win from any of them, however long the game. The engine only suggests the moves.
//!
//! Most of these sets are found by `proof`, in a fraction of the time. The attempts here are for the others.

use crate::position;
use crate::proof::{Prover, table_win};
use crate::solve::{Boards, ByBoard, Step, moves_of_black, moves_of_white};
use shashki::board::{Black, White};
use shashki::score::is_decisive;
use shashki::{Board, Color, Engine, Limits, Move, Network, Options, Position, Tables};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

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

/// For a program that has many other puzzles to try: about as many proofs in a ninth of the time.
pub const SHORT: [Attempt; 4] =
    [attempt(40, 600, 10, false), attempt(150, 1_500, 30, false), attempt(150, 3_000, 5, false), attempt(400, 1_000, 100, false)];

/// The boards after the other white moves.
pub fn others(step: &Step) -> impl Iterator<Item = Board> {
    let moves: Vec<Board> =
        moves_of_white(&step.before).iter().filter(|m| **m != step.white).map(|&m| step.before.make::<White>(m)).collect();
    moves.into_iter()
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Effort {
    pub nodes: u64,
    pub depth: u32,
    pub found: bool,
}

pub struct Judge {
    /// How `holds` looks for proofs.
    pub ways: &'static [Attempt],
    /// How many positions `proof` may look at before that.
    pub first: u64,
    /// It also keeps the boards with Black to move on which White is proved not to win, and knows when to give up.
    pub prover: Prover,
    engine: Engine,
    /// The same with a network, if there is one. Each finds proofs that the other does not.
    second: Option<Engine>,
    /// Engines that try to solve the puzzles: with the hand-written evaluation, and with a network if there is one.
    solvers: Vec<Engine>,
    tables: Option<Arc<Tables>>,
    /// Boards for which there was no proof within so many attempts.
    failed: ByBoard<usize>,
}

impl Judge {
    pub fn new(tables: Option<Arc<Tables>>) -> Judge {
        let options = Options { hash_kb: 8 << 10, tables: tables.clone(), ..Default::default() };
        Judge {
            ways: &ATTEMPTS,
            first: 20_000,
            prover: Prover::new(tables.clone(), false),
            engine: Engine::new(&options).expect("memory for the search"),
            second: None,
            solvers: Vec::new(),
            tables,
            failed: ByBoard::default(),
        }
    }

    /// How many positions `proof` may look at from now on. What failed with fewer gets another chance.
    pub fn set_first(&mut self, boards: u64) {
        if boards > self.first {
            self.failed.clear();
        }
        self.first = boards;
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
        table_win(self.tables.as_deref(), &position(b, side))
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

    /// Proves that White does not win. Returns how many boards it took, or `None` if it did not succeed. What is proved
    /// once is remembered.
    ///
    /// A proof is either short or never ends, so many short attempts in different styles do better than a long one.
    /// `attempts` is how many of them.
    pub fn holds(&mut self, p: &Position, attempts: usize) -> Option<usize> {
        let b = &p.board;
        if p.side == Color::White {
            return match self.table_win(b, Color::White) {
                Some(win) => (!win).then_some(1),
                None => moves_of_white(b).iter().map(|&m| self.holds(&p.make(m), attempts)).sum(),
            };
        }
        if self.failed.get(b).is_some_and(|&n| n >= attempts) {
            return None;
        }
        if self.prover.safe.len() > 4 << 20 || self.failed.len() > 1 << 20 {
            self.forget();
        }
        if let Some(boards) = self.prover.prove(p, self.first) {
            return Some(boards);
        }
        for &how in self.ways.iter().take(attempts) {
            if self.prover.late() {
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
            if let Some(inside) = proof {
                let boards = inside.len();
                self.prover.safe.extend(inside);
                return Some(boards);
            }
        }
        // Out of time is not a failure: with more time the same attempts may succeed.
        if !self.prover.late() {
            self.failed.insert(*b, attempts);
        }
        None
    }

    /// Proves that no other white move than that of the step wins.
    pub fn is_only_way(&mut self, step: &Step, attempts: usize) -> Option<usize> {
        others(step).map(|b| self.holds(&position(&b, Color::Black), attempts)).sum()
    }

    /// The boards with Black to move on which `holds` has proved that White does not win.
    pub fn proved(&self) -> &Boards {
        &self.prover.safe
    }

    /// Forgets all proofs, and also what could not be proved.
    pub fn forget(&mut self) {
        self.failed.clear();
        self.prover.forget();
    }

    fn closed_set(&mut self, b: &Board, how: Attempt) -> Option<Boards> {
        // The reply that Black plays on each board, as the board after it.
        let mut choice: ByBoard<Board> = ByBoard::default();
        // Boards with Black to move on which White wins.
        let mut lost = Boards::default();
        let mut decisions = 0;
        // Each time a board turns out to be lost, the set is built again with other replies.
        for _ in 0..500 {
            let mut inside = Boards::from_iter([*b]);
            let mut open = vec![*b];
            let failed = loop {
                let Some(at) = open.pop() else { return Some(inside) };
                if self.prover.safe.contains(&at) {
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
                    if decisions > how.cap || self.prover.late() {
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
    fn is_bad(&self, next: &Board, lost: &Boards) -> bool {
        match self.table_win(next, Color::White) {
            Some(win) => win,
            None => moves_of_white(next).iter().any(|&w| lost.contains(&next.make::<White>(w))),
        }
    }

    /// The board after a reply by Black that is not known to lose: one that settles it at once, or the engine's.
    fn reply(&mut self, at: &Board, inside: &Boards, lost: &Boards, how: Attempt) -> Option<Board> {
        let replies = moves_of_black(at);
        let all: Vec<Board> = replies.iter().map(|&m| at.make::<Black>(m)).collect();
        let left: Vec<Board> = all.iter().copied().filter(|n| !self.is_bad(n, lost)).collect();
        let settled = left.iter().find(|next| {
            self.table_win(next, Color::White).is_some()
                || moves_of_white(next).iter().all(|&w| {
                    let follow = next.make::<White>(w);
                    inside.contains(&follow) || self.prover.safe.contains(&follow)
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
                .filter(|f| !inside.contains(f) && !self.prover.safe.contains(f) && self.table_win(f, Color::Black).is_none())
                .count();
            score + how.tightness * new as i32
        })
    }
}
