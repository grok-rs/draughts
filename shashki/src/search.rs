//! Principal variation search.
//!
//! What is particular to draughts:
//!
//! * Captures are mandatory, so a position with captures is never evaluated:
//!   below depth 0 all captures are searched until the position is quiet.
//! * A single legal move costs no depth.
//! * There is no null move: zugzwang is everywhere. ProbCut replaces it, but
//!   only from depth 8: near the leaves it costs more than it saves. Matches
//!   with short searches alone would have thrown it out (+14 Elo without it at
//!   5,000 nodes a move, -10 at 100,000).
//! * Combinations start with quiet moves that *offer* a piece. Sparing those
//!   from reductions sounds right and cost 22 Elo: the history finds them.
//!
//! Pruning has to be tested with long searches too. Skipping late quiet moves
//! by their number won 6 Elo at 5,000 nodes a move and nothing at 50,000.

use crate::board::{Black, Board, Color, DRAW_PLIES, Position, Side, White};
use crate::egdb::{Outcome, Tables, decode};
use crate::eval::Evaluator;
use crate::hash::hash;
use crate::movegen::{captures, generate, has_capture, has_quiet, quiets};
use crate::moves::{MAX_MOVES, Move, MoveList};
use crate::params::Params;
use crate::score::{DRAW, EVAL_LIMIT, INFINITE, MAX_PLY, TABLE_WIN, WIN, is_decisive};
use crate::tt::{Bound, Entry, NO_MOVE, Table};
use core::mem::MaybeUninit;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

/// How many nodes pass between two looks at the clock and the stop flag.
const CHECK_INTERVAL: u64 = 1024;
/// Boards of the game before the root that can still repeat.
const GAME_TAIL: usize = DRAW_PLIES as usize;

/// What all threads of one search have in common.
pub struct Shared<'a> {
    pub table: &'a Table,
    pub tables: Option<&'a Tables>,
    /// Set from outside to end the search.
    pub cancel: Option<&'a AtomicBool>,
    /// Set by the main thread when the search is over.
    pub stop: AtomicBool,
    /// Nodes of finished check intervals, over all threads.
    pub nodes: AtomicU64,
}

/// State of one thread that is worth keeping from move to move.
pub struct Memory<E> {
    eval: E,
    history: Box<History>,
    killers: [[Move; 2]; MAX_PLY],
    path: Box<[Board; GAME_TAIL + MAX_PLY + 1]>,
    pv: Box<[Line; MAX_PLY + 1]>,
    /// Plies, in 1024ths, by depth and number of moves already searched.
    reductions: Box<[[i16; 64]; 64]>,
    params: Params,
}

#[derive(Clone, Copy)]
struct Line {
    len: usize,
    moves: [Move; MAX_PLY],
}

impl<E> Memory<E> {
    pub fn new(eval: E, params: Params) -> Memory<E> {
        let mut reductions = Box::new([[0; 64]; 64]);
        for (depth, row) in reductions.iter_mut().enumerate().skip(1) {
            for (index, r) in row.iter_mut().enumerate().skip(1) {
                let growth = (depth as f64).ln() * (index as f64).ln();
                *r = (params.lmr_base as f64 + params.lmr_slope as f64 * growth) as i16;
            }
        }
        Memory {
            eval,
            history: Box::new(History::new()),
            killers: [[Move::NONE; 2]; MAX_PLY],
            path: Box::new([Board { white: 0, black: 0, kings: 0 }; GAME_TAIL + MAX_PLY + 1]),
            pv: Box::new([Line { len: 0, moves: [Move::NONE; MAX_PLY] }; MAX_PLY + 1]),
            reductions,
            params,
        }
    }

    pub fn forget(&mut self) {
        *self.history = History::new();
    }
}

/// How often quiet moves were good, by side, origin and destination.
struct History {
    butterfly: [[i16; 1024]; 2],
}

const HISTORY_LIMIT: i32 = 8192;

impl History {
    const fn new() -> History {
        History { butterfly: [[0; 1024]; 2] }
    }

    #[inline(always)]
    fn get<S: Side>(&self, m: Move) -> i32 {
        self.butterfly[S::COLOR as usize][m.from_to()] as i32
    }

