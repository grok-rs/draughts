//! Sample unique, nonterminal quiet boards, with White representing the mover.
//! Targets are exact for the table's 30-ply clock from zero, without history.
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

fn label(outcome: Outcome) -> i8 {
    match outcome {
        Outcome::Win(_) => 1,
        Outcome::Draw => 0,
        Outcome::Loss(_) => -1,
    }
}

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let [dir, train, held, seed, scale] = args else {
        return Err("usage: teacher TABLES TRAIN HELD SEED PERCENT".into());
    };
    let tables = Tables::open(dir)?;
    let scale: usize = scale.parse()?;
    if !(1..=100).contains(&scale) || tables.max_pieces() < 6 {
        return Err("need 2-6 piece tables and a percentage from 1 to 100".into());
    }
    let mut rng = Rng(seed.parse()?);
    let mut train = BufWriter::new(File::create_new(train)?);
    let mut held = BufWriter::new(File::create_new(held)?);
    for (pieces, size) in (2..=6).zip([1200, 50000, 650000, 1300000, 2000000]) {
        let n = size * scale / 100;
        let mut seen = HashSet::with_capacity(n);
        let mut counts = [0usize; 3];
        for _ in 0..100 * n {
            let board = rng.board(pieces);
            if has_capture::<White>(&board)
                || !has_quiet::<White>(&board)
                || !seen.insert((board.white, board.black, board.kings))
            {
                continue;
            }
            let p = Position {
                board,
                side: Color::White,
                quiet_plies: 0,
            };
            let result = label(tables.outcome(&p).ok_or("uncovered board")?);
            counts[(result + 1) as usize] += 1;
            // The trainer reads result directly. No fitted score or game outcome.
            let sample = Sample {
                board,
                result,
                score: 0,
                visited: false,
            };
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
        if seen.len() != n {
            return Err("sampling budget exhausted".into());
        }
        println!("{pieces} pieces: {n} unique boards, loss/draw/win {counts:?}");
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
}
