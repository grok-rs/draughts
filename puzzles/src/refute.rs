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
    /// Whether the engine uses the network, if there is one.
    network: bool,
}

pub const fn attempt(cap: usize, nodes: u64, tightness: i32, network: bool) -> Attempt {
    Attempt { cap, nodes, tightness, network }
}

/// The quick ones first. Each finds proofs that others do not.
/// All with the network: the same twelve prove more with it, and sooner, than with three of them (#33).
pub const ATTEMPTS: [Attempt; 12] = [
    attempt(1_000, 3_000, 10, true),
    attempt(2_000, 10_000, 3, true),
    attempt(1_500, 3_000, 30, true),
    attempt(1_500, 1_000, 100, true),
    attempt(4_000, 10_000, 10, true),
    attempt(2_000, 3_000, 10, true),
    attempt(6_000, 3_000, 3, true),
    attempt(2_500, 10_000, 100, true),
    attempt(8_000, 10_000, 3, true),
    attempt(8_000, 10_000, 30, true),
    attempt(8_000, 30_000, 10, true),
    attempt(20_000, 10_000, 10, true),
];

/// How many replies of Black ahead `closing` looks, and how many boards at most.
const NEAR: u32 = 3;
const LOOKS: u32 = 20_000;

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
    /// The same with a network, if there is one, for the attempts that use it.
    second: Option<Engine>,
    /// Engines that try to solve the puzzles: with the hand-written evaluation, and with a network if there is one.
    solvers: Vec<Engine>,
    tables: Option<Arc<Tables>>,
    /// Boards for which there was no proof within so many attempts.
    failed: ByBoard<usize>,
    /// Boards with Black to move that can be in no proof: the tables say that White wins, or after every reply White
    /// has a move to such a board. That depends on nothing but the tables, so it stays true in the next attempt.
    lost: Boards,
}

