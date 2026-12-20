//! Evaluations that are not made twice.
//!
//! A search comes back to its boards: an iteration repeats most of the one
//! before, windows are opened and searched again, moves are played in another
//! order. Of all boards that it asks about, 45% are still here.
//!
//! It is for networks with the layers of [`super::deep`] only: the benchmark
//! needs 21% fewer cycles with it, games with 50,000 nodes a move need 15%
//! fewer, and two benchmarks that share a core 28% less time. Other networks
//! are so fast that looking here costs as much as it saves.

use crate::board::{Board, Side};
use crate::eval::Evaluator;
use crate::hash::hash;
use crate::score::EVAL_LIMIT;
use crate::tt::{HugePages, prefetch};

/// Two mebibytes for every thread, the best size in games. Long searches gain
/// 4% from twice as much when two of them share a core, and lose 8% with half.
const PAIRS: usize = 1 << 16;

/// The answer to one question, with all of the question, so that it is never
/// taken for the answer to another.
#[derive(Clone, Copy)]
struct Entry {
    /// White's pieces, and Black's in the upper half.
    pieces: u64,
    /// The kings, the side to move in the 16 bits above them, and above these
    /// the value.
    rest: u64,
}

impl Entry {
    /// No side to move has this number.
    const EMPTY: Entry = Entry { pieces: 0, rest: 0xFFFF << 32 };

    #[inline(always)]
    fn new<S: Side>(b: &Board, value: i32) -> Entry {
        const { assert!(EVAL_LIMIT <= i16::MAX as i32) };
        Entry {
            pieces: b.white as u64 | (b.black as u64) << 32,
            rest: b.kings as u64 | (S::COLOR as u64) << 32 | (value as u64) << 48,
        }
    }

    #[inline(always)]
    fn same_question(&self, other: &Entry) -> bool {
        (self.pieces ^ other.pieces) | (self.rest ^ other.rest) << 16 == 0
    }

    #[inline(always)]
    fn value(&self) -> i32 {
        (self.rest as i64 >> 48) as i32
    }
}

/// Two entries in one cache line, the one used last first.
#[derive(Clone, Copy)]
#[repr(align(32))]
struct Pair([Entry; 2]);

/// An evaluator that remembers what it said.
///
/// The values depend on nothing but the board, the side to move and the
/// evaluator, which is never exchanged: they stay true in the next search and
/// in the next game.
///
/// `Nnue` learns nothing of a board that is found here, so it has to start from
/// another than the parent more often. That costs little of what is saved.
pub struct Cached<E> {
    eval: E,
    /// `PAIRS` of them. Huge pages spare 1.5% of the time.
    pairs: Vec<Pair, HugePages>,
}

impl<E> Cached<E> {
    pub fn new(eval: E) -> Cached<E> {
        let mut pairs = Vec::with_capacity_in(PAIRS, HugePages);
        pairs.resize(PAIRS, Pair([Entry::EMPTY; 2]));
        Cached { eval, pairs }
    }

    /// Where a board belongs.
    #[inline(always)]
    fn place<S: Side>(b: &Board) -> usize {
        (hash::<S>(b) >> (64 - PAIRS.ilog2())) as usize
    }
}

impl<E: Evaluator> Evaluator for Cached<E> {
    #[inline(always)]
    fn evaluate<S: Side>(&mut self, b: &Board, ply: usize) -> i32 {
        let (question, place) = (Entry::new::<S>(b, 0), Self::place::<S>(b));
        let Pair(pair) = &mut self.pairs[place];
        if pair[0].same_question(&question) {
            return pair[0].value();
        }
        if pair[1].same_question(&question) {
            pair.swap(0, 1);
            return pair[0].value();
        }
        let value = self.eval.evaluate::<S>(b, ply);
        *pair = [Entry::new::<S>(b, value), pair[0]];
        value
    }

    #[inline(always)]
    fn prepare<S: Side>(&self, b: &Board) {
        prefetch(&self.pairs[Self::place::<S>(b)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Black, White};

    /// Says something else about every board and side, and counts.
    struct Counting(u32);

    impl Evaluator for Counting {
        fn evaluate<S: Side>(&mut self, b: &Board, _ply: usize) -> i32 {
            self.0 += 1;
            (hash::<S>(b) % (2 * EVAL_LIMIT as u64 + 1)) as i32 - EVAL_LIMIT
        }
    }

    #[test]
    fn answers_are_those_of_the_evaluator() {
        let mut cached = Cached::new(Counting(0));
        let mut state = 1u64;
        let mut random = |below: u32| {
            state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (state >> 33) as u32 % below
        };
        // Some hundred boards, many of which differ in one square or in the
        // kings only, then more than there is room for.
        for (count, squares) in [(200_000, 4), (1_000_000, 8)] {
            for _ in 0..count {
                let (white, black) = (random(1 << squares), random(1 << squares) << 24);
                let b = Board { white, black, kings: (white | black) & random(4) };
                assert_eq!(cached.evaluate::<White>(&b, 0), Counting(0).evaluate::<White>(&b, 0));
                assert_eq!(cached.evaluate::<Black>(&b, 0), Counting(0).evaluate::<Black>(&b, 0));
            }
            let asked = 2 * count;
            assert!(cached.eval.0 < asked / if squares == 4 { 100 } else { 1 }, "{} of {asked}", cached.eval.0);
        }
    }

    /// Also for a board without pieces, which looks most like no entry.
    #[test]
    fn the_second_answer_costs_nothing() {
        let mut cached = Cached::new(Counting(0));
        for (i, b) in [Board { white: 0, black: 0, kings: 0 }, Board::START].iter().enumerate() {
            for _ in 0..3 {
                assert_eq!(cached.evaluate::<White>(b, 0), Counting(0).evaluate::<White>(b, 0));
                assert_eq!(cached.evaluate::<Black>(b, 0), Counting(0).evaluate::<Black>(b, 0));
                assert_eq!(cached.eval.0, 2 * (i as u32 + 1));
            }
        }
    }
}
