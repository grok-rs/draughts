//! The public face of the engine.

use crate::board::{Board, Position};
use crate::egdb::Tables;
use crate::eval::Evaluator;
use crate::eval::hce::Handcrafted;
use crate::eval::nnue::{Network, Nnue};
use crate::moves::Move;
use crate::params::Params;
use crate::score::{MAX_PLY, WIN};
use crate::search::{Budget, Memory, Searcher, Shared, root_moves};
use crate::tt::Table;
use std::collections::TryReserveError;
use std::mem::DropGuard;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// When to stop thinking. Every set limit applies; with none set the search
/// runs until it is stopped. WebAssembly in a browser has no clock: there the
/// limits of time do nothing, and `Info::time` is zero.
#[derive(Clone, Debug, Default)]
pub struct Limits {
    pub depth: Option<u32>,
    pub nodes: Option<u64>,
    /// Exact time for this move.
    pub move_time: Option<Duration>,
    /// Remaining time and increment of the side to move; the engine decides
    /// how much of it to spend.
    pub clock: Option<(Duration, Duration)>,
    /// The search ends soon after this flag is set, from any thread or from
    /// the report. The engine never changes it: one that is set already ends
    /// the search as soon as there is a move to play.
    pub stop: Option<Arc<AtomicBool>>,
}

impl Limits {
    pub fn depth(depth: u32) -> Limits {
        Limits { depth: Some(depth), ..Default::default() }
    }
    pub fn nodes(nodes: u64) -> Limits {
        Limits { nodes: Some(nodes), ..Default::default() }
    }
    pub fn move_time(time: Duration) -> Limits {
        Limits { move_time: Some(time), ..Default::default() }
    }

    fn budget(&self, start: Option<Instant>) -> Budget {
        let mut budget = Budget {
            depth: self.depth.unwrap_or(u32::MAX).max(1),
            nodes: self.nodes.unwrap_or(u64::MAX),
            soft: None,
            hard: self.move_time.and_then(|t| start?.checked_add(t)),
        };
        if let (Some((left, increment)), Some(start)) = (self.clock, start) {
            let usable = left.saturating_sub(Duration::from_millis(20).min(left / 4));
            let share = usable / 30 + increment * 3 / 4;
            let soft = start + share.min(usable / 2);
            let hard = start + (share * 4).min(usable / 2);
            budget.soft = Some(soft);
            budget.hard = Some(budget.hard.map_or(hard, |h| h.min(hard)));
        }
        budget
    }
}

/// `None` where the platform has no clock.
fn now() -> Option<Instant> {
    cfg_select! {
        all(target_family = "wasm", target_os = "unknown") => None,
        _ => Some(Instant::now()),
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Number of threads that search, at least one.
    pub threads: usize,
    /// Transposition table size in KiB.
    pub hash_kb: usize,
    /// Endgame tables. Any number of engines can share them.
    pub tables: Option<Arc<Tables>>,
    /// Shared like the tables; `None` uses the hand-written evaluation.
    pub network: Option<Arc<Network>>,
    /// Numbers of the search.
    pub params: Params,
}

impl Default for Options {
    fn default() -> Options {
        Options { threads: 1, hash_kb: 64 << 10, tables: None, network: None, params: Params::default() }
    }
}

/// Progress report and final result of a search.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Info {
    /// Last completed depth.
    pub depth: u32,
    /// For the side to move, on the scale of [`crate::score`].
    pub score: i32,
    /// Nodes over all threads.
    pub nodes: u64,
    pub time: Duration,
    /// Principal variation; its first move is the move to play. Empty only
    /// when the side to move has no legal move.
    pub pv: Vec<Move>,
}

impl Info {
    pub fn best(&self) -> Option<Move> {
        self.pv.first().copied()
    }
}

/// Per-thread state, for either kind of evaluation.
enum Threads {
    Network(Vec<Memory<Nnue>>),
    Handcrafted(Vec<Memory<Handcrafted>>),
}

/// A search with its memory: the transposition table and what its threads have
/// learned. It is made once and used for many positions.
pub struct Engine {
    table: Table,
    tables: Option<Arc<Tables>>,
    threads: Threads,
    position: Position,
    /// Boards of the game before `position`.
    game: Vec<Board>,
}

impl core::fmt::Debug for Engine {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Engine").field("position", &self.position).finish_non_exhaustive()
    }
}

