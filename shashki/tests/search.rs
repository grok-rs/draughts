//! Behaviour of the whole engine.

mod common;

use common::Rng;
use shashki::board::{Color, DRAW_PLIES, Position};
use shashki::egdb::{Tables, build::build};
use shashki::engine::{Engine, Limits, Options};
use shashki::params::Params;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

fn random_position(rng: &mut Rng, max: u32, kings: u32) -> Position {
    let side = if rng.below(2) == 0 { Color::White } else { Color::Black };
    Position { board: rng.board(max, kings), side, quiet_plies: 0 }
}

/// Whatever the limits, the answer is a legal move, or none if there is none.
#[test]
fn always_a_legal_move() {
    let mut rng = Rng(21);
    for threads in [1, 3] {
        let mut engine = Engine::new(&Options { threads, hash_kb: 1 << 10, ..Default::default() }).unwrap();
        for i in 0..400 {
            let p = random_position(&mut rng, 12, i % 9);
            engine.set_position(p, &[]);
            let limits = match i % 4 {
                0 => Limits::nodes(1),
                1 => Limits::nodes(3000),
                2 => Limits::move_time(Duration::ZERO),
                _ => Limits::depth(6),
            };
            let info = engine.go(&limits, |_| {});
            let legal = p.legal_moves();
            assert_eq!(info.best().is_none(), legal.is_empty(), "{p}");
            let mut line = p;
            for &m in &info.pv {
                assert!(line.legal_moves().contains(&m), "{p} {:?}", info.pv);
                line = line.make(m);
            }
        }
    }
}

/// Nothing a tuner may try breaks the search.
#[test]
fn every_parameter_may_take_its_extreme_values() {
    let mut rng = Rng(22);
    for &(name, _, min, max, _) in Params::LIST {
        for value in [min, max] {
            let mut params = Params::default();
            assert!(params.set(name, value));
            let mut engine = Engine::new(&Options { hash_kb: 1 << 10, params, ..Default::default() }).unwrap();
            for i in 0..20 {
                let p = random_position(&mut rng, 12, i % 3);
                engine.set_position(p, &[]);
                let best = engine.go(&Limits::nodes(5000), |_| {}).best();
                assert!(best.map_or(p.legal_moves().is_empty(), |m| p.legal_moves().contains(&m)), "{name} {value} {p}");
            }
        }
    }
}

#[test]
fn fixed_limits_are_deterministic_and_exact() {
    let run = |limits: &Limits| {
        let mut engine = Engine::new(&Options { hash_kb: 4 << 10, ..Default::default() }).unwrap();
        let info = engine.go(limits, |_| {});
        (info.nodes, info.score, info.pv)
    };
    for limits in [Limits::depth(12), Limits::nodes(54_321)] {
        assert_eq!(run(&limits), run(&limits));
    }
    assert_eq!(run(&Limits::nodes(54_321)).0, 54_321);
}

#[test]
fn time_limits_are_kept() {
    let mut engine = Engine::new(&Options::default()).unwrap();
    for ms in [5, 50] {
        let start = Instant::now();
        engine.go(&Limits::move_time(Duration::from_millis(ms)), |_| {});
        let spent = start.elapsed();
        assert!(spent >= Duration::from_millis(ms) && spent < Duration::from_millis(ms + 25), "{spent:?}");
    }
}

#[test]
fn the_stop_flag_ends_the_search() {
    let mut engine = Engine::new(&Options { threads: 2, ..Default::default() }).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let limits = Limits { stop: Some(stop.clone()), ..Default::default() };
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            stop.store(true, Relaxed);
        });
        assert!(engine.go(&limits, |_| {}).best().is_some());
    });
    // A flag that was set before the search is not forgotten.
    assert!(engine.go(&limits, |_| {}).best().is_some());

    stop.store(false, Relaxed);
    let last = engine.go(&limits, |info| stop.store(info.depth >= 5, Relaxed));
    assert!(last.depth >= 5);
}

/// Material in hundredths of a man for the side to move, searched full width
/// without any pruning rule: captures are always resolved.
fn plain(p: &Position, depth: u32, mut alpha: i32, beta: i32) -> i32 {
    let moves = p.legal_moves();
    if moves.is_empty() {
        return -5000;
    }
    if depth == 0 && !moves[0].is_capture() {
        let worth = |pieces: u32| (100 * pieces.count_ones() + 200 * (pieces & p.board.kings).count_ones()) as i32;
        let white = worth(p.board.white) - worth(p.board.black);
        return if p.side == Color::White { white } else { -white };
    }
    for m in moves {
        alpha = alpha.max(-plain(&p.make(m), depth.saturating_sub(1), -beta, -alpha));
        if alpha >= beta {
            break;
        }
    }
    alpha
}

