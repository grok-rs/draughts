//! `selfplay rescore`: new scores for stored positions, from searches with more nodes.
//!
//! Order, boards, results and the mark of positions from searches stay as they
//! are, so a file and its rescored copy can be compared record by record.
//!
//! A record holds no history and no count of quiet plies, so every search
//! starts from a fresh position, also where the first score knew the game.

use crate::sample::Sample;
use shashki::board::{Color, Position};
use shashki::egdb::Tables;
use shashki::engine::{Engine, Limits, Options};
use shashki::eval::nnue::Network;
use shashki::score::is_decisive;
use std::error::Error;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const USAGE: &str = "\
usage: selfplay rescore --data FILE --out FILE [options]
  --from N --count N  only these records, default all
  --nodes N           search nodes for each, default 20000
  --threads T         default 1; the scores do not depend on it
  --tables DIR        endgame tables for search
  --network FILE      default the hand-written evaluation
  --option NAME=N     a number of the search, see `shashki params`; may be repeated
Positions of up to six pieces that the tables cover and those already scored as
won or lost keep their scores. FILE appears when it is complete.";

/// Neighbours in a file are from the same game and share a transposition
/// table; blocks do not, so that the result is the same with any number of
/// threads.
const BLOCK: usize = 256;
/// As in `generate`: beyond this all scores mean "won" to the trainer.
const SCORE_CAP: i32 = 3000;

struct Judge {
    options: Options,
    nodes: u64,
    /// Positions with at most so many pieces keep their scores.
    covered: u32,
}

impl Judge {
    /// The records of one block with new scores, and how many were searched.
    fn block(&self, records: &[[u8; Sample::SIZE]]) -> (Vec<[u8; Sample::SIZE]>, u64) {
        // A new engine and not one for all the blocks, so that no score can
        // depend on the blocks before.
        let mut engine = Engine::new(&self.options).expect("there was memory for one before");
        let (mut new, mut searched) = (records.to_vec(), 0);
        for record in &mut new {
            if let Some(s) = self.rescore(&mut engine, Sample::from_bytes(record)) {
                *record = s.to_bytes();
                searched += 1;
            }
        }
        (new, searched)
    }

