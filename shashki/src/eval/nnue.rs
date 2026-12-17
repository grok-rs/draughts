//! Neural network evaluation, for a network trained elsewhere and loaded from
//! a file (`EvalFile`). Without one the engine uses [`super::hce`].
//!
//! ```text
//! 128 inputs x 2 views -> width accumulators x 2 -> clipped square -> 1 of BUCKETS outputs
//! ```
//!
//! The width is a property of the file: any multiple of 64 up to `MAX_WIDTH`.
//!
//! An input is a (piece kind, square) pair seen by one player: own men, own
//! kings, enemy men, enemy kings. The other player's view is the same network
//! on the board turned by 180 degrees, so one weight matrix serves both. The
//! view of the side to move always comes first in the output layer. The output
//! weights are chosen by the number of pieces.
//!
//! The accumulators are sums of weight columns, so they can be updated by
//! adding and subtracting the few columns that differ between two boards. The
//! cache keeps every accumulator *together with the board it belongs to* and
//! computes the difference from the boards. Nothing has to be undone and
//! nothing can become stale.

use crate::board::{Board, Side};
use crate::eval::Evaluator;
use crate::score::{EVAL_LIMIT, MAX_PLY};
use std::io;
use std::path::Path;
use std::sync::Arc;

pub const INPUTS: usize = 128;
pub const MAX_WIDTH: usize = 1024;
pub const BUCKETS: usize = 6;

/// Accumulator value that stands for an activation of 1: the largest whose
/// square fits 16 bits.
pub const QA: i32 = 181;
/// Scale of the output weights.
pub const QB: i32 = 128;
/// Evaluation points per unit of network output.
pub const SCALE: i32 = 200;

/// More pieces than this never stand on a board.
const MAX_FEATURES: i32 = 24;
/// Bound on hidden weights: no accumulator can leave 16 bits (see `validate`).
pub const HIDDEN_WEIGHT_LIMIT: i32 = 1260;
/// Bound on output weights: `QA * weight` must fit 16 bits.
pub const OUTPUT_WEIGHT_LIMIT: i32 = 181;

/// Which output weights a position uses.
#[inline(always)]
pub const fn bucket(pieces: u32) -> usize {
    let b = pieces.saturating_sub(1) as usize / 4;
    if b < BUCKETS { b } else { BUCKETS - 1 }
}

/// Accumulators or weights are stored in blocks of this many values.
const BLOCK: usize = 64;

#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Block([i16; BLOCK]);

/// Quantised weights. A "column" is one value per accumulator, `blocks` long.
pub struct Network {
    blocks: usize,
    /// `INPUTS` columns, and one of zeros.
    columns: Box<[Block]>,
    /// One column.
    bias: Box<[Block]>,
    /// Two columns, own view first, for each of the `BUCKETS`.
    output: Box<[Block]>,
    output_bias: [i32; BUCKETS],
}

impl core::fmt::Debug for Network {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Network").field("width", &self.width()).finish_non_exhaustive()
    }
}

/// A network file is a 64-byte header and the weights, all little-endian: the
/// magic, then `INPUTS`, the width and `BUCKETS` as `u32`, zeros up to 64
/// bytes; `i16` weights of the 128 input columns (scale `QA`), `i16` hidden
/// biases (`QA`), `i16` output weights by bucket and view (`QB`), and 16 `i32`
/// output biases (`QA * QB`, the first `BUCKETS` are used). Input `32 * kind +
/// square` has the kinds own men, own kings, enemy men, enemy kings and the
/// square numbers of [`crate::bitboard`].
const MAGIC: [u8; 8] = *b"SHNN0001";
const HEADER: usize = 64;

const fn file_size(width: usize) -> usize {
    HEADER + (INPUTS + 1 + 2 * BUCKETS) * width * size_of::<i16>() + 16 * size_of::<i32>()
}

/// Why bytes are not a usable network.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NetworkError {
    /// The header or the size is wrong.
    Format,
    /// A weight is beyond `HIDDEN_WEIGHT_LIMIT` or `OUTPUT_WEIGHT_LIMIT`.
    Weights,
    /// The weights allow outputs that do not fit 32 bits.
    Overflow,
}

impl core::fmt::Display for NetworkError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            NetworkError::Format => "not a network file for this program",
            NetworkError::Weights => "network weights out of range",
            NetworkError::Overflow => "network output could overflow",
        })
    }
}

