//! `selfplay generate`: training positions from self-play.
//!
//! Each thread plays its own games with a small node budget. A game opens with
//! random moves, or with a random placement so that kings and thin positions
//! are represented. Only game adjudication determines the training result.
//!
//! Only positions without a capture for the side to move are written, because
//! only those are ever evaluated.
//!
//! With `--visited` it also writes positions that the searches evaluated on the
//! way. They differ much from those of the games: half of them are two or more
//! men up or down, against a seventh. Each gets the score of a search of its
//! own, and no result.

use shashki::bitboard::{RANK_1, RANK_8};
use shashki::board::{Board, Color, Position, White};
use shashki::egdb::Tables;
use shashki::engine::{Engine, Limits, Options};
use shashki::eval::nnue::Network;
use shashki::movegen::has_capture;
use shashki::score::is_decisive;
use crate::sample::Sample;
use std::error::Error;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const USAGE: &str = "\
usage: selfplay generate --out FILE [options]
  --positions N      stop after about N positions, default 1000000
  --nodes N          search nodes per move, default 5000
  --threads T        default 1
  --starts FILE      sample uniformly from fresh FEN positions, one per line
  --tables DIR       endgame tables for search
  --network FILE     network to play with, default the hand-written evaluation
  --seed N           any 64-bit number; different seeds give different games, default 1
  --visited N        positions from each search, besides that of the game, default 0
  --visited-nodes N  search nodes for each of them, default 2000
  --option NAME=N    a number of the search, see `shashki params`; may be repeated
FILE appears when it is complete.";

/// Share of games, in 1/16, that start from a random placement.
const PLACEMENT_SHARE: u64 = 3;
/// Scores beyond this all mean "won" to the trainer.
const SCORE_CAP: i32 = 3000;

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let (mut out, mut positions, mut nodes, mut threads, mut seed) = (None, 1_000_000u64, 5000u64, 1usize, 1u64);
    let (mut visited, mut visited_nodes) = (0usize, 2000u64);
    let mut starts = Vec::<Position>::new();
    let mut options = Options::default();
    let mut words = args.iter();
    while let Some(flag) = words.next() {
        let value = words.next().ok_or(USAGE)?;
        let number = || value.parse::<u64>().map_err(|_| format!("bad value for {flag}: {value}"));
        match flag.as_str() {
            "--starts" => {
                starts = std::fs::read_to_string(value)?.lines().map(str::parse).collect::<Result<_,_>>()?;
                if starts.is_empty() || starts.iter().any(|p| p.quiet_plies != 0 || p.legal_moves().is_empty()) {
                    return Err("need playable fresh starting positions".into());
                }
            }
            "--out" => out = Some(PathBuf::from(value)),
            "--positions" => positions = number()?,
            "--nodes" => nodes = number()?,
            "--threads" => threads = number()?.max(1) as usize,
            "--seed" => seed = number()?,
            "--visited" => visited = number()? as usize,
            "--visited-nodes" => visited_nodes = number()?,
            "--tables" => options.tables = Some(Arc::new(Tables::open(value)?)),
            "--network" => options.network = Some(Arc::new(Network::load(value)?)),
            "--option" => {
                let set = value.split_once('=').is_some_and(|(name, number)| {
                    number.parse().is_ok_and(|number| options.params.set(name, number))
                });
                if !set {
                    return Err(format!("not a number of the search: {value}").into());
                }
            }
            _ => return Err(format!("unknown option: {flag}\n{USAGE}").into()),
        }
    }
    // At 5000 nodes a move, searches get as deep with 128 KiB as with 4 MiB,
    // and what fits into the second-level cache is 5% faster.
    options.hash_kb = (nodes / 40).clamp(128, 4096) as usize;
    let path = out.ok_or(USAGE)?;
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    let partial = path.with_extension("part");
    let file = Mutex::new(std::fs::File::create(&partial).map_err(failed)?);
    let small = Options { hash_kb: (visited_nodes / 40).clamp(128, 4096) as usize, ..options.clone() };
    let players = (0..threads)
        .map(|_| {
            // A second engine, so that the games are the same as without it.
            let judge = if visited > 0 { Some(Engine::new(&small)?) } else { None };
            Ok(Player { engine: Engine::new(&options)?, nodes, judge, visited, visited_nodes, starts: starts.clone() })
        })
        .collect::<Result<Vec<_>, std::collections::TryReserveError>>()?;

    let (written, games) = (AtomicU64::new(0), AtomicU64::new(0));
    let start = Instant::now();
    std::thread::scope(|scope| {
        let workers: Vec<_> = players
            .into_iter()
            .enumerate()
            .map(|(i, mut player)| {
                let (file, written, games, tables) = (&file, &written, &games, options.tables.as_deref());
                // Mixed, so that neighbouring seeds share no games.
                let mut random = Random(Random(seed ^ Random(i as u64).next()).next());
                scope.spawn(move || -> std::io::Result<()> {
                    while written.load(Relaxed) < positions {
                        let samples = play(&mut player, tables, &mut random);
                        // One write per game keeps the file whole and the
                        // samples of a game together.
                        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_bytes()).collect();
                        file.lock().expect("writers do not panic").write_all(&bytes)?;
                        let n = written.fetch_add(samples.len() as u64, Relaxed) + samples.len() as u64;
                        let g = games.fetch_add(1, Relaxed) + 1;
                        if g.is_multiple_of(10_000) {
                            let rate = n as f64 / start.elapsed().as_secs_f64();
                            println!("{g} games, {n} positions, {rate:.0}/s");
                        }
                    }
                    Ok(())
                })
            })
            .collect();
        workers.into_iter().try_for_each(|w| w.join().expect("game thread panicked"))
    })
    .map_err(failed)?;
    std::fs::rename(&partial, &path).map_err(failed)?;
    let (games, positions) = (games.into_inner(), written.into_inner());
    println!("{games} games, {positions} positions, {:.0}/s", positions as f64 / start.elapsed().as_secs_f64());
    Ok(())
}