    /// Moves a value towards ±limit by `bonus`, more slowly the closer it is.
    #[inline(always)]
    fn update<S: Side>(&mut self, m: Move, bonus: i32) {
        let h = &mut self.butterfly[S::COLOR as usize][m.from_to()];
        *h += (bonus - *h as i32 * bonus.abs() / HISTORY_LIMIT) as i16;
    }
}

/// Limits in the form the search checks them.
#[derive(Clone, Copy)]
pub struct Budget {
    pub depth: u32,
    pub nodes: u64,
    /// No new iteration is started after this.
    pub soft: Option<Instant>,
    /// The search is abandoned at this point.
    pub hard: Option<Instant>,
}

#[derive(Clone)]
pub struct RootMove {
    pub mv: Move,
    pub score: i32,
    pub pv: Vec<Move>,
}

/// State of a finished iteration.
pub struct Iteration<'a> {
    pub depth: u32,
    pub nodes: u64,
    pub best: &'a RootMove,
}

/// Up to this depth the estimate alone can end a search.
const SHALLOW: i32 = 3;

pub struct Searcher<'a, E> {
    shared: &'a Shared<'a>,
    memory: &'a mut Memory<E>,
    budget: Budget,
    /// The thread that owns the clock and the node limit.
    main: bool,
    nodes: u64,
    flushed: u64,
    next_check: u64,
    stopped: bool,
}

impl<'a, E: Evaluator> Searcher<'a, E> {
    pub fn new(shared: &'a Shared<'a>, memory: &'a mut Memory<E>, budget: Budget, main: bool) -> Self {
        let next_check = CHECK_INTERVAL.min(budget.nodes);
        memory.killers = [[Move::NONE; 2]; MAX_PLY];
        Searcher { shared, memory, budget, main, nodes: 0, flushed: 0, next_check, stopped: false }
    }

    /// Iterative deepening from `root`. `game` holds the boards before it,
    /// oldest first. Returns the moves, best first; `moves` must not be empty.
    pub fn run(
        &mut self,
        root: &Position,
        game: &[Board],
        moves: Vec<Move>,
        first_depth: u32,
        mut report: impl FnMut(Iteration),
    ) -> Vec<RootMove> {
        let tail = &game[game.len().saturating_sub(GAME_TAIL)..];
        // Boards of an earlier search must not look like repetitions.
        self.memory.path[..GAME_TAIL - tail.len()].fill(Board { white: 0, black: 0, kings: 0 });
        self.memory.path[GAME_TAIL - tail.len()..GAME_TAIL].copy_from_slice(tail);
        self.memory.path[GAME_TAIL] = root.board;

        let mut list: Vec<RootMove> =
            moves.into_iter().map(|mv| RootMove { mv, score: -INFINITE, pv: vec![mv] }).collect();
        let mut score = 0;
        for depth in first_depth..=self.budget.depth.min(MAX_PLY as u32 - 1) {
            score = match root.side {
                Color::White => self.aspire::<White>(root, &mut list, depth as i32, score),
                Color::Black => self.aspire::<Black>(root, &mut list, depth as i32, score),
            };
            if self.stopped {
                break;
            }
            let nodes = self.shared.nodes.load(Relaxed) + self.nodes - self.flushed;
            report(Iteration { depth, nodes, best: &list[0] });
            if self.main && self.budget.soft.is_some_and(|t| list.len() == 1 || Instant::now() >= t) {
                break;
            }
        }
        self.flush();
        list
    }

    /// One iteration with a window around the previous score.
    fn aspire<S: Side>(&mut self, root: &Position, list: &mut [RootMove], depth: i32, previous: i32) -> i32 {
        let width = self.memory.params.aspiration;
        let mut width = if depth >= 5 && !is_decisive(previous) { width } else { INFINITE };
        let mut alpha = (previous - width).max(-INFINITE);
        let mut beta = (previous + width).min(INFINITE);
        loop {
            let score = self.root::<S>(root, list, depth, alpha, beta);
            if self.stopped || (alpha < score && score < beta) {
                return score;
            }
            width *= 4;
            if width > 400 {
                width = INFINITE;
            }
            if score <= alpha {
                alpha = (score - width).max(-INFINITE);
            } else {
                beta = (score + width).min(INFINITE);
            }
        }
    }

