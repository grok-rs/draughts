//! Sample unique, nonterminal quiet boards, with White representing the mover.
//! Targets are exact for the table's 30-ply clock from zero, without history.
//!
//! With `--distance` the score says how near a win or loss is as well: the
//! fewer plies to the next capture or man move, the larger. A network that
//! learns it prefers the shortest way of converting a won ending.
use crate::sample::Sample;
use shashki::bitboard::{RANK_1, RANK_8};
use shashki::board::White;
use shashki::egdb::Outcome;
use shashki::movegen::{has_capture, has_quiet};
use shashki::{Board, Color, Position, Tables};
use std::collections::HashSet;
use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};

struct Rng(u64);

impl Rng {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 32) as u32 % limit
    }

    fn board(&mut self, pieces: u32) -> Board {
        let white = 1 + self.below(pieces - 1);
        let mut board = Board {
            white: 0,
            black: 0,
            kings: 0,
        };
        for i in 0..pieces {
            let mut bit = 1 << self.below(32);
            while board.occupied() & bit != 0 {
                bit = 1 << self.below(32);
            }
            if i < white {
                board.white |= bit;
            } else {
                board.black |= bit;
            }
            if bit & (if i < white { RANK_8 } else { RANK_1 }) != 0 || self.below(3) == 0 {
                board.kings |= bit;
            }
        }
        board
    }
}

/// Score of a distance-labelled board, in the engine's units: `sigmoid(score
/// / 100)` expected points. 900 for a win one ply from conversion, falling
/// evenly to 300 at the 30-ply limit; a loss is the negative, a draw 0.
fn distance_score(outcome: Outcome) -> i16 {
    let near = |t: u32| 300 + (30 - t.clamp(1, 30) as i16) * 600 / 29;
    match outcome {
        Outcome::Win(t) => near(t),
        Outcome::Draw => 0,
        Outcome::Loss(t) => -near(t),
    }
}

fn label(outcome: Outcome) -> i8 {
    match outcome {
        Outcome::Win(_) => 1,
        Outcome::Draw => 0,
        Outcome::Loss(_) => -1,
    }
}

/// What the tables say about a board with White to move: the result, and as
/// score how near it is.
pub fn solved(tables: &Tables, board: Board) -> Option<Sample> {
    let outcome = tables.outcome(&Position { board, side: Color::White, quiet_plies: 0 })?;
    Some(Sample { board, score: distance_score(outcome), result: label(outcome), visited: false })
}

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    const USAGE: &str = "usage: teacher TABLES TRAIN HELD SEED PERCENT [--distance] [--pieces N]";
    let [dir, train, held, seed, scale, options @ ..] = args else {
        return Err(USAGE.into());
    };
    let (mut distance, mut most) = (false, 6);
    let mut options = options.iter();
    while let Some(option) = options.next() {
        match option.as_str() {
            "--distance" => distance = true,
            "--pieces" => most = options.next().ok_or(USAGE)?.parse()?,
            _ => return Err(USAGE.into()),
        }
    }
    let tables = Tables::open(dir)?;
    let scale: usize = scale.parse()?;
    if !(1..=3000).contains(&scale) || !(2..=6).contains(&most) || tables.max_pieces() < most {
        return Err("need tables up to --pieces (2 to 6, default 6) and a percentage from 1 to 3000".into());
    }
    let mut rng = Rng(seed.parse()?);
    let mut train = BufWriter::new(File::create_new(train)?);
    let mut held = BufWriter::new(File::create_new(held)?);
    for (pieces, size) in (2..=most).zip([1200, 50000, 650000, 1300000, 2000000]) {
        let n = size * scale / 100;
        let mut seen = HashSet::with_capacity(n);
        let mut counts = [0usize; 3];
        for _ in 0..(100 * n).min(400_000_000) {
            let board = rng.board(pieces);
            if has_capture::<White>(&board)
                || !has_quiet::<White>(&board)
                || !seen.insert((board.white, board.black, board.kings))
            {
                continue;
            }
            let sample = solved(&tables, board).ok_or("uncovered board")?;
            counts[(sample.result + 1) as usize] += 1;
            // The trainer reads result directly, and with `--distance` also
            // the score. No fitted score or game outcome.
            let sample = Sample { score: if distance { sample.score } else { 0 }, ..sample };
            let file = if seen.len() % 20 == 1 {
                &mut held
            } else {
                &mut train
            };
            file.write_all(&sample.to_bytes())?;
            if seen.len() == n {
                break;
            }
        }
        // Above 100% the few boards of a small number of pieces run out: then nearly all of them are here.
        if seen.len() != n && scale <= 100 {
            return Err("sampling budget exhausted".into());
        }
        println!("{pieces} pieces: {} unique boards, loss/draw/win {counts:?}", seen.len());
    }
    train.flush()?;
    held.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legal_boards_and_side_to_move_labels() {
        let mut rng = Rng(301);
        for n in 2..=6 {
            for _ in 0..1000 {
                let b = rng.board(n);
                assert_eq!(b.occupied().count_ones(), n);
                assert!(b.is_valid() && b.white != 0 && b.black != 0);
            }
        }
        assert_eq!(
            [
                label(Outcome::Loss(1)),
                label(Outcome::Draw),
                label(Outcome::Win(1))
            ],
            [-1, 0, 1]
        );
    }

    #[test]
    fn nearer_wins_score_higher() {
        assert_eq!(distance_score(Outcome::Win(1)), 900);
        assert_eq!(distance_score(Outcome::Win(30)), 300);
        assert_eq!(distance_score(Outcome::Draw), 0);
        for t in 1..30 {
            assert!(distance_score(Outcome::Win(t)) > distance_score(Outcome::Win(t + 1)));
            assert_eq!(distance_score(Outcome::Loss(t)), -distance_score(Outcome::Win(t)));
        }
        assert_eq!(distance_score(Outcome::Win(40)), 300);
    }
}
