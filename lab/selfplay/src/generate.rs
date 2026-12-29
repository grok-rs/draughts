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
//!
//! In a large collection most games run into boards of other games, and so do
//! their searches. `--part I/N` gives every process its own Nth of all boards,
//! by a hash: it opens only with those, writes only those of the visited, and
//! none twice. Processes with different I then never repeat each other there,
//! without knowing of each other. The positions between are not chosen, so
//! those of the games can still repeat.
//!
//! With `--endings` some games start from boards that searches of the other
//! games came across: 9 to 14 pieces and nobody knows yet who wins. That gives
//! results to boards that good moves do not lead to.
//!
//! With `--small` a second file gets boards that the tables cover. Where the
//! tables end the games no game has them, but an engine without tables asks its
//! network about them all the time.
//!
//! `game.rs` plays, `boards.rs` knows the part and the endings that wait.

use crate::boards::{Part, Random};
use crate::game::{Player, Rules};
use crate::sample::Sample;
use shashki::board::Position;
use shashki::egdb::Tables;
use shashki::engine::Options;
use shashki::eval::nnue::Network;
use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const USAGE: &str = "\
usage: selfplay generate --out FILE [options]
  --positions N      stop after about N positions, default 1000000
  --nodes N          search nodes per move, default 5000
  --threads T        default 1
  --starts FILE      sample uniformly from fresh FEN positions, one per line
  --tables DIR       endgame tables for search, those of up to six pieces
  --network FILE     network to play with, default the hand-written evaluation
  --seed N           any 64-bit number; different seeds give different games, default 1
  --visited N        positions from each search, besides that of the game, default 0
  --visited-nodes N  search nodes for each of them, about, default 2000
  --tables-end N     a game with N pieces or fewer ends with the result of the tables, default 0
  --plies A-B        random moves of an opening, default 10-16
  --level N          an opening is played if a search scores it below N, default 400
  --part I/N         openings and visited positions only from part I of N, I below N, each
                     board once; with N far above nodes / 40 too few are left to visit
  --known FILE       with --part: positions written before, whose boards are not used
                     again; may be repeated
  --endings N        percent of the games that start from an ending found by searches of
                     the others, default 0; needs --visited
  --ending-doubt N   in those games: about N nodes for visited positions that seem neither
                     drawn nor decided, default as many as for the others
  --small FILE       also boards of few pieces, about 4 a game, as `selfplay teacher
                     --distance` has them; needs --tables
  --option NAME=N    a number of the search, see `shashki params`; may be repeated
FILE appears when it is complete.";

/// The memory of a part has 2^this bits, 512 MiB. A hundred million boards in
/// it hide one new board in 43.
const PART_BITS: u32 = 32;

/// What the command line says.
struct Settings {
    out: PathBuf,
    positions: u64,
    threads: usize,
    seed: u64,
    starts: Vec<Position>,
    rules: Rules,
    /// Which part, of how many.
    part: Option<(u64, u64)>,
    known: Vec<String>,
    small: Option<PathBuf>,
    options: Options,
}