    /// Searches the root moves in order and keeps the best in front.
    fn root<S: Side>(&mut self, root: &Position, list: &mut [RootMove], depth: i32, mut alpha: i32, beta: i32) -> i32 {
        let mut best = -INFINITE;
        if self.count_node() {
            return best;
        }
        let new_depth = if list.len() == 1 { depth } else { depth - 1 };
        for i in 0..list.len() {
            let m = list[i].mv;
            let child = root.board.make::<S>(m);
            let quiet_plies = if m.is_irreversible() { 0 } else { root.quiet_plies + 1 };
            let key = node_key::<S::Opp>(&child, quiet_plies);
            let mut score = -INFINITE;
            if i > 0 {
                score = -self.node::<S::Opp, false>(&child, key, quiet_plies, new_depth, 1, -alpha - 1, -alpha, NO_MOVE);
            }
            if i == 0 || score > alpha {
                score = -self.node::<S::Opp, true>(&child, key, quiet_plies, new_depth, 1, -beta, -alpha, NO_MOVE);
            }
            if self.stopped {
                return best;
            }
            list[i].score = if i == 0 || score > alpha { score } else { -INFINITE };
            if score > best {
                best = score;
                if i == 0 || score > alpha {
                    let line = &self.memory.pv[1];
                    list[i].pv.truncate(1);
                    list[i].pv.extend_from_slice(&line.moves[..line.len]);
                    // Moves that were best before stay right behind this one.
                    list[..=i].rotate_right(1);
                }
                alpha = alpha.max(score);
                if alpha >= beta {
                    break;
                }
            }
        }
        best
    }

