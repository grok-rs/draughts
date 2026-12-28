//! The boards that games begin with and that searches come across: which of
//! them a process may use, and which wait for a game of their own.

use crate::sample::Sample;
use shashki::board::Board;
use std::io::{BufRead, Read};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The endings that games start from: how many pieces, and what a short search
/// thinks of them. Below 40 points 99% were drawn, above 250 97% won. From 8
/// pieces more than half of the positions had been in other games already, from
/// more a quarter.
pub const ENDING_PIECES: Range<u32> = 9..15;
pub const ENDING_SCORES: Range<i32> = 40..250;
/// So many of them wait in each thread.
const MOST_ENDINGS: usize = 1024;

pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// The boards that belong to this process, and which of them it has used.
/// Boards are seen by the side to move, as in the file.
pub struct Part {
    index: u64,
    of: u64,
    /// One bit for each value of a hash.
    used: Vec<AtomicU64>,
}

impl Part {
    /// The memory has 2^`bits` bits.
    pub fn new(index: u64, of: u64, bits: u32) -> Part {
        Part { index, of, used: (0..1usize << (bits - 6)).map(|_| AtomicU64::new(0)).collect() }
    }

    fn hash(b: &Board) -> u64 {
        Random(Random(b.white as u64 | (b.black as u64) << 32).next() ^ b.kings as u64).next()
    }

    pub fn has(&self, b: &Board) -> bool {
        Part::hash(b) % self.of == self.index
    }

    /// Whether `b` belongs here and is new. It is not new again.
    pub fn take(&self, b: &Board) -> bool {
        let bit = Part::hash(b) / self.of % (64 * self.used.len() as u64);
        let mask = 1 << (bit % 64);
        self.has(b) && self.used[(bit / 64) as usize].fetch_or(mask, Relaxed) & mask == 0
    }

    /// Takes the boards of a file of samples.
    pub fn learn(&self, path: &str) -> std::io::Result<()> {
        let mut file = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(path)?);
        let mut record = [0; Sample::SIZE];
        while !file.fill_buf()?.is_empty() {
            file.read_exact(&mut record)?;
            self.take(&Sample::from_bytes(&record).board);
        }
        Ok(())
    }
}

/// Endings that searches of ordinary games came across, for games of their own.
#[derive(Default)]
pub struct Endings(Vec<Board>);

impl Endings {
    /// Keeps a board that fits. When full, it takes the place of another.
    pub fn keep(&mut self, board: Board, score: i32, random: &mut Random) {
        if !ENDING_PIECES.contains(&board.piece_count()) || !ENDING_SCORES.contains(&score.abs()) {
            return;
        }
        if self.0.len() < MOST_ENDINGS {
            self.0.push(board);
        } else {
            self.0[random.below(MOST_ENDINGS as u64) as usize] = board;
        }
    }

    /// Any of them; it is gone then.
    pub fn take(&mut self, random: &mut Random) -> Option<Board> {
        let count = self.0.len() as u64;
        (count > 0).then(|| self.0.swap_remove(random.below(count) as usize))
    }

    #[cfg(test)]
    pub fn boards(&self) -> &[Board] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(random: &mut Random, pieces: u32) -> Board {
        let mut b = Board { white: 0, black: 0, kings: 0 };
        while b.piece_count() < pieces {
            let bit = 1 << random.below(32);
            if b.occupied() & bit == 0 {
                if b.piece_count().is_multiple_of(2) {
                    b.white |= bit
                } else {
                    b.black |= bit
                }
                b.kings |= bit;
            }
        }
        b
    }

    /// Every board belongs to one part, and is new there once.
    #[test]
    fn a_part_gives_each_board_once() {
        let mut random = Random(4);
        let parts: Vec<_> = (0..5).map(|i| Part::new(i, 5, 20)).collect();
        let boards: Vec<_> = (0..2000).map(|_| board(&mut random, 12)).collect();
        for b in &boards {
            assert_eq!(parts.iter().filter(|p| p.has(b)).count(), 1);
        }
        let taken = |b: &&Board| parts.iter().filter(|p| p.take(b)).count() == 1;
        // The memory is a hash, so a few new ones count as used.
        assert!(boards.iter().filter(taken).count() > 1980);
        assert_eq!(boards.iter().filter(taken).count(), 0);
        for part in &parts {
            let share = boards.iter().filter(|b| part.has(b)).count();
            assert!((300..500).contains(&share), "{share}");
        }
    }

    /// The store has a limit, and what comes later still gets in.
    #[test]
    fn endings_wait_in_a_small_store() {
        let (mut random, mut endings) = (Random(3), Endings::default());
        let boards: Vec<_> = (0..2 * MOST_ENDINGS).map(|i| board(&mut random, 9 + i as u32 % 6)).collect();
        boards.iter().for_each(|&b| endings.keep(b, -100, &mut random));
        assert_eq!(endings.boards().len(), MOST_ENDINGS);
        assert!(endings.boards().iter().filter(|b| boards[MOST_ENDINGS..].contains(b)).count() > MOST_ENDINGS / 2);
        let first = endings.take(&mut random).unwrap();
        assert!(boards.contains(&first) && !endings.boards().contains(&first));
        while endings.take(&mut random).is_some() {}
        let (few, many) = (board(&mut random, 8), board(&mut random, 15));
        for (board, score) in [(few, 100), (many, 100), (first, 39), (first, -250)] {
            endings.keep(board, score, &mut random);
            assert!(endings.boards().is_empty());
        }
    }
}