    /// The sample with its new score, or `None` if it keeps the old one.
    fn rescore(&self, engine: &mut Engine, s: Sample) -> Option<Sample> {
        if s.board.occupied().count_ones() <= self.covered || i32::from(s.score).abs() >= SCORE_CAP {
            return None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let limits = Limits { stop: Some(stop.clone()), ..Limits::nodes(self.nodes) };
        engine.set_position(Position { board: s.board, side: Color::White, quiet_plies: 0 }, &[]);
        // A proven result does not change with more depth.
        let info = engine.go(&limits, |info| stop.store(is_decisive(info.score), Relaxed));
        (info.depth > 0).then(|| Sample { score: info.score.clamp(-SCORE_CAP, SCORE_CAP) as i16, ..s })
    }
}

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let (mut data, mut out, mut from, mut count) = (None, None, 0usize, usize::MAX);
    let (mut nodes, mut threads) = (20_000u64, 1usize);
    let mut options = Options { tables_alone: true, ..Default::default() };
    for pair in args.chunks(2) {
        let [flag, value] = pair else { return Err(USAGE.into()) };
        let number = || value.parse::<u64>().map_err(|_| format!("bad value for {flag}: {value}"));
        match flag.as_str() {
            "--data" => data = Some(value),
            "--out" => out = Some(value),
            "--from" => from = number()? as usize,
            "--count" => count = number()? as usize,
            "--nodes" => nodes = number()?.max(1),
            "--threads" => threads = number()?.max(1) as usize,
            "--tables" => options.tables = Some(Arc::new(Tables::open(value)?)),
            "--network" => options.network = Some(Arc::new(Network::load(value)?)),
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
    let (data, out) = (data.ok_or(USAGE)?, out.ok_or(USAGE)?);
    options.hash_kb = (nodes / 40).clamp(128, 4096) as usize;
    let bytes = std::fs::read(data).map_err(|e| format!("{data}: {e}"))?;
    let (records, rest) = bytes.as_chunks::<{ Sample::SIZE }>();
    if !rest.is_empty() {
        return Err(format!("{data}: not a whole number of records").into());
    }
    let end = from.saturating_add(count).min(records.len());
    let records = records.get(from..end).ok_or("--from is behind the last record")?;
    // Files are made with tables of six pieces: boards with seven have scores from a search.
    let covered = options.tables.as_deref().map_or(0, |t| t.max_pieces().min(6));
    Engine::new(&options)?; // without memory for it, say so now
    let judge = Judge { options, nodes, covered };

    let start = Instant::now();
    let (result, searched) = rescore(&judge, threads, records);
    let partial = format!("{out}.part");
    std::fs::write(&partial, result.as_flattened()).map_err(|e| format!("{partial}: {e}"))?;
    std::fs::rename(&partial, out).map_err(|e| format!("{out}: {e}"))?;
    let seconds = start.elapsed().as_secs_f64();
    println!("{} positions, {searched} searched, {:.0}/s", records.len(), records.len() as f64 / seconds);
    Ok(())
}

/// The records with new scores, and how many were searched.
fn rescore(judge: &Judge, threads: usize, records: &[[u8; Sample::SIZE]]) -> (Vec<[u8; Sample::SIZE]>, u64) {
    let blocks: Vec<_> = records.chunks(BLOCK).collect();
    let done = Mutex::new(vec![Vec::new(); blocks.len()]);
    let (next, searched) = (AtomicUsize::new(0), AtomicU64::new(0));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let i = next.fetch_add(1, Relaxed)
                    && let Some(block) = blocks.get(i)
                {
                    let (new, n) = judge.block(block);
                    searched.fetch_add(n, Relaxed);
                    done.lock().expect("judges do not panic")[i] = new;
                }
            });
        }
    });
    (done.into_inner().expect("judges do not panic").concat(), searched.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use shashki::Board;

    fn judge(covered: u32) -> Judge {
        Judge { options: Options { hash_kb: 128, ..Default::default() }, nodes: 1500, covered }
    }

    /// Men on their own first ranks, White with `missing` fewer.
    fn sample(missing: u32, score: i16, visited: bool) -> Sample {
        let start = Position::START.board;
        let mut white = start.white;
        (0..missing).for_each(|_| white &= white - 1);
        Sample { board: Board { white, ..start }, score, result: if visited { 0 } else { 1 }, visited }
    }

    #[test]
    fn only_scores_change_and_threads_do_not_matter() {
        let samples: Vec<_> = (0..600).map(|i| sample(i % 6, 7, i % 2 == 0)).collect();
        let records: Vec<_> = samples.iter().map(|s| s.to_bytes()).collect();
        let (one, searched) = rescore(&judge(6), 1, &records);
        assert_eq!(searched, 600);
        assert_eq!(one, rescore(&judge(6), 4, &records).0);
        // The same block at another place.
        assert_eq!(one[512..], rescore(&judge(6), 1, &records[512..]).0);
        for (old, new) in samples.iter().zip(&one) {
            let new = Sample::from_bytes(new);
            assert_eq!(Sample { score: 7, ..new }, *old);
            // For the side to move, which is White, also when it is behind.
            if old.board.white.count_ones() < 10 {
                assert!(new.score < -50, "{new:?}");
            }
        }
    }

    #[test]
    fn proven_scores_and_positions_of_the_tables_stay() {
        let records = [sample(0, 3000, false), sample(1, -3000, true)].map(|s| s.to_bytes());
        let (new, searched) = rescore(&judge(6), 1, &records);
        assert_eq!((new.as_slice(), searched), (records.as_slice(), 0));
        let records = [sample(0, 7, false).to_bytes()];
        assert_eq!(rescore(&judge(24), 1, &records), (records.to_vec(), 0));
    }
}