impl Judge {
    pub fn new(tables: Option<Arc<Tables>>) -> Judge {
        let options = Options { hash_kb: 8 << 10, tables: tables.clone(), tables_alone: true, ..Default::default() };
        Judge {
            ways: &ATTEMPTS,
            first: 20_000,
            prover: Prover::new(tables.clone(), false),
            engine: Engine::new(&options).expect("memory for the search"),
            second: None,
            solvers: Vec::new(),
            tables,
            failed: ByBoard::default(),
            lost: Boards::default(),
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
            let tables = self.tables.clone();
            let options =
                Options { hash_kb: 8 << 10, tables, tables_alone: true, network: network.clone(), ..Default::default() };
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
    /// once is remembered, also by an attempt that failed, and counts no more: the next proof may end there.
    ///
    /// Many short attempts in different styles do better than a long one, so the long ones come last. `attempts` is how
    /// many of them there are, in each round if there is a deadline.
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
        // Not with a deadline: the proofs before it are one with this. The caller forgets when they are done.
        let full = self.prover.safe.len() > 4 << 20 || self.failed.len() > 1 << 20 || self.lost.len() > 4 << 20;
        if full && self.prover.deadline.is_none() {
            self.forget();
        }
        if let Some(boards) = self.prover.prove(p, self.first) {
            return Some(boards);
        }
        // With a deadline the attempts are repeated, with twice as many decisions each time, until it comes.
        let rounds = if self.prover.deadline.is_some() { 16 } else { 1 };
        let ways = self.ways.iter().take(attempts);
        for how in (0..rounds).flat_map(|n| ways.clone().map(move |how| Attempt { cap: how.cap << n, ..*how })) {
            if self.prover.late() {
                return None;
            }
            if self.lost.contains(b) {
                break;
            }
            if how.network
                && let Some(second) = &mut self.second
            {
                std::mem::swap(&mut self.engine, second);
            }
            self.engine.new_game();
            let mut choice = ByBoard::default();
            let proof = self.closed_set(b, how, &mut choice);
            if proof.is_none() {
                self.keep(&choice);
            }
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
        self.lost.clear();
        self.prover.forget();
    }

    /// `choice` gets the reply that Black plays on each board, as the board after it.
    fn closed_set(&mut self, b: &Board, how: Attempt, choice: &mut ByBoard<Board>) -> Option<Boards> {
        let mut decisions = 0;
        if self.table_win(b, Color::Black) == Some(true) {
            return None;
        }
        // Each time boards turn out to be lost, the set is built again with other replies.
        for _ in 0..500 {
            let mut inside = Boards::from_iter([*b]);
            let mut open = vec![*b];
            // To build a large set costs as much as some decisions, so after a failure it goes on until that many.
            let mut until = None;
            while let Some(at) = open.pop() {
                if until.is_some_and(|n| decisions >= n) {
                    break;
                }
                if self.prover.safe.contains(&at) || self.table_win(&at, Color::Black) == Some(false) {
                    continue;
                }
                let known = choice.get(&at).copied().filter(|next| !self.is_bad(next));
                let found = known.or_else(|| {
                    let mut left = LOOKS;
                    (1..=NEAR).find_map(|depth| self.closing(&at, depth, &inside, &mut left))
                });
                if known.is_none() {
                    decisions += 1;
                    if decisions > how.cap || self.prover.late() {
                        return None;
                    }
                }
                let Some(next) = found.or_else(|| self.reply(&at, &inside, how)) else {
                    self.lost.insert(at);
                    if at == *b {
                        return None;
                    }
                    until.get_or_insert(decisions + inside.len() / 512);
                    continue;
                };
                choice.insert(at, next);
                if self.table_win(&next, Color::White).is_none() {
                    for &w in moves_of_white(&next).iter() {
                        let follow = next.make::<White>(w);
                        if inside.insert(follow) {
                            open.push(follow);
                        }
                    }
                }
            }
            if until.is_none() {
                return Some(inside);
            }
        }
        None
    }

    /// Adds to `safe` what a failed attempt has proved all the same: the largest set of boards that its choices close.
    fn keep(&mut self, choice: &ByBoard<Board>) {
        let mut needed_by: ByBoard<Vec<Board>> = ByBoard::default();
        // Boards that need one without a choice, and then those that need these.
        let mut open: Vec<Board> = Vec::new();
        #[expect(clippy::iter_over_hash_type, reason = "the largest set is the same in any order")]
        for (at, next) in choice {
            if self.is_bad(next) {
                open.push(*at);
            } else if self.table_win(next, Color::White).is_none() {
                for &w in moves_of_white(next).iter() {
                    let follow = next.make::<White>(w);
                    if self.prover.safe.contains(&follow) || self.table_win(&follow, Color::Black).is_some() {
                        continue;
                    }
                    if !choice.contains_key(&follow) {
                        open.push(*at);
                        break;
                    }
                    needed_by.entry(follow).or_default().push(*at);
                }
            }
        }
        let mut out: Boards = open.iter().copied().collect();
        while let Some(at) = open.pop() {
            for by in needed_by.remove(&at).into_iter().flatten() {
                if out.insert(by) {
                    open.push(by);
                }
            }
        }
        self.prover.safe.extend(choice.keys().filter(|at| !out.contains(at)));
    }

    /// Whether White, to move, is known to win.
    fn is_bad(&self, next: &Board) -> bool {
        self.table_win(next, Color::White).unwrap_or_else(|| {
            moves_of_white(next).iter().any(|&w| {
                let follow = next.make::<White>(w);
                self.lost.contains(&follow) || self.table_win(&follow, Color::Black) == Some(true)
            })
        })
    }

    /// The board after a reply by Black with which every line of up to `depth` replies ends on a board that is in the
    /// set, is proved, or is no win of White in the tables. At most `left` boards are looked at.
    fn closing(&self, at: &Board, depth: u32, inside: &Boards, left: &mut u32) -> Option<Board> {
        moves_of_black(at).iter().map(|&m| at.make::<Black>(m)).find(|next| {
            if let Some(win) = self.table_win(next, Color::White) {
                return !win;
            }
            moves_of_white(next).iter().map(|&w| next.make::<White>(w)).all(|follow| {
                *left = left.saturating_sub(1);
                if let Some(win) = self.table_win(&follow, Color::Black) {
                    return !win;
                }
                inside.contains(&follow)
                    || self.prover.safe.contains(&follow)
                    || depth > 1
                        && *left > 0
                        && !self.lost.contains(&follow)
                        && self.closing(&follow, depth - 1, inside, left).is_some()
            })
        })
    }

    /// The board after the reply by Black that the engine likes, of those that are not known to lose.
    fn reply(&mut self, at: &Board, inside: &Boards, how: Attempt) -> Option<Board> {
        let replies = moves_of_black(at);
        let all = replies.iter().map(|&m| at.make::<Black>(m));
        let left: Vec<Board> = all.filter(|n| !self.is_bad(n)).collect();
        if left.len() < 2 {
            return left.first().copied();
        }
        // Good for Black, but also leaving White few moves to boards that are not in the set yet.
        let each = how.nodes / left.len() as u64 + 100;
        left.into_iter().min_by_key(|next| {
            self.engine.set_position(position(next, Color::White), &[]);
            let info = self.engine.go(&Limits::nodes(each), |_| ());
            self.prover.looks += info.nodes;
            let new = moves_of_white(next)
                .iter()
                .map(|&w| next.make::<White>(w))
                .filter(|f| !inside.contains(f) && !self.prover.safe.contains(f) && self.table_win(f, Color::Black).is_none())
                .count();
            info.score + how.tightness * new as i32
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proof::tests::tables;
    use crate::random::Random;
    use std::time::{Duration, Instant};

    /// Attempts this short often fail with tables of three pieces. What they keep for the next ones is true all the same, as
    /// the tables of four pieces know. With a deadline they are made again with higher caps, and then they succeed.
    #[test]
    fn what_a_failed_attempt_leaves_is_true() {
        static SHORTEST: [Attempt; 2] = [attempt(10, 300, 10, false), attempt(40, 600, 30, false)];
        let Some(full) = tables(4) else { return };
        let mut judge = Judge::new(Some(Arc::new(Tables::open_to("../shashki/db", 3).unwrap())));
        (judge.first, judge.ways) = (0, &SHORTEST);
        let white_wins = |b: &Board| b.black == 0 || table_win(Some(&full), &position(b, Color::Black)).unwrap();
        let (mut r, mut boards, mut kept, mut open) = (Random(5), 0, 0, Vec::new());
        while boards < 300 {
            let mut b = Board { white: 0, black: 0, kings: 0 };
            for i in 0..4 {
                let s = r.pick(!b.occupied()).unwrap();
                *(if i < 2 { &mut b.white } else { &mut b.black }) |= 1 << s;
                b.kings |= (r.chance(0.2) as u32) << s;
            }
            if b.is_valid() {
                let before = judge.proved().len();
                let is_proved = judge.holds(&position(&b, Color::Black), SHORTEST.len()).is_some();
                assert!(!is_proved || !white_wins(&b), "{b:?}");
                if !is_proved {
                    kept += judge.proved().len() - before;
                    open.extend((!white_wins(&b)).then_some(b));
                }
                boards += 1;
            }
        }
        println!("{} of {boards} are open; {kept} kept, {} lost", open.len(), judge.lost.len());
        assert!(kept > 0 && !judge.proved().iter().any(white_wins));
        assert!(!judge.lost.is_empty() && judge.lost.iter().all(white_wins));
        assert!(open.len() < boards / 6);
        for b in &open[..3] {
            judge.forget();
            judge.prover.deadline = Some(Instant::now() + Duration::from_secs(60));
            assert!(judge.holds(&position(b, Color::Black), SHORTEST.len()).is_some(), "{b:?}");
        }
    }

    /// None of the other white moves may be left out, wherever it stands in the list. The judge has tables of three pieces;
    /// those of four know which moves win.
    #[test]
    fn a_second_solution_is_never_overlooked() {
        let Some(full) = tables(4) else { return };
        let mut judge = Judge::new(Some(Arc::new(Tables::open_to("../shashki/db", 3).unwrap())));
        let white_wins = |b: &Board| b.black == 0 || table_win(Some(&full), &position(b, Color::Black)).unwrap();
        let (mut r, mut boards, mut second, mut proofs) = (Random(7), 0, 0, 0);
        while boards < 150 {
            let mut b = Board { white: 0, black: 0, kings: 0 };
            for i in 0..4 {
                let s = r.pick(!b.occupied()).unwrap();
                *(if i < 2 { &mut b.white } else { &mut b.black }) |= 1 << s;
                b.kings |= (r.chance(0.2) as u32) << s;
            }
            let moves = moves_of_white(&b);
            // Of two moves there is only one other.
            if !b.is_valid() || moves.len() < 3 {
                continue;
            }
            for &m in moves.iter() {
                // Not with `others`, which could leave one out as well.
                let is_second = moves.iter().any(|&o| o != m && white_wins(&b.make::<White>(o)));
                let is_proved = judge.is_only_way(&Step::new(b, m), SHORT.len()).is_some();
                assert!(!is_second || !is_proved, "{b:?} {m:?}");
                second += is_second as u32;
                proofs += is_proved as u32;
            }
            boards += 1;
        }
        println!("{second} moves have another that wins, {proofs} are proved to have none");
        assert!(second > 200 && proofs > 200);
    }
}