/// A starting position that is neither finished nor decided.
fn opening(engine: &mut Engine, random: &mut Random) -> Position {
    loop {
        let p = if random.below(16) < PLACEMENT_SHARE { placement(random) } else { random_moves(random) };
        if p.legal_moves().is_empty() {
            continue;
        }
        engine.set_position(p, &[]);
        if engine.go(&Limits::nodes(2000), |_| {}).score.abs() < 400 {
            return p;
        }
    }
}

fn random_moves(random: &mut Random) -> Position {
    let mut p = Position::START;
    // Fewer than ten random plies lead to so few positions that games repeat.
    for _ in 0..10 + random.below(7) {
        let moves = p.legal_moves();
        if moves.is_empty() {
            break;
        }
        p = p.make(moves[random.below(moves.len() as u64) as usize]);
    }
    p
}

/// Equal or nearly equal numbers of pieces on random squares, some crowned.
fn placement(random: &mut Random) -> Position {
    let mut b = Board { white: 0, black: 0, kings: 0 };
    let men = 3 + random.below(6) as u32;
    let kings = random.below(5);
    for is_white in [true, false] {
        let count = men + random.below(4).saturating_sub(2) as u32;
        let promotion = if is_white { RANK_8 } else { RANK_1 };
        let mut placed = 0;
        while placed < count {
            let bit = 1u32 << random.below(32);
            if b.occupied() & bit != 0 {
                continue;
            }
            if random.below(16) < kings {
                b.kings |= bit;
            } else if bit & promotion != 0 {
                continue;
            }
            if is_white { b.white |= bit } else { b.black |= bit }
            placed += 1;
        }
    }
    let side = if random.below(2) == 0 { Color::White } else { Color::Black };
    Position { board: b, side, quiet_plies: 0 }
}

/// The board with the side to move turned to White.
fn own_view(p: &Position) -> Board {
    if p.side == Color::White { p.board } else { p.board.flipped() }
}

struct Player {
    starts: Vec<Position>,
    engine: Engine,
    nodes: u64,
    /// Searches the positions visited by `engine`.
    judge: Option<Engine>,
    visited: usize,
    visited_nodes: u64,
}

impl Player {
    /// Some of the positions evaluated since the last call, with scores.
    fn visited(&mut self, random: &mut Random) -> Vec<Sample> {
        let Some(judge) = &mut self.judge else { return Vec::new() };
        // About four times as many as needed, to choose from. Not a divisor of
        // anything, so that the choice does not follow the shape of the tree.
        let interval = (self.nodes / (4 * self.visited as u64)) as u32 | 1;
        let mut boards = self.engine.visited(interval);
        let mut samples = Vec::new();
        while samples.len() < self.visited && !boards.is_empty() {
            let board = boards.swap_remove(random.below(boards.len() as u64) as usize);
            let stop = Arc::new(AtomicBool::new(false));
            let limits = Limits { stop: Some(stop.clone()), ..Limits::nodes(self.visited_nodes) };
            judge.set_position(Position { board, side: Color::White, quiet_plies: 0 }, &[]);
            let info = judge.go(&limits, |info| stop.store(is_decisive(info.score), Relaxed));
            if info.depth > 0 {
                let score = info.score.clamp(-SCORE_CAP, SCORE_CAP) as i16;
                samples.push(Sample { board, score, result: 0, visited: true });
            }
        }
        samples
    }
}