impl core::error::Error for NetworkError {}

impl Network {
    /// Reads a network file. One with bad contents is an error of the kind
    /// `InvalidData`.
    pub fn load(path: impl AsRef<Path>) -> io::Result<Network> {
        let path = path.as_ref();
        std::fs::read(path)
            .and_then(|bytes| Network::from_bytes(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)))
            .map_err(|e| crate::about(path, e))
    }

    /// Number of accumulators of one view.
    pub fn width(&self) -> usize {
        self.blocks * BLOCK
    }

    /// Reads the contents of a network file.
    pub fn from_bytes(bytes: &[u8]) -> Result<Network, NetworkError> {
        let word = |at: usize| bytes.get(at..at + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let width = word(12).unwrap_or(0) as usize;
        if !bytes.starts_with(&MAGIC)
            || word(8) != Some(INPUTS as i32)
            || word(16) != Some(BUCKETS as i32)
            || !(BLOCK..=MAX_WIDTH).contains(&width)
            || !width.is_multiple_of(BLOCK)
            || bytes.len() != file_size(width)
        {
            return Err(NetworkError::Format);
        }
        let mut shorts = bytes[HEADER..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]]));
        let blocks = width / BLOCK;
        let mut columns = |count: usize| -> Box<[Block]> {
            (0..count * blocks)
                .map(|_| Block(core::array::from_fn(|_| shorts.next().expect("the size was checked"))))
                .collect()
        };
        let mut inputs = columns(INPUTS).into_vec();
        inputs.extend(vec![Block([0; BLOCK]); blocks]);
        let network = Network {
            blocks,
            columns: inputs.into(),
            bias: columns(1),
            output: columns(2 * BUCKETS),
            output_bias: core::array::from_fn(|i| word(bytes.len() - 64 + 4 * i).expect("the size was checked")),
        };
        network.validate()?;
        Ok(network)
    }

    /// Rejects weights that could overflow.
    ///
    /// An accumulator is the bias and at most 24 columns, updated in wrapping
    /// 16-bit arithmetic, so only its final value has to fit: 25 * 1260 <
    /// 32768. Whether the output sum fits 32 bits is checked by adding up the
    /// largest value every product can have.
    fn validate(&self) -> Result<(), NetworkError> {
        const { assert!((MAX_FEATURES + 1) * HIDDEN_WEIGHT_LIMIT <= i16::MAX as i32) };
        let exceeds = |blocks: &[Block], limit: i32| blocks.iter().flat_map(|b| &b.0).any(|w| (*w as i32).abs() > limit);
        if exceeds(&self.columns, HIDDEN_WEIGHT_LIMIT)
            || exceeds(&self.bias, HIDDEN_WEIGHT_LIMIT)
            || exceeds(&self.output, OUTPUT_WEIGHT_LIMIT)
        {
            return Err(NetworkError::Weights);
        }
        for (pair, bias) in self.output.chunks_exact(2 * self.blocks).zip(self.output_bias) {
            let largest: i64 = pair.iter().flat_map(|b| &b.0).map(|w| (*w as i64).abs() * (QA * QA) as i64).sum();
            // The bias is added after a division by QA.
            if largest > i32::MAX as i64 || largest / QA as i64 + (bias as i64).abs() > i32::MAX as i64 {
                return Err(NetworkError::Overflow);
            }
        }
        Ok(())
    }
}

/// A set of inputs, numbered as in White's view: men and kings of White, then
/// of Black. Black's view has the same pieces at `input ^ TURN`.
type Inputs = u128;

#[inline(always)]
fn inputs(b: &Board) -> Inputs {
    let pair = |pieces: u32| (pieces & !b.kings) as u64 | ((pieces & b.kings) as u64) << 32;
    pair(b.white) as u128 | (pair(b.black) as u128) << 64
}

/// Swaps the colours (bit 6) and turns the square (bits 0 to 4).
const TURN: usize = 64 | 31;
/// Number of a column of zeros behind the real ones, and what
/// `trailing_zeros` says about an empty set of inputs.
const NOTHING: usize = INPUTS;

/// Slot of ply 0. The two before it stay empty: they stand for a start from
/// nothing, and spare the first plies a special case.
const FIRST: usize = 2;

