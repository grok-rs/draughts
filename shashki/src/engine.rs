//! The public face of the engine.

use crate::board::{Board, Position};
use crate::egdb::Tables;
use crate::eval::Evaluator;
use crate::eval::cached::Cached;
use crate::eval::endgame::Endgame;
use crate::eval::hce::Handcrafted;
use crate::eval::nnue::{Network, Nnue};
use crate::moves::Move;
use crate::params::Params;
use crate::score::{MAX_PLY, WIN};
use crate::search::{Budget, Memory, OwnLine, Shared, Task, root_moves, search};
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
    /// Endgame principles (`eval::endgame`) before the evaluation, such as
    /// Petrov's triangle. Off by default, so that training data and matches
    /// stay as they were.
    pub endgame: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { threads: 1, hash_kb: 64 << 10, tables: None, network: None, params: Params::default(), endgame: false }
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

#[cfg(feature = "visited")]
use crate::eval::visited::Visited;
#[cfg(not(feature = "visited"))]
type Visited<E> = E;

#[cfg(feature = "visited")]
fn evaluator<E>(eval: E) -> Visited<E> {
    Visited::new(eval)
}
#[cfg(not(feature = "visited"))]
fn evaluator<E>(eval: E) -> E {
    eval
}

/// Per-thread state, for every kind of evaluation.
enum Threads {
    Network(Vec<Memory<Visited<Endgame<Nnue>>>>),
    Deep(Vec<Memory<Visited<Endgame<Cached<Nnue>>>>>),
    Handcrafted(Vec<Memory<Visited<Endgame<Handcrafted>>>>),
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
        Engine::with_cache(options, true)
    }

    /// `new`, where `cache` says whether a deep network has `Cached` before
    /// it. Without, for tests, the engine must search the same.
    fn with_cache(options: &Options, cache: bool) -> Result<Engine, TryReserveError> {
        fn memories<E>(options: &Options, eval: impl Fn() -> E) -> Vec<Memory<Visited<Endgame<E>>>> {
            let memory = |_| Memory::new(evaluator(Endgame::new(eval(), options.endgame)), options.params.clone());
            (0..options.threads.max(1)).map(memory).collect()
        }
        let threads = match &options.network {
            Some(network) if cache && network.is_deep() => {
                Threads::Deep(memories(options, || Cached::new(Nnue::new(network.clone()))))
            }
            Some(network) => Threads::Network(memories(options, || Nnue::new(network.clone()))),
            None => Threads::Handcrafted(memories(options, || Handcrafted)),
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
            Threads::Deep(t) => t.iter_mut().for_each(Memory::forget),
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

    /// Boards evaluated since the last call, with the side to move as White:
    /// every `interval`th, where `interval` is what the last call said. The
    /// first call only begins.
    #[cfg(feature = "visited")]
    pub fn visited(&mut self, interval: u32) -> Vec<Board> {
        match &mut self.threads {
            Threads::Network(t) => t.iter_mut().flat_map(|m| m.evaluator().take(interval)).collect(),
            Threads::Deep(t) => t.iter_mut().flat_map(|m| m.evaluator().take(interval)).collect(),
            Threads::Handcrafted(t) => t.iter_mut().flat_map(|m| m.evaluator().take(interval)).collect(),
        }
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
            Threads::Deep(t) => job.run(t, limits, report),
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
            nodes: OwnLine(AtomicU64::new(0)),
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
                    let task = Task { root: self.position, game: self.game, moves, first_depth, budget, main: false };
                    search(shared, memory, task, |_| {});
                });
            }
            let task = Task { root: self.position, game: self.game, moves, first_depth: 1, budget, main: true };
            let list = search(&shared, first, task, |it| {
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
        last.nodes = shared.nodes.0.load(Relaxed);
        last.time = elapsed();
        // An unfinished iteration may already have found something better.
        if last.pv.first() != Some(&best.mv) {
            last.pv = best.pv;
            last.score = best.score;
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::nnue::tests::{random_deep_file, random_file};

    /// Games of a few moves from some positions: the nodes, score and line of
    /// every search, and with the feature `visited` the boards it evaluated.
    fn games(engine: &mut Engine, limits: &Limits) -> Vec<(u64, i32, Vec<Move>, Vec<Board>)> {
        let mut results = vec![];
        for fen in [
            "W:Wa1,c1,e1,g1,b2,d2,f2,h2,a3,c3,e3,g3:Bb6,d6,f6,h6,a7,c7,e7,g7,b8,d8,f8,h8",
            "B:Wa3,c3,d2,e3,f2,g3,h4,e1,g1:Ba5,b6,c5,d6,f6,h6,e7,g7,f8",
            "W:WKa1,c3,e1,h2:BKb8,d6,h6,g7",
        ] {
            engine.new_game();
            let start: Position = fen.parse().unwrap();
            let mut moves = vec![];
            for _ in 0..4 {
                engine.set_position(start, &moves);
                #[cfg(feature = "visited")]
                engine.visited(7);
                let info = engine.go(limits, |_| {});
                #[cfg(feature = "visited")]
                let boards = engine.visited(7);
                #[cfg(not(feature = "visited"))]
                let boards = vec![];
                let Some(best) = info.best() else { break };
                results.push((info.nodes, info.score, info.pv, boards));
                moves.push(best);
            }
        }
        results
    }

    /// The cache of a deep network changes nothing but the time.
    #[test]
    fn the_cache_makes_no_difference() {
        for (seed, cases) in [(3, 1), (4, 128)] {
            let network = Arc::new(Network::from_bytes(&random_deep_file(&mut { seed }, 128, cases)).unwrap());
            let options = Options { network: Some(network), hash_kb: 16 << 10, ..Default::default() };
            let run = |cache| games(&mut Engine::with_cache(&options, cache).unwrap(), &Limits::nodes(20_000));
            assert_eq!(run(true), run(false), "{cases} cases");
        }
    }

    /// Endgame principles change nothing where they do not apply. Trades in the
    /// last of the games, an ending, lead to a run to the crown.
    #[test]
    fn endgame_principles_leave_other_positions_alone() {
        let run = |endgame| games(&mut Engine::new(&Options { endgame, hash_kb: 4 << 10, ..Default::default() }).unwrap(), &Limits::nodes(20_000));
        assert!(run(true)[..8] == run(false)[..8]);
    }

    /// Three kings catch a lone king within the fifteen-move rule by Petrov's
    /// method, also when the lone king defends with the same principles. The
    /// positions are hard ones: 10 to 13 moves with best play.
    #[test]
    fn three_kings_catch_a_lone_king_by_principle() {
        for fen in ["W:WKh8,Ka1,Kd2:BKd8", "W:WKh2,Kf4,Kc7:BKa3", "W:WKa1,Kd2,Kh8:BKd8", "W:WKb4,Kh4,Ke7:BKa7"] {
            let mut engine = Engine::new(&Options { endgame: true, hash_kb: 4 << 10, ..Default::default() }).unwrap();
            let mut history: Vec<Position> = vec![fen.parse().unwrap()];
            let mut moves = vec![];
            while crate::game::result(&history).is_none() && moves.len() < 40 {
                engine.set_position(history[0], &moves);
                let best = engine.go(&Limits::nodes(25_000), |_| {}).best().unwrap();
                history.push(history.last().unwrap().make(best));
                moves.push(best);
            }
            // The rules count again after a sacrifice of the catch.
            assert_eq!(crate::game::result(&history), Some("White wins"), "{fen}");
        }
    }

    /// A table beyond the caches is searched in another order, see `Searcher`,
    /// with the same results. Also the same boards are evaluated, so `note` is
    /// called once for each.
    #[test]
    fn a_far_table_makes_no_difference() {
        let plain = Arc::new(Network::from_bytes(&random_file(&mut 5, 128)).unwrap());
        let deep = Arc::new(Network::from_bytes(&random_deep_file(&mut 6, 128, 1)).unwrap());
        for network in [None, Some(plain), Some(deep)] {
            let deep = network.as_ref().is_some_and(|n| n.is_deep());
            let run = |far| {
                let options = Options { network: network.clone(), hash_kb: 4 << 10, ..Default::default() };
                let mut engine = Engine::new(&options).unwrap();
                engine.table.pretend_far(far);
                games(&mut engine, &Limits::nodes(20_000))
            };
            assert!(run(true) == run(false), "network {}, deep {deep}", network.is_some());
        }
    }
}