impl Engine {
    /// Fails when there is no memory for the transposition table.
    pub fn new(options: &Options) -> Result<Engine, TryReserveError> {
        let count = options.threads.max(1);
        let threads = match &options.network {
            Some(network) => {
                let memory = |_| Memory::new(Nnue::new(network.clone()), options.params.clone());
                Threads::Network((0..count).map(memory).collect())
            }
            None => {
                let memory = |_| Memory::new(Handcrafted, options.params.clone());
                Threads::Handcrafted((0..count).map(memory).collect())
            }
        };
        Ok(Engine {
            table: Table::new(options.hash_kb)?,
            tables: options.tables.clone(),
            threads,
            position: Position::START,
            game: Vec::new(),
        })
    }

    /// Forgets everything learned from earlier positions.
    pub fn new_game(&mut self) {
        self.table.clear();
        match &mut self.threads {
            Threads::Network(t) => t.iter_mut().for_each(Memory::forget),
            Threads::Handcrafted(t) => t.iter_mut().for_each(Memory::forget),
        }
    }

    /// Sets the position to search: `start` followed by `moves`. The moves
    /// must be legal; the search uses them to see repetitions.
    pub fn set_position(&mut self, start: Position, moves: &[Move]) {
        self.game.clear();
        self.position = moves.iter().fold(start, |p, &m| {
            self.game.push(p.board);
            p.make(m)
        });
    }

    pub fn position(&self) -> &Position {
        &self.position
    }

    /// Permille of the transposition table used by the current search.
    pub fn hash_full(&self) -> usize {
        self.table.permille_used()
    }

    /// Searches the current position. `report` is called after every
    /// completed depth.
    pub fn go(&mut self, limits: &Limits, report: impl FnMut(&Info)) -> Info {
        self.table.next_age();
        let job = Job {
            table: &self.table,
            tables: self.tables.as_deref(),
            position: &self.position,
            game: &self.game,
        };
        match &mut self.threads {
            Threads::Network(t) => job.run(t, limits, report),
            Threads::Handcrafted(t) => job.run(t, limits, report),
        }
    }
}

/// One call of `Engine::go`.
struct Job<'a> {
    table: &'a Table,
    tables: Option<&'a Tables>,
    position: &'a Position,
    game: &'a [Board],
}

impl Job<'_> {
    fn run<E: Evaluator + Send>(&self, threads: &mut [Memory<E>], limits: &Limits, mut report: impl FnMut(&Info)) -> Info {
        let start = now();
        let elapsed = || start.map_or(Duration::ZERO, |start| start.elapsed());
        let mut last = Info { depth: 0, score: 0, nodes: 0, time: Duration::ZERO, pv: Vec::new() };
        let moves = root_moves(self.position, self.tables);
        if moves.is_empty() {
            last.score = -WIN;
            return last;
        }
        let shared = Shared {
            table: self.table,
            tables: self.tables,
            cancel: limits.stop.as_deref(),
            stop: AtomicBool::new(false),
            nodes: AtomicU64::new(0),
        };
        let budget = limits.budget(start);
        let (first, helpers) = threads.split_first_mut().expect("at least one thread");
        let best = std::thread::scope(|scope| {
            // The scope waits for the helpers, which run until they are told
            // to stop. That must happen even if this thread panics.
            let _stop = DropGuard::new((), |()| shared.stop.store(true, Relaxed));
            for (i, memory) in helpers.iter_mut().enumerate() {
                let (moves, shared) = (moves.clone(), &shared);
                let budget = Budget { depth: MAX_PLY as u32, nodes: u64::MAX, soft: None, hard: None };
                // Every other helper starts a ply deeper, so the threads
                // spread over two depths and feed each other.
                let first_depth = 1 + (i as u32 + 1) % 2;
                scope.spawn(move || {
                    Searcher::new(shared, memory, budget, false).run(self.position, self.game, moves, first_depth, |_| {});
                });
            }
            let list = Searcher::new(&shared, first, budget, true).run(self.position, self.game, moves, 1, |it| {
                last = Info {
                    depth: it.depth,
                    score: it.best.score,
                    nodes: it.nodes,
                    time: elapsed(),
                    pv: it.best.pv.clone(),
                };
                report(&last);
            });
            list.into_iter().next().expect("the root has moves")
        });
        last.nodes = shared.nodes.load(Relaxed);
        last.time = elapsed();
        // An unfinished iteration may already have found something better.
        if last.pv.first() != Some(&best.mv) {
            last.pv = best.pv;
            last.score = best.score;
        }
        last
    }
}