/// Evaluator state of one search thread.
pub struct Nnue {
    network: Arc<Network>,
    /// For every slot the column of White's view, then that of Black's.
    sums: Box<[Block]>,
    /// What `sums` are the sums of.
    inputs: [Inputs; FIRST + MAX_PLY + 1],
}

impl core::fmt::Debug for Nnue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Nnue").field("network", &self.network).finish_non_exhaustive()
    }
}

impl Nnue {
    pub fn new(network: Arc<Network>) -> Nnue {
        let inputs = [0; FIRST + MAX_PLY + 1];
        // Without inputs the sums are the bias.
        let sums = network.bias.repeat(2 * inputs.len()).into_boxed_slice();
        Nnue { network, sums, inputs }
    }

    /// The slot whose sums are the cheapest to turn into those for `new`: the
    /// parent nearly always, else the sibling evaluated last, the grandparent
    /// or the empty board.
    #[inline(always)]
    fn nearest(&self, new: Inputs, slot: usize) -> usize {
        const { assert!(FIRST + MAX_PLY < 256) };
        let distance = |at: usize| (self.inputs[at] ^ new).count_ones() as usize * 256 + at;
        let mut best = distance(slot - 1);
        if best >= 4 * 256 {
            best = best.min(distance(slot)).min(distance(slot - 2)).min(distance(0));
        }
        best % 256
    }
}

impl Evaluator for Nnue {
    #[inline(always)]
    fn evaluate<S: Side>(&mut self, b: &Board, ply: usize) -> i32 {
        self.value(b, ply, !S::WHITE as usize)
    }
}

/// An input that is new and one that is gone. Either may be `NOTHING`.
type Change = (u8, u8);

impl Nnue {
    /// `first` is the view of the side to move: 0 for White, 1 for Black.
    #[inline(never)]
    fn value(&mut self, b: &Board, ply: usize, first: usize) -> i32 {
        let slot = FIRST + ply;
        let new = inputs(b);
        let from = self.nearest(new, slot);
        let old = self.inputs[from];
        self.inputs[slot] = new;
        let output = bucket(b.piece_count());

        let mut changes: [Change; 32] = [(0, 0); 32];
        let mut count = 0;
        let (mut added, mut removed) = (new & !old, old & !new);
        while added | removed != 0 {
            // A board has at most 24 pieces; the remainder spares a check.
            changes[count % 32] = (added.trailing_zeros() as u8, removed.trailing_zeros() as u8);
            added &= added.wrapping_sub(1);
            removed &= removed.wrapping_sub(1);
            count += 1;
        }
        let changes = &changes[..count % 32];
        // Most often there is one change, a quiet move, and the network has
        // one of two widths. For these the compiler writes straight code.
        // SAFETY: both were just used as indices of slots, `bucket` and the
        // caller, `evaluate`, vouch for the output, and the constants are the
        // number of blocks.
        let sum = unsafe {
            match (self.network.blocks, changes) {
                (2, &[one]) => self.change::<2>(from, slot, &[one], output, first),
                (2, _) => self.change::<2>(from, slot, changes, output, first),
                (4, &[one]) => self.change::<4>(from, slot, &[one], output, first),
                (4, _) => self.change::<4>(from, slot, changes, output, first),
                _ => self.change::<0>(from, slot, changes, output, first),
            }
        };
        // The activations carry QA^2, the weights QB.
        let value = (sum / QA + self.network.output_bias[output]) as i64 * SCALE as i64 / (QA * QB) as i64;
        (value as i32).clamp(-EVAL_LIMIT, EVAL_LIMIT)
    }