/// Reductions and pruning may delay a combination but must not hide it: what
/// wins two men by force within nine plies, the engine sees at depth 12.
#[test]
fn finds_combinations() {
    let mut rng = Rng(41);
    let mut engine = Engine::new(&Options { hash_kb: 8 << 10, ..Default::default() }).unwrap();
    let (mut found, mut missed) = (0, Vec::new());
    while found < 150 {
        let mut p = Position::START;
        for _ in 0..8 + rng.below(24) {
            let moves = p.legal_moves();
            if moves.is_empty() {
                break;
            }
            p = p.make(moves[rng.below(moves.len() as u32) as usize]);
        }
        if plain(&p, 0, -9000, 9000).abs() > 100 || plain(&p, 5, 199, 200) < 200 {
            continue;
        }
        found += 1;
        engine.new_game();
        engine.set_position(p, &[]);
        let score = engine.go(&Limits::depth(12), |_| {}).score;
        // The first search is shallow. What the engine rejects may be refuted
        // further down, so a deeper unpruned search has the last word.
        if score < 120 && plain(&p, 9, 199, 200) >= 200 {
            missed.push(format!("{p} {score}"));
        }
    }
    assert!(missed.is_empty(), "{} of {found} missed: {missed:#?}", missed.len());
}

/// Plays won table positions to the end against the longest defence, with the
/// draw counter running.
#[test]
fn won_endings_are_won() {
    let dir = std::env::temp_dir().join(format!("shashki-search-{}", std::process::id()));
    build(&dir, 4, 2).unwrap();
    let tables = Arc::new(Tables::open(&dir).unwrap());
    let options = Options { hash_kb: 1 << 10, tables: Some(tables.clone()), ..Default::default() };
    let mut engine = Engine::new(&options).unwrap();
    let mut rng = Rng(77);
    let mut won = 0;
    while won < 150 {
        let start = random_position(&mut rng, 3, 4);
        if !tables.covers(&start.board) {
            continue;
        }
        engine.set_position(start, &[]);
        if engine.go(&Limits::nodes(2000), |_| {}).score < 6500 {
            continue;
        }
        won += 1;
        let mut moves = Vec::new();
        loop {
            engine.set_position(start, &moves);
            let p = *engine.position();
            assert!(p.quiet_plies < DRAW_PLIES, "{start} was drawn by the counter");
            let Some(m) = engine.go(&Limits::nodes(2000), |_| {}).best() else {
                assert_ne!(p.side, start.side, "{start} was lost");
                break;
            };
            moves.push(m);
            assert!(moves.len() < 400);
        }
    }
    drop(engine);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every reported line can be played, also where a win cuts the search short.
#[test]
fn reported_lines_are_legal() {
    let mut engine = Engine::new(&Options { hash_kb: 4 << 10, ..Default::default() }).unwrap();
    let mut rng = Rng(77);
    let special: Position = "W:WKf4,Ka5,c5,Kd6,Kc7,Kd8:BKe1,h8".parse().unwrap();
    for i in 0..150 {
        let p = if i == 0 { special } else { random_position(&mut rng, 6, 6) };
        engine.new_game();
        engine.set_position(p, &[]);
        engine.go(&Limits::nodes(if i == 0 { 60_000 } else { 10_000 }), |info| {
            let mut line = p;
            for &m in &info.pv {
                assert!(line.legal_moves().contains(&m), "{p} {:?}", info.pv);
                line = line.make(m);
            }
        });
    }
}

/// A position given with a draw counter but without its moves is not compared
/// with the boards of the game searched before.
#[test]
fn earlier_games_are_forgotten() {
    let start: Position = "W:WKd6:BKc3:0".parse().unwrap();
    let options = Options { hash_kb: 1 << 10, ..Default::default() };
    let mut used = Engine::new(&options).unwrap();
    let mut rng = Rng(5);
    for _ in 0..100 {
        let (mut p, mut moves) = (start, Vec::new());
        for _ in 0..8 {
            let legal = p.legal_moves();
            if legal.is_empty() {
                break;
            }
            let m = legal[rng.below(legal.len() as u32) as usize];
            p = p.make(m);
            moves.push(m);
        }
        used.new_game();
        used.set_position(start, &moves);
        used.go(&Limits::nodes(500), |_| {});
        // A sibling of the last position, as a plain position.
        used.new_game();
        used.set_position(p, &[]);
        let after_game = used.go(&Limits::nodes(2000), |_| {});
        let mut fresh = Engine::new(&options).unwrap();
        fresh.set_position(p, &[]);
        let alone = fresh.go(&Limits::nodes(2000), |_| {});
        assert_eq!((after_game.score, after_game.pv), (alone.score, alone.pv), "{p}");
    }
}