    /// Score of `b` for the side to move `S`, searched `depth` plies deep.
    ///
    /// `key` is the `node_key` of this node, only used for a positive depth,
    /// and `quiet_plies` the draw counter. The move with the index `excluded`
    /// is left out; there must be others. Fail-soft: the result may lie
    /// outside the window.
    #[allow(clippy::too_many_arguments, reason = "a struct costs a percent of the time")]
    fn node<S: Side, const PV: bool>(
        &mut self,
        b: &Board,
        key: u64,
        quiet_plies: u32,
        mut depth: i32,
        ply: usize,
        mut alpha: i32,
        mut beta: i32,
        excluded: usize,
    ) -> i32 {
        if PV {
            self.memory.pv[ply].len = 0;
        }
        if depth <= 0 {
            return self.quiesce::<S>(b, quiet_plies, ply, alpha, beta);
        }
        if self.count_node() {
            return 0;
        }
        if let Some(score) = self.probe_tables::<S>(b, quiet_plies, ply) {
            return score;
        }

        // Nothing better than winning right away, nothing worse than having
        // lost already.
        alpha = alpha.max(ply as i32 - WIN);
        beta = beta.min(WIN - ply as i32 - 1);

        // Before the moves are generated, as a cut-off here needs none: only
        // positions that have moves get into the table. The other ends of the
        // search below still go first. Self-play gains 2 to 4% by this; long
        // searches with a table beyond the caches lose 1 to 3%, because the
        // entry has less time to arrive.
        let found = self.shared.table.probe(key, ply);
        let mut table_move = NO_MOVE;
        if let Some(e) = found {
            table_move = e.best;
            let cut = match e.bound {
                Bound::Exact => true,
                Bound::Lower => e.score >= beta,
                Bound::Upper => e.score <= alpha,
            };
            if !PV && cut && e.depth >= depth && alpha < beta && ply < MAX_PLY - 1 && excluded == NO_MOVE {
                return if quiet_plies >= 4 && self.is_draw(b, quiet_plies, ply) { DRAW } else { e.score };
            }
        }

        let mut list = MoveList::new();
        let capturing = captures::<S>(b, &mut list);
        if !capturing && !has_quiet::<S>(b) {
            return ply as i32 - WIN;
        }
        if let Some(score) = self.settled::<S>(b, capturing, quiet_plies, ply) {
            return score;
        }
        if alpha >= beta {
            return alpha;
        }

        let params = &self.memory.params;
        if table_move == NO_MOVE && depth >= params.iir_depth && !(capturing && list.len() == 1) {
            // Either the node is new and its moves are in poor order, or no
            // move was ever good enough here. Both deserve less effort.
            depth -= 1;
        }

        // Only the pruning rules ask for an estimate, so the depths between
        // them do without.
        let shallow = depth <= SHALLOW;
        let mut estimate = 0;
        if !capturing && !PV && (shallow || depth >= params.probcut_depth) {
            estimate = self.memory.eval.evaluate::<S>(b, ply);
            if let Some(e) = found {
                let tighter = match e.bound {
                    Bound::Exact => true,
                    Bound::Lower => e.score > estimate,
                    Bound::Upper => e.score < estimate,
                };
                if tighter && !is_decisive(e.score) {
                    estimate = e.score;
                }
            }
            // Without its best move the position is worth less than estimated.
            let prune = excluded == NO_MOVE && !is_decisive(beta);
            if shallow {
                if prune && estimate - params.rfp_margin * depth >= beta && !has_capture::<S::Opp>(b) {
                    return estimate;
                }
            } else if prune && estimate >= beta {
                // ProbCut: a much shallower search that clears beta by a
                // margin is trusted.
                let raised = beta + params.probcut_base + params.probcut_slope * depth;
                let score = self.node::<S, false>(b, key, quiet_plies, depth / 2 - 1, ply, raised - 1, raised, NO_MOVE);
                if self.stopped {
                    return 0;
                }
                if score >= raised {
                    return if is_decisive(score) { beta } else { score };
                }
            }
        }

        // Only now, because most nodes have ended above.
        if !capturing {
            quiets::<S>(b, &mut list);
        }
        self.memory.path[GAME_TAIL + ply] = *b;
        let new_depth = if list.len() == 1 { depth } else { depth - 1 };
        let mut extension = 0;
        if let Some(e) = found
            && depth >= self.memory.params.singular_depth
            && excluded == NO_MOVE
            && list.len() > 1
            && table_move < list.len()
            && e.depth >= depth - 3
            && e.bound != Bound::Upper
            && !is_decisive(e.score)
            && ply < MAX_PLY / 2
        {
            // Is the table move the only good one? If a shallow search of the
            // others stays well below its score, it is searched deeper.
            let target = e.score - self.memory.params.singular_margin * depth / 16;
            let score = self.node::<S, false>(b, key, quiet_plies, (depth - 1) / 2, ply, target - 1, target, table_move);
            if self.stopped {
                return 0;
            }
            if score < target {
                extension = 1;
            } else if target >= beta {
                // Two moves seem good enough for a cut-off.
                return target;
            }
        }
        let mut order = Order::new();
        if capturing {
            order.captures(&list, table_move, b);
        } else {
            order.quiets::<S, E>(&list, table_move, self.memory, ply);
        }
        if excluded != NO_MOVE {
            order.remove(excluded);
        }
        let old_alpha = alpha;
        let mut best = -INFINITE;
        let mut best_index = NO_MOVE;
        let mut searched = 0;

        while let Some(index) = order.next() {
            let m = list[index];
            let child = b.make::<S>(m);
            let child_plies = if m.is_irreversible() { 0 } else { quiet_plies + 1 };

            let mut reduction = 0;
            if !capturing && searched > 0 && depth <= 24 && best > -EVAL_LIMIT {
                let params = &self.memory.params;
                if !PV && shallow && estimate + params.futility_base + params.futility_slope * depth <= alpha {
                    // True for all the other moves as well.
                    break;
                }
                if depth >= 2 {
                    reduction = self.memory.reductions[depth.min(63) as usize][searched.min(63)] as i32;
                    if PV {
                        reduction -= params.lmr_pv;
                    }
                    reduction -= (self.memory.history.get::<S>(m) * params.lmr_history) >> 10;
                    reduction = (reduction >> 10).clamp(0, (new_depth - 1).max(0));
                }
            }
            let child_key = if new_depth > 0 { node_key::<S::Opp>(&child, child_plies) } else { 0 };
            if new_depth - reduction > 0 {
                self.shared.table.prefetch(child_key);
                // The move after this one too: by the time it is searched its
                // entry has arrived. Waiting for memory is the largest single
                // cost of the search.
                if let Some(next) = order.peek() {
                    let m = list[next];
                    let plies = if m.is_irreversible() { 0 } else { quiet_plies + 1 };
                    self.shared.table.prefetch(node_key::<S::Opp>(&b.make::<S>(m), plies));
                }
            }

            let mut score;
            if searched == 0 {
                // An extension belongs to the table move, which comes first.
                score = -self.node::<S::Opp, PV>(&child, child_key, child_plies, new_depth + extension, ply + 1, -beta, -alpha, NO_MOVE);
            } else {
                if PV {
                    // A null-window search writes no line. If its score is
                    // final, the one of an earlier move must not be taken.
                    self.memory.pv[ply + 1].len = 0;
                }
                score = -self.node::<S::Opp, false>(&child, child_key, child_plies, new_depth - reduction, ply + 1, -alpha - 1, -alpha, NO_MOVE);
                if reduction > 0 && score > alpha {
                    score = -self.node::<S::Opp, false>(&child, child_key, child_plies, new_depth, ply + 1, -alpha - 1, -alpha, NO_MOVE);
                }
                if PV && score > alpha && score < beta {
                    score = -self.node::<S::Opp, true>(&child, child_key, child_plies, new_depth, ply + 1, -beta, -alpha, NO_MOVE);
                }
            }
            if self.stopped {
                return 0;
            }
            searched += 1;

            if score > best {
                best = score;
                if score > alpha {
                    best_index = index;
                    alpha = score;
                    if PV {
                        self.extend_pv(ply, m);
                    }
                    if score >= beta {
                        if !capturing {
                            self.reward::<S>(&list, &order, index, depth, ply);
                        }
                        break;
                    }
                }
            }
        }

        if excluded != NO_MOVE {
            // Not the value of the position.
            return best;
        }
        let bound = if best >= beta {
            Bound::Lower
        } else if best > old_alpha {
            Bound::Exact
        } else {
            Bound::Upper
        };
        self.shared.table.store(key, ply, Entry { score: best, depth, bound, best: best_index });
        best
    }