    /// Applies `changes` to the sums of slot `from`, stores them in slot `to`
    /// and returns the output for them, all in one pass: the new sums are
    /// still in registers when the output needs them.
    ///
    /// # Safety
    /// `from` and `to` must be slots; they may be equal. `output` must be below
    /// `BUCKETS` and `first` 0 or 1. `BLOCKS` is the number of blocks, or 0 if
    /// it is only known at run time.
    #[inline(always)]
    unsafe fn change<const BLOCKS: usize>(
        &mut self,
        from: usize,
        to: usize,
        changes: &[Change],
        output: usize,
        first: usize,
    ) -> i32 {
        let network = &*self.network;
        let blocks = if BLOCKS > 0 { BLOCKS } else { network.blocks };
        let sums = self.sums.as_mut_ptr();
        let mut total = Total::new();
        for (view, turn) in [(0, 0), (1, TURN)] {
            // SAFETY: there are two columns of sums for every slot and two of
            // weights for every output.
            let mut pass = unsafe {
                Pass {
                    source: sums.add((2 * from + view) * blocks),
                    target: sums.add((2 * to + view) * blocks),
                    columns: network.columns.as_ptr(),
                    weights: network.output.as_ptr().add((2 * output + (view ^ first)) * blocks),
                    blocks,
                    turn,
                    total: &mut total,
                }
            };
            // SAFETY: `at..at + N` stays below `blocks` in both calls.
            unsafe {
                let mut at = 0;
                // Two blocks fill eight AVX2 registers.
                while at + 2 <= blocks {
                    pass.run::<2>(at, changes);
                    at += 2;
                }
                if at < blocks {
                    pass.run::<1>(at, changes);
                }
            }
        }
        total.sum()
    }
}

/// The work on one view. The pointers are to the first blocks of columns.
struct Pass<'a> {
    source: *const Block,
    target: *mut Block,
    columns: *const Block,
    weights: *const Block,
    blocks: usize,
    /// The view numbers its inputs `input ^ turn`.
    turn: usize,
    total: &'a mut Total,
}

impl Pass<'_> {
    /// Handles the blocks `at..at + N`. They stay in registers until all
    /// changes are made.
    ///
    /// # Safety
    /// The pointers must be valid for `blocks` blocks and `at + N <= blocks`.
    #[inline(always)]
    unsafe fn run<const N: usize>(&mut self, at: usize, changes: &[Change]) {
        // SAFETY: `column` stays within `INPUTS + 1` columns; the caller
        // vouches for the rest. Blocks are read before written.
        unsafe {
            let column = |input: u8| {
                let input = (input as usize ^ self.turn).min(NOTHING);
                &*self.columns.add(input * self.blocks + at).cast::<[Block; N]>()
            };
            let mut values = *self.source.add(at).cast::<[Block; N]>();
            for &(added, removed) in changes {
                for ((v, a), r) in values.iter_mut().zip(column(added)).zip(column(removed)) {
                    for ((v, a), r) in v.0.iter_mut().zip(&a.0).zip(&r.0) {
                        *v = v.wrapping_add(*a).wrapping_sub(*r);
                    }
                }
            }
            *self.target.add(at).cast() = values;
            for (i, values) in values.iter().enumerate() {
                self.total.add(values, &*self.weights.add(at + i));
            }
        }
    }
}

cfg_select! {
    all(target_arch = "x86_64", target_feature = "avx2") => { use avx2::Total; }
    _ => { use portable::Total; }
}

/// Sum over accumulators of `clamp(a, 0, QA)^2 * weight`.
#[cfg_attr(all(target_arch = "x86_64", target_feature = "avx2"), allow(dead_code))]
mod portable {
    use super::{Block, QA};

    pub struct Total(i32);

    impl Total {
        #[inline(always)]
        pub fn new() -> Total {
            Total(0)
        }

        #[inline(always)]
        pub fn add(&mut self, sums: &Block, weights: &Block) {
            for (&a, &w) in sums.0.iter().zip(&weights.0) {
                let a = (a as i32).clamp(0, QA);
                self.0 += a * a * w as i32;
            }
        }

        #[inline(always)]
        pub fn sum(self) -> i32 {
            self.0
        }
    }
}

#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
mod avx2 {
    use super::{BLOCK, Block, QA};
    use core::arch::x86_64::*;

    pub struct Total(__m256i);

    impl Total {
        #[inline(always)]
        pub fn new() -> Total {
            // SAFETY: AVX2 is statically enabled.
            Total(unsafe { _mm256_setzero_si256() })
        }

        /// `a * w` fits 16 bits (181 * 181), so one `madd` with `a` finishes
        /// the product and widens it.
        #[inline(always)]
        pub fn add(&mut self, sums: &Block, weights: &Block) {
            // SAFETY: AVX2 is statically enabled, the loop stays inside a
            // block, and blocks are aligned to 64 bytes.
            unsafe {
                let (zero, one) = (_mm256_setzero_si256(), _mm256_set1_epi16(QA as i16));
                for i in (0..BLOCK).step_by(16) {
                    let a = _mm256_load_si256(sums.0.as_ptr().add(i).cast());
                    let w = _mm256_load_si256(weights.0.as_ptr().add(i).cast());
                    let a = _mm256_min_epi16(_mm256_max_epi16(a, zero), one);
                    self.0 = _mm256_add_epi32(self.0, _mm256_madd_epi16(_mm256_mullo_epi16(a, w), a));
                }
            }
        }