/// The two numbers of `A-B` or `I/N`.
fn pair(value: &str, separator: char) -> Option<(u64, u64)> {
    let (a, b) = value.split_once(separator)?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn parse(args: &[String]) -> Result<Settings, Box<dyn Error>> {
    let (mut out, mut positions, mut threads, mut seed) = (None, 1_000_000u64, 1usize, 1u64);
    let (mut rules, mut starts, mut options) = (Rules::default(), Vec::<Position>::new(), Options::default());
    let (mut part, mut known, mut small) = (None, Vec::new(), None);
    let mut words = args.iter();
    while let Some(flag) = words.next() {
        let value = words.next().ok_or(USAGE)?;
        let number = || value.parse::<u64>().map_err(|_| format!("bad value for {flag}: {value}"));
        match flag.as_str() {
            "--starts" => {
                starts = std::fs::read_to_string(value)?.lines().map(str::parse).collect::<Result<_, _>>()?;
                if starts.is_empty() || starts.iter().any(|p| p.quiet_plies != 0 || p.legal_moves().is_empty()) {
                    return Err("need playable fresh starting positions".into());
                }
            }
            "--out" => out = Some(PathBuf::from(value)),
            "--positions" => positions = number()?,
            "--nodes" => rules.nodes = number()?,
            "--threads" => threads = number()?.max(1) as usize,
            "--seed" => seed = number()?,
            "--visited" => rules.visited = number()? as usize,
            "--visited-nodes" => rules.visited_nodes = number()?,
            // Boards that the tables cover are never searched, and the networks play without tables: with a seventh size in the
            // folder no search would give a board of seven pieces any more.
            "--tables" => options.tables = Some(Arc::new(Tables::open_to(value, 6)?)),
            "--network" => options.network = Some(Arc::new(Network::load(value)?)),
            "--tables-end" => rules.tables_end = number()?.min(32) as u32,
            "--plies" => {
                rules.plies = pair(value, '-').filter(|(a, b)| a <= b && *b <= 1000).ok_or(format!("need A-B: {value}"))?;
            }
            "--level" => rules.level = number()?.min(i32::MAX as u64) as i32,
            "--part" => part = Some(pair(value, '/').filter(|(i, n)| i < n).ok_or(format!("need I/N, I below N: {value}"))?),
            "--known" => known.push(value.clone()),
            "--endings" => rules.endings = number()?,
            "--ending-doubt" => rules.ending_doubt = number()?,
            "--small" => small = Some(PathBuf::from(value)),
            "--option" => {
                let set = value
                    .split_once('=')
                    .is_some_and(|(name, number)| number.parse().is_ok_and(|number| options.params.set(name, number)));
                if !set {
                    return Err(format!("not a number of the search: {value}").into());
                }
            }
            _ => return Err(format!("unknown option: {flag}\n{USAGE}").into()),
        }
    }
    let covered = options.tables.as_ref().map_or(0, |t| t.max_pieces());
    let wrong = [
        (rules.tables_end > covered, "--tables-end needs --tables with so many pieces"),
        (rules.level == 0, "--level 0 leaves no opening"),
        (part.is_none() && !known.is_empty(), "--known goes with --part"),
        (part.is_some() && !starts.is_empty(), "--part cannot choose among --starts"),
        (rules.endings > 100, "--endings is a percentage"),
        (rules.endings > 0 && rules.visited == 0, "--endings needs --visited: the endings are among those positions"),
        (rules.endings == 0 && rules.ending_doubt > 0, "--ending-doubt goes with --endings"),
        (small.is_some() && covered == 0, "--small needs --tables"),
    ];
    if let Some((_, message)) = wrong.iter().find(|(wrong, _)| *wrong) {
        return Err((*message).into());
    }
    Ok(Settings { out: out.ok_or(USAGE)?, positions, threads, seed, starts, rules, part, known, small, options })
}

/// A file that has its name only when it is complete.
struct Output {
    path: PathBuf,
    partial: PathBuf,
    file: Mutex<File>,
}

impl Output {
    fn create(path: PathBuf, extension: &str) -> Result<Output, String> {
        let partial = path.with_extension(extension);
        let file = File::create(&partial).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Output { path, partial, file: Mutex::new(file) })
    }

    /// One write per game keeps the file whole and the samples of a game together.
    fn write(&self, samples: &[Sample]) -> Result<(), String> {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_bytes()).collect();
        self.file.lock().expect("writers do not panic").write_all(&bytes).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    fn finish(self) -> Result<(), String> {
        std::fs::rename(&self.partial, &self.path).map_err(|e| format!("{}: {e}", self.path.display()))
    }
}

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let Settings { out, positions, threads, seed, starts, rules, part, known, small, options } = parse(args)?;
    let part = part.map(|(index, of)| Arc::new(Part::new(index, of, PART_BITS)));
    for file in &known {
        part.as_ref().expect("parse has seen to it").learn(file).map_err(|e| format!("{file}: {e}"))?;
    }
    let file = Output::create(out, "part")?;
    let small = small.map(|path| Output::create(path, "small-part")).transpose()?;
    let players = (0..threads)
        .map(|_| {
            let mut player = Player::new(&rules, &options, small.is_some())?;
            (player.starts, player.part) = (starts.clone(), part.clone());
            Ok(player)
        })
        .collect::<Result<Vec<_>, std::collections::TryReserveError>>()?;

    let (written, games) = (AtomicU64::new(0), AtomicU64::new(0));
    let (from_endings, small_boards) = (AtomicU64::new(0), AtomicU64::new(0));
    let start = Instant::now();
    std::thread::scope(|scope| {
        let workers: Vec<_> = players
            .into_iter()
            .enumerate()
            .map(|(i, mut player)| {
                let (file, written, games, tables) = (&file, &written, &games, options.tables.as_deref());
                let (small, from_endings, small_boards) = (&small, &from_endings, &small_boards);
                // Mixed, so that neighbouring seeds share no games.
                let mut random = Random(Random(seed ^ Random(i as u64).next()).next());
                scope.spawn(move || -> Result<(), String> {
                    while written.load(Relaxed) < positions {
                        let samples = player.play(tables, &mut random);
                        file.write(&samples)?;
                        from_endings.fetch_add(player.from_ending as u64, Relaxed);
                        if let Some(small) = small {
                            small.write(&player.small)?;
                            small_boards.fetch_add(player.small.len() as u64, Relaxed);
                            player.small.clear();
                        }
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
    })?;
    file.finish()?;
    if rules.endings > 0 {
        println!("{} games from endings", from_endings.into_inner());
    }
    if let Some(small) = small {
        small.finish()?;
        println!("{} boards of few pieces", small_boards.into_inner());
    }
    // The last line is for programs.
    let (games, positions) = (games.into_inner(), written.into_inner());
    println!("{games} games, {positions} positions, {:.0}/s", positions as f64 / start.elapsed().as_secs_f64());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Settings, String> {
        let args: Vec<_> = format!("--out x {line}").split_whitespace().map(String::from).collect();
        parse(&args).map_err(|e| e.to_string())
    }

    /// Without the options for the collection the games are those of before.
    #[test]
    fn every_option_is_off_by_default() {
        let old = Rules {
            nodes: 5000,
            visited: 0,
            visited_nodes: 2000,
            plies: (10, 16),
            level: 400,
            tables_end: 0,
            endings: 0,
            ending_doubt: 0,
        };
        let s = read("").unwrap();
        assert_eq!(s.rules, old);
        assert!(s.part.is_none() && s.small.is_none() && s.known.is_empty() && s.starts.is_empty());
        let s = read("--nodes 700 --visited 3 --visited-nodes 90").unwrap();
        assert_eq!(s.rules, Rules { nodes: 700, visited: 3, visited_nodes: 90, ..old });
    }

    #[test]
    fn options_are_read_and_checked() {
        let s = read("--visited 4 --plies 12-20 --level 200 --part 3/96 --known a --known b --endings 23 --ending-doubt 20000")
            .unwrap();
        assert_eq!(
            s.rules,
            Rules { visited: 4, plies: (12, 20), level: 200, endings: 23, ending_doubt: 20000, ..Rules::default() }
        );
        assert_eq!((s.part, s.known), (Some((3, 96)), vec!["a".to_string(), "b".to_string()]));
        for wrong in [
            "--plies 12", "--plies 20-12", "--level 0", "--part 96/96", "--part 3", "--known a", "--endings 23",
            "--visited 4 --endings 101", "--visited 4 --ending-doubt 9000", "--small y", "--tables-end 6", "--plies",
        ] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }
}