    /// Resolves captures until the position is quiet, then evaluates it.
    ///
    /// Most nodes of the tree are here. They stay away from the transposition
    /// table: the trees are tiny, and one cache miss costs more than they do.
    fn quiesce<S: Side>(&mut self, b: &Board, quiet_plies: u32, ply: usize, mut alpha: i32, beta: i32) -> i32 {
        if self.count_node() {
            return 0;
        }
        if let Some(score) = self.probe_tables::<S>(b, quiet_plies, ply) {
            return score;
        }
        let mut list = MoveList::new();
        let capturing = captures::<S>(b, &mut list);
        if !capturing && !has_quiet::<S>(b) {
            return ply as i32 - WIN;
        }
        if let Some(score) = self.settled::<S>(b, capturing, quiet_plies, ply) {
            return score;
        }
        if !capturing {
            return self.memory.eval.evaluate::<S>(b, ply);
        }
        let mut order = Order::new();
        order.captures(&list, NO_MOVE, b);
        let mut best = -INFINITE;
        while let Some(index) = order.next() {
            let child = b.make::<S>(list[index]);
            let score = -self.quiesce::<S::Opp>(&child, 0, ply + 1, -beta, -alpha);
            if score > best {
                best = score;
                alpha = alpha.max(score);
                if alpha >= beta {
                    break;
                }
            }
        }
        best
    }

    /// The value of a position that needs no search, given that the side to
    /// move has a move: drawn by rule, or too deep.
    #[inline(always)]
    fn settled<S: Side>(&mut self, b: &Board, capturing: bool, quiet_plies: u32, ply: usize) -> Option<i32> {
        if quiet_plies >= 4 && self.is_draw(b, quiet_plies, ply) {
            return Some(DRAW);
        }
        if ply >= MAX_PLY - 1 {
            return Some(if capturing { DRAW } else { self.memory.eval.evaluate::<S>(b, ply) });
        }
        None
    }

    /// The draw rules: too many quiet king plies, or a position that occurred
    /// before on the path or in the game.
    fn is_draw(&self, b: &Board, quiet_plies: u32, ply: usize) -> bool {
        let here = GAME_TAIL + ply;
        quiet_plies >= DRAW_PLIES
            || (4..=quiet_plies as usize).step_by(2).any(|back| self.memory.path[here - back] == *b)
    }

    /// Exact value from the endgame tables, for any position they cover.
    #[inline(always)]
    fn probe_tables<S: Side>(&mut self, b: &Board, quiet_plies: u32, ply: usize) -> Option<i32> {
        let tables = self.shared.tables?;
        if !tables.covers(b) {
            return None;
        }
        Some(match decode(tables.probe::<S>(b), quiet_plies) {
            Outcome::Win(t) => TABLE_WIN - ply as i32 - t as i32,
            Outcome::Loss(0) => ply as i32 - WIN,
            Outcome::Loss(t) => ply as i32 + t as i32 - TABLE_WIN,
            // A drawn position keeps a trace of its material, so that the
            // engine still prefers the better side of a draw.
            Outcome::Draw => drawn_score::<S>(b),
        })
    }