        #[inline(always)]
        pub fn sum(self) -> i32 {
            // SAFETY: as above.
            unsafe {
                let x = _mm_add_epi32(_mm256_castsi256_si128(self.0), _mm256_extracti128_si256::<1>(self.0));
                let x = _mm_add_epi32(x, _mm_shuffle_epi32::<0b01_00_11_10>(x));
                let x = _mm_add_epi32(x, _mm_shuffle_epi32::<0b10_11_00_01>(x));
                _mm_cvtsi128_si32(x)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Color, Position, White};

    fn random(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        *state >> 33
    }

    /// A network file with random weights.
    fn random_file(state: &mut u64, width: usize) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend([INPUTS, width, BUCKETS].iter().flat_map(|&n| (n as u32).to_le_bytes()));
        bytes.resize(HEADER, 0);
        // Output weights shrink with the width so that the sum cannot overflow.
        let output = (OUTPUT_WEIGHT_LIMIT * 128 / width as i32).min(OUTPUT_WEIGHT_LIMIT);
        for (count, limit) in [(INPUTS * width, 150), (width, 300), (2 * BUCKETS * width, output)] {
            for _ in 0..count {
                let w = random(state) as i32 % (2 * limit + 1) - limit;
                bytes.extend((w as i16).to_le_bytes());
            }
        }
        bytes.extend((0..16).flat_map(|i| (if i < BUCKETS { 100 * i as i32 - 200 } else { 0 }).to_le_bytes()));
        bytes
    }

    /// Cached accumulators equal fresh ones, whatever the order of plies, and
    /// the vector code equals the portable one.
    #[test]
    fn incremental_equals_fresh() {
        for width in [64, 128, 192, 256] {
            check_width(width);
        }
    }

    fn check_width(width: usize) {
        let mut state = 8;
        let network = Arc::new(Network::from_bytes(&random_file(&mut state, width)).unwrap());
        assert_eq!(network.width(), width);
        let mut nnue = Nnue::new(network.clone());
        let mut different = std::collections::HashSet::new();
        for _ in 0..100 {
            let mut p = Position::START;
            let mut ply = 0;
            loop {
                let moves = p.legal_moves();
                if moves.is_empty() || ply > 100 {
                    break;
                }
                p = p.make(moves[random(&mut state) as usize % moves.len()]);
                ply += 1 + random(&mut state) as usize % 3 / 2;
                if random(&mut state).is_multiple_of(3) {
                    continue;
                }
                let b = if p.side == Color::White { p.board } else { p.board.flipped() };
                let cached = match p.side {
                    Color::White => nnue.evaluate::<White>(&p.board, ply),
                    Color::Black => nnue.evaluate::<crate::board::Black>(&p.board, ply),
                };
                assert_eq!(cached, Nnue::new(network.clone()).evaluate::<White>(&b, 0), "{p}");
                let pair = 2 * network.blocks;
                let sums = &nnue.sums[(FIRST + ply) * pair..][..pair];
                let weights = &network.output[bucket(b.piece_count()) * pair..][..pair];
                let (mut total, mut portable) = (Total::new(), portable::Total::new());
                for (sums, weights) in sums.iter().zip(weights) {
                    total.add(sums, weights);
                    portable.add(sums, weights);
                }
                assert_eq!(total.sum(), portable.sum());
                different.insert(cached);
            }
        }
        assert!(different.len() > 100);
    }

    #[test]
    fn damaged_files_are_rejected() {
        let good = random_file(&mut 5, 128);
        assert!(Network::from_bytes(&good).is_ok());
        assert!(Network::from_bytes(&good[..good.len() - 1]).is_err());
        let mut bad = good.clone();
        bad[0] ^= 1;
        assert!(Network::from_bytes(&bad).is_err());
        let mut large = good;
        large[HEADER..HEADER + 2].copy_from_slice(&i16::MAX.to_le_bytes());
        assert!(Network::from_bytes(&large).is_err());
    }
}