/// Plays one game and returns its quiet positions with the result filled in,
/// and those visited by its searches.
fn play(player: &mut Player, _tables: Option<&Tables>, random: &mut Random) -> Vec<Sample> {
    let (engine, nodes) = (&mut player.engine, player.nodes);
    let start = if player.starts.is_empty() {
        opening(engine, random)
    } else {
        player.starts[random.below(player.starts.len() as u64) as usize]
    };
    player.visited(random);
    let engine = &mut player.engine;
    engine.new_game();
    let stop = Arc::new(AtomicBool::new(false));
    let limits = Limits { stop: Some(stop.clone()), ..Limits::nodes(nodes) };
    let mut moves = Vec::new();
    let mut boards = Vec::new();
    let mut samples: Vec<(Color, Sample)> = Vec::new();
    let mut visited = Vec::new();
    let result = loop {
        let engine = &mut player.engine;
        engine.set_position(start, &moves);
        let p = *engine.position();
        let view = own_view(&p);
        let for_white = |own: i8| if p.side == Color::White { own } else { -own };
        let legal = p.legal_moves();
        if legal.is_empty() {
            break for_white(-1);
        }
        boards.push(p);
        if shashki::game::draw(&boards).is_some() {
            break 0;
        }
        let capturing = has_capture::<White>(&view);
        let best = if capturing && legal.len() == 1 {
            // Nothing to decide, and positions with captures are not recorded.
            legal[0]
        } else {
            // A proven result does not change with more depth.
            stop.store(false, Relaxed);
            let info = engine.go(&limits, |info| stop.store(is_decisive(info.score), Relaxed));
            // Without a finished depth the score means nothing.
            let score = if info.depth > 0 { info.score } else { 0 };
            if !capturing && info.depth > 0 {
                let score = score.clamp(-SCORE_CAP, SCORE_CAP) as i16;
                samples.push((p.side, Sample { board: view, score, result: 0, visited: false }));
            }
            let best = info.best().expect("there are legal moves");
            if !is_decisive(score) {
                visited.extend(player.visited(random));
            }
            best
        };
        moves.push(best);
    };
    samples
        .into_iter()
        .map(|(side, s)| Sample { result: if side == Color::White { result } else { -result }, ..s })
        .chain(visited)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The search is deterministic, so a repeated opening is a repeated game.
    #[test]
    fn openings_rarely_repeat() {
        let mut random = Random(9);
        let boards: std::collections::HashSet<_> = (0..20_000).map(|_| random_moves(&mut random).board).collect();
        assert!(boards.len() > 19_800, "{} of 20000 openings are different", boards.len());
    }

    fn player(nodes: u64, visited: usize) -> Player {
        let engine = || Engine::new(&Options { hash_kb: 128, ..Default::default() }).unwrap();
        Player { starts: Vec::new(), engine: engine(), nodes, judge: (visited > 0).then(engine), visited, visited_nodes: 300 }
    }

    /// They come on top of the same games, are quiet, and are other positions.
    #[test]
    fn visited_positions_come_on_top() {
        let (mut plain, mut more) = (player(1000, 0), player(1000, 2));
        let (mut a, mut b) = (Random(11), Random(11));
        let (mut games, mut seen) = (Vec::new(), Vec::new());
        for _ in 0..40 {
            let game = play(&mut plain, None, &mut a);
            let all = play(&mut more, None, &mut b);
            // The choice among the visited uses random numbers of its own game only.
            b = Random(a.0);
            let (visited, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|s| s.visited);
            assert_eq!(rest, game);
            games.extend(game);
            seen.extend(visited);
        }
        assert!(seen.len() > games.len(), "{} {}", seen.len(), games.len());
        assert!(seen.iter().all(|s| s.board.is_valid() && s.result == 0 && !has_capture::<White>(&s.board)));
        // Few of them are positions of a game.
        let boards: std::collections::HashSet<_> = games.iter().map(|s| s.board).collect();
        assert!(seen.iter().filter(|s| boards.contains(&s.board)).count() * 4 < seen.len());
        // The scores are for the side to move.
        let agree = seen.iter().filter(|s| s.board.white.count_ones() > s.board.black.count_ones() + 1);
        assert!(agree.clone().filter(|s| s.score > 0).count() * 10 > 8 * agree.count());
    }

    /// Labels are from the side to move's view at every ply.
    #[test]
    fn labels_have_the_right_sign() {
        let mut player = player(500, 0);
        let mut random = Random(5);
        let (mut agree, mut disagree) = (0, 0);
        for _ in 0..40 {
            for s in play(&mut player, None, &mut random) {
                assert!(s.board.is_valid() && !has_capture::<White>(&s.board));
                let material = |pieces: u32| (pieces.count_ones() + 2 * (pieces & s.board.kings).count_ones()) as i32;
                let ahead = material(s.board.white) - material(s.board.black);
                if ahead.abs() >= 2 && s.result != 0 {
                    if ahead.signum() == s.result as i32 { agree += 1 } else { disagree += 1 }
                }
            }
        }
        assert!(agree > 5 * disagree, "{agree} {disagree}");
    }
}