    /// Counts a node; true when the search has to be abandoned.
    #[inline(always)]
    fn count_node(&mut self) -> bool {
        if self.stopped {
            return true;
        }
        self.nodes += 1;
        if self.nodes >= self.next_check {
            self.check_limits();
        }
        self.stopped
    }

    #[inline(always)]
    fn extend_pv(&mut self, ply: usize, m: Move) {
        let [line, next] = &mut self.memory.pv[ply..ply + 2] else { unreachable!() };
        line.moves[0] = m;
        line.moves[1..=next.len].copy_from_slice(&next.moves[..next.len]);
        line.len = next.len + 1;
    }

    /// Learns from a cut-off by the quiet move at index `good`, after the
    /// other used ones had failed to bring it.
    fn reward<S: Side>(&mut self, list: &MoveList, order: &Order, good: usize, depth: i32, ply: usize) {
        let m = list[good];
        let killers = &mut self.memory.killers[ply];
        if killers[0] != m {
            killers[1] = killers[0];
            killers[0] = m;
        }
        let params = &self.memory.params;
        let bonus = (depth * depth * params.history_slope).min(params.history_max);
        self.memory.history.update::<S>(m, bonus);
        // Most often the first move was good and there is nothing to lower.
        if order.used() > 1 {
            for (i, &other) in list.iter().enumerate() {
                if i != good && order.is_used(i) {
                    self.memory.history.update::<S>(other, -bonus);
                }
            }
        }
    }

    fn flush(&mut self) -> u64 {
        let fresh = self.nodes - self.flushed;
        self.flushed = self.nodes;
        self.shared.nodes.fetch_add(fresh, Relaxed) + fresh
    }

    #[cold]
    fn check_limits(&mut self) {
        let total = self.flush();
        if self.main
            && (total >= self.budget.nodes
                || self.shared.cancel.is_some_and(|flag| flag.load(Relaxed))
                || self.budget.hard.is_some_and(|t| Instant::now() >= t))
        {
            self.shared.stop.store(true, Relaxed);
        }
        self.stopped = self.shared.stop.load(Relaxed);
        let left = self.budget.nodes.saturating_sub(total).max(1);
        self.next_check = self.nodes + CHECK_INTERVAL.min(left);
    }
}

/// Score of a drawn table position: a few hundredths of a man per man that the
/// side to move is ahead.
#[inline(always)]
fn drawn_score<S: Side>(b: &Board) -> i32 {
    let worth = |pieces: u32| (pieces.count_ones() + 2 * (pieces & b.kings).count_ones()) as i32;
    3 * (worth(b.own::<S>()) - worth(b.enemy::<S>()))
}

/// Table key of a node. Positions close to the draw limit are kept apart from
/// the same position with a fresh counter; early on the counter is ignored.
#[inline(always)]
fn node_key<S: Side>(b: &Board, quiet_plies: u32) -> u64 {
    let h = hash::<S>(b);
    if quiet_plies < 14 { h } else { h ^ (quiet_plies as u64 / 4).wrapping_mul(0x9E6C_63D0_876A_3F6B) }
}

/// Yields move indices from the most to the least promising.
///
/// A key is a score with the move's index in its low byte, so no two are equal
/// and the next move is the largest key below the last one. That is a masked
/// maximum, which vectorises, without any writing. A sort would spend its time
/// on mispredicted branches, as the scores come in no particular order.
struct Order {
    keys: [MaybeUninit<i32>; MAX_MOVES + LANES],
    /// Number of moves, and how many of them are still to come.
    len: usize,
    left: usize,
    /// The key of the move handed out last.
    last: i32,
    /// The largest key below `last`, or `last` itself while it is not known.
    /// Half of the nodes end with their first move and never need another.
    next: i32,
}

/// Below every real key.
const NO_KEY: i32 = i32::MIN;
/// Keys are compared in groups; the last group is filled up with `NO_KEY`.
const LANES: usize = 8;

impl Order {
    /// An empty order. It is filled in place, because returning a filled one
    /// copies the whole kilobyte.
    #[inline(always)]
    const fn new() -> Order {
        Order { keys: [MaybeUninit::uninit(); MAX_MOVES + LANES], len: 0, left: 0, last: i32::MAX, next: NO_KEY }
    }

    /// Takes the scores of all moves. The move at index `first` comes before
    /// all others; an index outside the list does nothing.
    #[inline(always)]
    fn fill(&mut self, list: &MoveList, first: usize, score: impl Fn(Move) -> i32) {
        self.len = list.len();
        self.left = list.len();
        let mut largest = NO_KEY;
        for (i, (slot, &m)) in self.keys.iter_mut().zip(list.iter()).enumerate() {
            let key = score(m) << 8 | i as i32;
            slot.write(key);
            largest = largest.max(key);
        }
        self.keys[list.len()..][..LANES].write_copy_of_slice(&[NO_KEY; LANES]);
        if first < list.len() {
            largest = 1 << 30 | first as i32;
            self.keys[first].write(largest);
        }
        self.next = largest;
    }

    /// Big captures first, kings count most.
    #[inline(always)]
    fn captures(&mut self, list: &MoveList, first: usize, b: &Board) {
        self.fill(list, first, |m| {
            let taken = m.captured();
            (taken.count_ones() * 2 + (taken & b.kings).count_ones() * 5 + m.king_after()) as i32
        });
    }

    #[inline(always)]
    fn quiets<S: Side, E>(&mut self, list: &MoveList, first: usize, memory: &Memory<E>, ply: usize) {
        let killers = memory.killers[ply];
        self.fill(list, first, |m| {
            let score = memory.history.get::<S>(m);
            let score = if m == killers[1] { 1 << 19 } else { score };
            if m == killers[0] { 1 << 20 } else { score }
        });
    }

    #[inline(always)]
    fn keys(&self) -> &[[i32; LANES]] {
        // SAFETY: `fill` initialised the first `len + LANES` keys.
        unsafe { self.keys.get_unchecked(..self.len.next_multiple_of(LANES)).assume_init_ref() }.as_chunks().0
    }

    /// Takes a move out before the first call of `next`.
    #[inline(always)]
    fn remove(&mut self, index: usize) {
        self.keys[index].write(NO_KEY);
        self.left -= 1;
        self.next = self.last;
    }

    /// What `next` will return.
    #[inline(always)]
    fn peek(&mut self) -> Option<usize> {
        if self.left == 0 {
            return None;
        }
        if self.next == self.last {
            let mut best = [NO_KEY; LANES];
            for group in self.keys() {
                for (best, &key) in best.iter_mut().zip(group) {
                    *best = (*best).max(if key < self.last { key } else { NO_KEY });
                }
            }
            self.next = best.into_iter().fold(NO_KEY, i32::max);
        }
        Some((self.next & 255) as usize)
    }

    #[inline(always)]
    fn next(&mut self) -> Option<usize> {
        let index = self.peek()?;
        self.last = self.next;
        self.left -= 1;
        Some(index)
    }

    /// How many indices `next` has returned.
    #[inline(always)]
    fn used(&self) -> usize {
        self.len - self.left
    }

    /// Whether `next` has returned this index of the list.
    #[inline(always)]
    fn is_used(&self, index: usize) -> bool {
        self.keys().as_flattened()[index] >= self.last
    }
}

/// The legal root moves. In a won table position only those that make the
/// fastest progress are left, so that the win is converted before the draw
/// counter runs out.
pub fn root_moves(p: &Position, tables: Option<&Tables>) -> Vec<Move> {
    fn run<S: Side>(p: &Position, tables: Option<&Tables>) -> Vec<Move> {
        let mut list = MoveList::new();
        generate::<S>(&p.board, &mut list);
        let all = list.to_vec();
        let Some(tables) = tables.filter(|t| t.covers(&p.board)) else { return all };
        let Outcome::Win(t) = decode(tables.probe::<S>(&p.board), p.quiet_plies) else { return all };
        all.into_iter()
            .filter(|&m| {
                let child = p.board.make::<S>(m);
                if child.enemy::<S>() == 0 {
                    return true;
                }
                match decode(tables.probe::<S::Opp>(&child), 0) {
                    Outcome::Loss(after) => m.is_irreversible() || after < t,
                    _ => false,
                }
            })
            .collect()
    }
    match p.side {
        Color::White => run::<White>(p, tables),
        Color::Black => run::<Black>(p, tables),
    }
}
