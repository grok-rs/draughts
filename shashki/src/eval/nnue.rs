//! Neural network evaluation, for a network trained elsewhere and loaded from
//! a file (`EvalFile`). Without one the engine uses [`super::hce`].
//!
//! ```text
//! 128 inputs x 2 views -> width accumulators x 2 -> clipped square -> 1 of BUCKETS outputs
//! ```
//!
//! The width is a property of the file: any multiple of 64 up to `MAX_WIDTH`.
//! So is whether there are more layers, see [`super::deep`], that add to the
//! output.
//!
//! An input is a (piece kind, square) pair seen by one player: own men, own
//! kings, enemy men, enemy kings. The other player's view is the same network
//! on the board turned by 180 degrees, so one weight matrix serves both. The
//! view of the side to move always comes first in the output layer. The output
//! weights are chosen by the number of pieces, and in some networks also by
//! which central squares the opponent holds.
//!
//! The accumulators are sums of weight columns, so they can be updated by
//! adding and subtracting the few columns that differ between two boards. The
//! cache keeps every accumulator *together with the board it belongs to* and
//! computes the difference from the boards. Nothing has to be undone and
//! nothing can become stale.

use crate::bitboard::square;
use crate::board::{Board, Side};
use crate::eval::Evaluator;
use crate::eval::deep::{self, Deep, Q_OUT};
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
/// Bound on output weights: `QA * weight` fits 16 bits.
pub const OUTPUT_WEIGHT_LIMIT: i32 = 181;

/// Which output weights a position uses.
#[inline(always)]
pub const fn bucket(pieces: u32) -> usize {
    let b = pieces.saturating_sub(1) as usize / 4;
    if b < BUCKETS { b } else { BUCKETS - 1 }
}

/// Number of sets of central squares the opponent may hold.
const CASES: usize = 128;

/// Which of d4, f4, c5, e5, d6, f6 and e7, as the side to move sees the board,
/// are in `enemy`, its opponent's pieces in its own view. The bits go by the
/// number of the square.
#[inline(always)]
const fn case(enemy: u32) -> usize {
    const { assert!(CENTRE == 1 | 1 << 1 | 1 << 6 | 1 << 7 | 1 << 8 | 1 << 25 | 1 << 31) };
    (enemy & 3 | (enemy >> 6 & 7) << 2 | (enemy >> 25 & 1) << 5 | (enemy >> 31) << 6) as usize
}

const CENTRE: u32 = {
    let names = [(3, 3), (5, 3), (2, 4), (4, 4), (3, 5), (5, 5), (4, 6)];
    let (mut set, mut i) = (0, 0);
    while i < names.len() {
        let (file, rank) = names[i];
        set |= 1 << square(file, rank);
        i += 1;
    }
    set
};

/// Accumulators or weights are stored in blocks of this many values.
pub(super) const BLOCK: usize = 64;

#[repr(C, align(64))]
#[derive(Clone, Copy)]
pub(super) struct Block(pub(super) [i16; BLOCK]);

/// Quantised weights. A "column" is one value per accumulator, `blocks` long.
pub struct Network {
    blocks: usize,
    /// `INPUTS` columns, and one of zeros.
    columns: Box<[Block]>,
    /// One column.
    bias: Box<[Block]>,
    /// 1, or `CASES` if the weights depend on the central squares.
    cases: usize,
    /// Two columns, own view first, for each of the `BUCKETS` in each case.
    output: Box<[Block]>,
    output_bias: Box<[i32]>,
    deep: Option<Deep>,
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
/// A file with more layers also has the number of cases, 1 or `CASES`, in the
/// header. Where the other has its output biases, it has, if there are `CASES`,
/// `i16` weights to add to the output weights, by case and view; then `i32`
/// output biases, one for each bucket and, again, each case; then what
/// [`Deep::read`] reads.
const MAGIC_DEEP: [u8; 8] = *b"SHNN0002";
const HEADER: usize = 64;

const fn file_size(width: usize) -> usize {
    HEADER + (INPUTS + 1 + 2 * BUCKETS) * width * size_of::<i16>() + 16 * size_of::<i32>()
}

const fn deep_file_size(width: usize, cases: usize) -> usize {
    let more = if cases > 1 { cases } else { 0 };
    file_size(width) - 64 + more * 2 * width * size_of::<i16>() + (BUCKETS + more) * 4 + Deep::size(width, cases)
}

/// Why bytes are not a usable network.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NetworkError {
    /// The header or the size is wrong.
    Format,
    /// A weight is beyond `HIDDEN_WEIGHT_LIMIT` or `OUTPUT_WEIGHT_LIMIT`, or a
    /// bias of the layers behind is too large: one of the first layer beyond
    /// ±2^29, one of a later layer, as the file has it, beyond ±32640
    /// (`i16::MAX - 127`).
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

    /// Whether there are the layers of [`super::deep`]. They take most of the
    /// time of an evaluation.
    pub(crate) fn is_deep(&self) -> bool {
        self.deep.is_some()
    }

    /// Reads the contents of a network file.
    pub fn from_bytes(bytes: &[u8]) -> Result<Network, NetworkError> {
        let word = |at: usize| bytes.get(at..at + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let width = word(12).unwrap_or(0) as usize;
        let deep = bytes.starts_with(&MAGIC_DEEP);
        let cases = if deep { word(20).unwrap_or(0) as usize } else { 1 };
        if !(deep || bytes.starts_with(&MAGIC))
            || !(cases == 1 || cases == CASES)
            || word(8) != Some(INPUTS as i32)
            || word(16) != Some(BUCKETS as i32)
            || !(BLOCK..=MAX_WIDTH).contains(&width)
            || !width.is_multiple_of(BLOCK)
            || bytes.len() != if deep { deep_file_size(width, cases) } else { file_size(width) }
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
        let bias = columns(1);
        let by_bucket = columns(2 * BUCKETS);
        let by_case = columns(if cases > 1 { 2 * cases } else { 0 });
        let mut at = HEADER + (INPUTS + 1 + 2 * BUCKETS) * width * 2 + by_case.len() * size_of::<Block>();
        let mut biases = |count: usize| -> Vec<i32> {
            at += 4 * count;
            (0..count).map(|i| word(at - 4 * (count - i)).expect("the size was checked")).collect()
        };
        let (bias_by_bucket, bias_by_case) = (biases(BUCKETS), biases(if cases > 1 { cases } else { 0 }));
        let (mut output, mut output_bias) = (by_bucket.to_vec(), bias_by_bucket.clone());
        if cases > 1 {
            output.clear();
            output_bias.clear();
            for (more, more_bias) in by_case.chunks_exact(2 * blocks).zip(bias_by_case) {
                for (one, one_bias) in by_bucket.chunks_exact(2 * blocks).zip(&bias_by_bucket) {
                    let sum = |(a, b): (&Block, &Block)| Block(core::array::from_fn(|i| a.0[i].saturating_add(b.0[i])));
                    output.extend(one.iter().zip(more).map(sum));
                    output_bias.push(one_bias.saturating_add(more_bias));
                }
            }
        }
        let deep = if deep { Some(Deep::read(&bytes[at..], width, cases).ok_or(NetworkError::Weights)?) } else { None };
        let network = Network {
            blocks,
            columns: inputs.into(),
            bias,
            cases,
            output: output.into(),
            output_bias: output_bias.into(),
            deep,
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
        for (pair, bias) in self.output.chunks_exact(2 * self.blocks).zip(&self.output_bias) {
            let largest: i64 = pair.iter().flat_map(|b| &b.0).map(|w| (*w as i64).abs() * (QA * QA) as i64).sum();
            // The bias is added after a division by QA.
            if largest > i32::MAX as i64 || largest / QA as i64 + (*bias as i64).abs() > i32::MAX as i64 {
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
    /// What `Deep::value` gets.
    active: Box<deep::Inputs>,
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
        Nnue { network, sums, inputs, active: deep::Inputs::new() }
    }

    /// The slot whose sums are the cheapest to turn into those for `new`, and
    /// how many inputs differ: that of the parent, the sibling evaluated last, the
    /// grandparent or the empty board. The best of all slots would spare 6 to 10%
    /// of the columns. With two slots more it was half of that, and no less time.
    #[inline(always)]
    fn nearest(&self, new: Inputs, slot: usize) -> (usize, usize) {
        const { assert!(FIRST + MAX_PLY < 256) };
        let key = |at: usize| (self.inputs[at] ^ new).count_ones() as usize * 256 + at;
        let best = key(slot - 1).min(key(slot)).min(key(slot - 2)).min(key(0));
        (best % 256, best / 256)
    }
}

impl Evaluator for Nnue {
    #[inline(always)]
    fn evaluate<S: Side>(&mut self, b: &Board, ply: usize) -> i32 {
        let first = !S::WHITE as usize;
        if self.network.is_deep() { self.value::<true>(b, ply, first) } else { self.value::<false>(b, ply, first) }
    }
}

/// An input that is new and one that is gone. Either may be `NOTHING`.
type Change = (u8, u8);

/// Takes the first input out of a set; `NOTHING` if it is empty.
#[inline(always)]
fn next(set: &mut Inputs) -> usize {
    let input = set.trailing_zeros() as usize;
    *set &= set.wrapping_sub(1);
    input
}

impl Nnue {
    /// `first` is the view of the side to move: 0 for White, 1 for Black.
    /// `DEEP` is whether the network has more layers.
    #[inline(never)]
    fn value<const DEEP: bool>(&mut self, b: &Board, ply: usize, first: usize) -> i32 {
        let slot = FIRST + ply;
        let new = inputs(b);
        let (from, different) = self.nearest(new, slot);
        let old = self.inputs[from];
        self.inputs[slot] = new;
        let bucket = bucket(b.piece_count());
        let case = if self.network.cases > 1 {
            case(if first == 0 { b.black } else { b.white.reverse_bits() })
        } else {
            0
        };
        let output = case * BUCKETS + bucket;

        let (added, removed) = (new & !old, old & !new);
        // SAFETY: both were just used as indices of slots, and `bucket`, `case`
        // and the caller, `evaluate`, vouch for the output. `nearest` counted
        // `different` as the inputs in which `old` and `new` differ, which are
        // those of `added` and `removed`, and no input is in both. The
        // constants are the number of blocks, for straight code with the two
        // usual widths, and what `evaluate` saw.
        let sum = unsafe {
            match self.network.blocks {
                2 => self.change::<2, DEEP>(from, slot, different, added, removed, output, first),
                4 => self.change::<4, DEEP>(from, slot, different, added, removed, output, first),
                _ => self.change::<0, DEEP>(from, slot, different, added, removed, output, first),
            }
        };
        // The activations carry QA^2, the weights QB.
        let sum = sum / QA + self.network.output_bias[output];
        let value = match &self.network.deep {
            None => sum as i64 * SCALE as i64 / (QA * QB) as i64,
            Some(deep) => {
                let more = deep.value(output, bucket, &self.active);
                // Both over the scale QA * QB * Q_OUT.
                const { assert!(Q_OUT % QB == 0) };
                let both = sum as i64 * (Q_OUT / QB) as i64 + more as i64 * QA as i64;
                both * SCALE as i64 / (QA * Q_OUT) as i64
            }
        };
        (value as i32).clamp(-EVAL_LIMIT, EVAL_LIMIT)
    }

    /// Adds the columns of the inputs `added` to the sums of slot `from`, takes
    /// off those of `removed`, `different` in all, stores the new sums in slot
    /// `to` and returns the output for them, all in one pass: the sums are still
    /// in registers when the output needs them. If there are more layers, so are
    /// they when `active` is filled.
    ///
    /// # Safety
    /// `from` and `to` must be slots; they may be equal. `output` must be below
    /// the number of cases times `BUCKETS` and `first` 0 or 1. `BLOCKS` is the
    /// number of blocks, or 0 if it is only known at run time, and `DEEP` is
    /// whether there are more layers. `added` and `removed` must not share an
    /// input, and `different` must be the number of inputs in both together:
    /// it chooses the code for the usual changes, which reads only as many.
    #[inline(always)]
    #[allow(clippy::too_many_arguments, reason = "inlined, and all of them are numbers")]
    unsafe fn change<const BLOCKS: usize, const DEEP: bool>(
        &mut self,
        from: usize,
        to: usize,
        different: usize,
        mut added: Inputs,
        mut removed: Inputs,
        output: usize,
        first: usize,
    ) -> i32 {
        let network = &*self.network;
        let blocks = if BLOCKS > 0 { BLOCKS } else { network.blocks };
        let sums = self.sums.as_mut_ptr();
        // SAFETY: there are two columns of sums for every slot, two of weights
        // for every output, and room for the bytes of two. What is taken out of
        // a set that is not empty is below `INPUTS`.
        unsafe {
            let pass = Pass::<DEEP> {
                active: self.active.0.as_mut_ptr().cast(),
                source: sums.add(2 * from * blocks),
                target: sums.add(2 * to * blocks),
                columns: network.columns.as_ptr(),
                weights: network.output.as_ptr().add(2 * output * blocks),
                blocks,
                first,
            };
            match (different, added.count_ones()) {
                // About half of all are one quiet move with a plain network,
                // fewer with a deep one, whose cache answers many of those;
                // next come captures of one piece.
                (2, 1) if STRAIGHT => pass.few(next(&mut added), next(&mut removed), []),
                (3, 1) if STRAIGHT => pass.few(next(&mut added), next(&mut removed), [next(&mut removed)]),
                _ => {
                    let mut changes: [Change; 32] = [(0, 0); 32];
                    let mut count = 0;
                    while added | removed != 0 {
                        // A board has at most 24 pieces; the remainder spares a check.
                        changes[count % 32] = (next(&mut added) as u8, next(&mut removed) as u8);
                        count += 1;
                    }
                    pass.many(&changes[..count % 32])
                }
            }
        }
    }
}

/// Whether the usual changes have their own code, `Pass::few`. A search in
/// WebAssembly with vector instructions takes 10% longer with it.
const STRAIGHT: bool = !cfg!(target_family = "wasm");

/// Where the columns for a change are. Those of `source`, `target`, `weights`
/// and `active` are pairs: of the sums the one of White's view comes first, of
/// the others the one for the side to move, which has the view `first`. Black's
/// view numbers its inputs `input ^ TURN`.
struct Pass<const DEEP: bool> {
    source: *const Block,
    target: *mut Block,
    columns: *const Block,
    weights: *const Block,
    active: *mut [u8; BLOCK],
    blocks: usize,
    first: usize,
}

impl<const DEEP: bool> Pass<DEEP> {
    /// Makes one change and takes off `more` columns. It goes block by block:
    /// with two at a time there are too few registers, and a search takes 10%
    /// longer.
    ///
    /// # Safety
    /// The pointers must be valid for `blocks` blocks, or twice as many for a
    /// pair, or all columns. The inputs must be below `INPUTS`.
    #[inline(always)]
    unsafe fn few<const MORE: usize>(&self, added: usize, removed: usize, more: [usize; MORE]) -> i32 {
        let mut total = Total::new();
        // Not a loop, for the compiler to write straight code.
        // SAFETY: the caller vouches for it.
        unsafe {
            self.few_of::<MORE>(0, added, removed, more, &mut total);
            self.few_of::<MORE>(1, added ^ TURN, removed ^ TURN, more.map(|input| input ^ TURN), &mut total);
        }
        total.sum()
    }

    /// The part of `few` for one view, with the inputs as that numbers them.
    ///
    /// # Safety
    /// As for `few`.
    #[inline(always)]
    unsafe fn few_of<const MORE: usize>(
        &self,
        view: usize,
        added: usize,
        removed: usize,
        more: [usize; MORE],
        total: &mut Total,
    ) {
        // SAFETY: the caller vouches for the pointers, and `at` is below
        // `blocks`.
        unsafe {
            let (added, removed) = (self.columns.add(added * self.blocks), self.columns.add(removed * self.blocks));
            for at in 0..self.blocks {
                let mut sums = Sums::load(&*self.source.add(view * self.blocks + at));
                sums.change(&*added.add(at), &*removed.add(at));
                for removed in more {
                    sums.subtract(&*self.columns.add(removed * self.blocks + at));
                }
                self.finish(view, at, &sums, total);
            }
        }
    }

    /// Makes any number of changes.
    ///
    /// # Safety
    /// As for `few`, but an input may be `NOTHING` or more.
    #[inline(always)]
    unsafe fn many(&self, changes: &[Change]) -> i32 {
        let mut total = Total::new();
        for (view, turn) in [(0, 0), (1, TURN)] {
            // SAFETY: `at..at + N` stays below `blocks` in both calls.
            unsafe {
                let mut at = 0;
                // Two blocks fill eight AVX2 registers.
                while at + 2 <= self.blocks {
                    self.part::<2>(view, turn, at, changes, &mut total);
                    at += 2;
                }
                if at < self.blocks {
                    self.part::<1>(view, turn, at, changes, &mut total);
                }
            }
        }
        total.sum()
    }

    /// Handles the blocks `at..at + N` of a view. They stay in registers until
    /// all changes are made.
    ///
    /// # Safety
    /// As for `many`, and `at + N <= blocks`.
    #[inline(always)]
    unsafe fn part<const N: usize>(&self, view: usize, turn: usize, at: usize, changes: &[Change], total: &mut Total) {
        // SAFETY: `column` stays within `INPUTS + 1` columns; the caller
        // vouches for the rest.
        unsafe {
            let column = |input: u8| {
                let input = (input as usize ^ turn).min(NOTHING);
                &*self.columns.add(input * self.blocks + at).cast::<[Block; N]>()
            };
            let source = &*self.source.add(view * self.blocks + at).cast::<[Block; N]>();
            let mut sums: [Sums; N] = core::array::from_fn(|i| Sums::load(&source[i]));
            for &(added, removed) in changes {
                for ((s, a), r) in sums.iter_mut().zip(column(added)).zip(column(removed)) {
                    s.change(a, r);
                }
            }
            for (i, sums) in sums.iter().enumerate() {
                self.finish(view, at + i, sums, total);
            }
        }
    }

    /// Stores block `at` of a view, adds its share of the output to `total` and
    /// makes the bytes for the layers behind.
    ///
    /// # Safety
    /// As for `few`, and `at < blocks`.
    #[inline(always)]
    unsafe fn finish(&self, view: usize, at: usize, sums: &Sums, total: &mut Total) {
        // SAFETY: the caller vouches for it.
        unsafe {
            sums.store(&mut *self.target.add(view * self.blocks + at));
            let at = (view ^ self.first) * self.blocks + at;
            let squares = sums.squares();
            total.add(&squares, &*self.weights.add(at));
            if DEEP {
                squares.store_bytes(&mut *self.active.add(at));
            }
        }
    }
}

cfg_select! {
    all(target_arch = "x86_64", target_feature = "avx2") => { use avx2::{Sums, Total}; }
    _ => { use portable::{Sums, Total}; }
}

/// `Sums` are a block of accumulators that is being worked on, `Squares` are
/// `clamp(a, 0, QA)^2` for each of them, which fits 16 bits, and `Total` is the
/// sum of these times their weights.
#[cfg_attr(all(target_arch = "x86_64", target_feature = "avx2"), allow(dead_code))]
mod portable {
    use super::{BLOCK, Block, QA, deep};

    pub struct Sums(Block);

    impl Sums {
        #[inline(always)]
        pub fn load(from: &Block) -> Sums {
            Sums(*from)
        }

        #[inline(always)]
        pub fn change(&mut self, added: &Block, removed: &Block) {
            for ((s, a), r) in self.0.0.iter_mut().zip(&added.0).zip(&removed.0) {
                *s = s.wrapping_add(*a).wrapping_sub(*r);
            }
        }

        #[inline(always)]
        pub fn subtract(&mut self, removed: &Block) {
            for (s, r) in self.0.0.iter_mut().zip(&removed.0) {
                *s = s.wrapping_sub(*r);
            }
        }

        #[inline(always)]
        pub fn store(&self, to: &mut Block) {
            *to = self.0;
        }

        #[inline(always)]
        pub fn squares(&self) -> Squares {
            Squares(self.0.0.map(|a| {
                let a = a.clamp(0, QA as i16);
                a * a
            }))
        }
    }

    pub struct Squares([i16; BLOCK]);

    impl Squares {
        #[inline(always)]
        pub fn store_bytes(&self, to: &mut [u8; BLOCK]) {
            for (x, byte) in self.0.iter().zip(to) {
                *byte = deep::byte(*x);
            }
        }
    }

    pub struct Total(i32);

    impl Total {
        #[inline(always)]
        pub fn new() -> Total {
            Total(0)
        }

        #[inline(always)]
        pub fn add(&mut self, squares: &Squares, weights: &Block) {
            for (&x, &w) in squares.0.iter().zip(&weights.0) {
                self.0 += x as i32 * w as i32;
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

    /// Number of vectors in a block.
    const VECTORS: usize = BLOCK / 16;

    #[inline(always)]
    fn vectors(block: &Block) -> [__m256i; VECTORS] {
        // SAFETY: AVX2 is statically enabled, the vectors are all inside the
        // block, and blocks are aligned to 64 bytes.
        core::array::from_fn(|i| unsafe { _mm256_load_si256(block.0.as_ptr().cast::<__m256i>().add(i)) })
    }

    pub struct Sums([__m256i; VECTORS]);

    impl Sums {
        #[inline(always)]
        pub fn load(from: &Block) -> Sums {
            Sums(vectors(from))
        }

        #[inline(always)]
        pub fn change(&mut self, added: &Block, removed: &Block) {
            for (s, a) in self.0.iter_mut().zip(vectors(added)) {
                // SAFETY: AVX2 is statically enabled.
                *s = unsafe { _mm256_add_epi16(*s, a) };
            }
            self.subtract(removed);
        }

        #[inline(always)]
        pub fn subtract(&mut self, removed: &Block) {
            for (s, r) in self.0.iter_mut().zip(vectors(removed)) {
                // SAFETY: AVX2 is statically enabled.
                *s = unsafe { _mm256_sub_epi16(*s, r) };
            }
        }

        #[inline(always)]
        pub fn store(&self, to: &mut Block) {
            for (i, s) in self.0.iter().enumerate() {
                // SAFETY: as for `vectors`.
                unsafe { _mm256_store_si256(to.0.as_mut_ptr().cast::<__m256i>().add(i), *s) };
            }
        }

        #[inline(always)]
        pub fn squares(&self) -> Squares {
            // SAFETY: AVX2 is statically enabled.
            Squares(self.0.map(|a| unsafe {
                let a = _mm256_min_epi16(_mm256_max_epi16(a, _mm256_setzero_si256()), _mm256_set1_epi16(QA as i16));
                _mm256_mullo_epi16(a, a)
            }))
        }
    }

    pub struct Squares([__m256i; VECTORS]);

    impl Squares {
        /// As the portable one, with `deep::byte` written out.
        #[inline(always)]
        pub fn store_bytes(&self, to: &mut [u8; BLOCK]) {
            const { assert!(VECTORS == 4) };
            // SAFETY: AVX2 is statically enabled, and two vectors are as long as
            // `to`.
            unsafe {
                let x = self.0.map(|x| _mm256_mulhi_epu16(_mm256_add_epi16(x, _mm256_set1_epi16(7)), _mm256_set1_epi16(254)));
                for (i, pair) in x.as_chunks::<2>().0.iter().enumerate() {
                    // Packing goes by halves of vectors.
                    let bytes = _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_packus_epi16(pair[0], pair[1]));
                    _mm256_storeu_si256(to.as_mut_ptr().cast::<__m256i>().add(i), bytes);
                }
            }
        }
    }

    /// One sum for each vector of a block. The compiler makes `vpdpwssd` of the
    /// product and the addition, which takes five cycles: all additions to a
    /// single sum, one after the other, would take longer than everything else.
    pub struct Total([__m256i; VECTORS]);

    impl Total {
        #[inline(always)]
        pub fn new() -> Total {
            // SAFETY: AVX2 is statically enabled.
            Total([unsafe { _mm256_setzero_si256() }; VECTORS])
        }

        #[inline(always)]
        pub fn add(&mut self, squares: &Squares, weights: &Block) {
            for ((total, x), w) in self.0.iter_mut().zip(squares.0).zip(vectors(weights)) {
                // SAFETY: AVX2 is statically enabled.
                *total = unsafe { _mm256_add_epi32(*total, _mm256_madd_epi16(x, w)) };
            }
        }

        #[inline(always)]
        pub fn sum(self) -> i32 {
            let [a, b, c, d] = self.0;
            // SAFETY: AVX2 is statically enabled.
            unsafe {
                let x = _mm256_add_epi32(_mm256_add_epi32(a, b), _mm256_add_epi32(c, d));
                let x = _mm_add_epi32(_mm256_castsi256_si128(x), _mm256_extracti128_si256::<1>(x));
                let x = _mm_add_epi32(x, _mm_shuffle_epi32::<0b01_00_11_10>(x));
                let x = _mm_add_epi32(x, _mm_shuffle_epi32::<0b10_11_00_01>(x));
                _mm_cvtsi128_si32(x)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::board::{Color, Position, White};

    fn random(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        *state >> 33
    }

    /// A network file with random weights.
    pub(crate) fn random_file(state: &mut u64, width: usize) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend([INPUTS, width, BUCKETS].iter().flat_map(|&n| (n as u32).to_le_bytes()));
        bytes.resize(HEADER, 0);
        // Output weights shrink with the width so that the sum cannot overflow.
        let output = (170 * 128 / width as i32).min(170);
        for (count, limit) in [(INPUTS * width, 150), (width, 300), (2 * BUCKETS * width, output)] {
            for _ in 0..count {
                let w = random(state) as i32 % (2 * limit + 1) - limit;
                bytes.extend((w as i16).to_le_bytes());
            }
        }
        bytes.extend((0..16).flat_map(|i| (if i < BUCKETS { 100 * i as i32 - 200 } else { 0 }).to_le_bytes()));
        bytes
    }

    /// The same with more layers.
    pub(crate) fn random_deep_file(state: &mut u64, width: usize, cases: usize) -> Vec<u8> {
        let mut bytes = random_file(state, width);
        bytes[..8].copy_from_slice(&MAGIC_DEEP);
        bytes[20..24].copy_from_slice(&(cases as u32).to_le_bytes());
        bytes.truncate(bytes.len() - 64);
        let more = if cases > 1 { cases } else { 0 };
        for _ in 0..more * 2 * width {
            bytes.extend((random(state) as i16 % 10).to_le_bytes());
        }
        for _ in 0..BUCKETS + more {
            bytes.extend((random(state) as i32 % 3000).to_le_bytes());
        }
        // Small enough for sums of two, and for biases of any size.
        bytes.resize_with(deep_file_size(width, cases), || (random(state) % 25) as u8);
        bytes
    }

    #[test]
    fn central_squares() {
        use crate::bitboard::parse_square;
        let names = ["d4", "f4", "c5", "e5", "d6", "f6", "e7"].map(|n| parse_square(n).unwrap());
        assert_eq!(names.iter().fold(0, |set, s| set | 1u32 << s), CENTRE);
        for set in 0..CASES {
            let mut pieces = !CENTRE;
            let squares = (0..32).filter(|s| CENTRE >> s & 1 == 1);
            for (i, s) in squares.enumerate() {
                pieces |= ((set >> i & 1) as u32) << s;
            }
            assert_eq!(case(pieces), set);
        }
    }

    /// Cached accumulators equal fresh ones, whatever the order of plies, and
    /// the vector code equals the portable one.
    #[test]
    fn incremental_equals_fresh() {
        for width in [64, 128, 192, 256] {
            let mut state = 8;
            check(width, &random_file(&mut state, width));
            for cases in [1, CASES] {
                check(width, &random_deep_file(&mut state, width, cases));
            }
        }
    }

    fn check(width: usize, file: &[u8]) {
        let mut state = 8;
        let network = Arc::new(Network::from_bytes(file).unwrap());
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
                    let (squares, plain) = (Sums::load(sums).squares(), portable::Sums::load(sums).squares());
                    total.add(&squares, weights);
                    portable.add(&plain, weights);
                    let mut bytes = [[0; BLOCK]; 2];
                    squares.store_bytes(&mut bytes[0]);
                    plain.store_bytes(&mut bytes[1]);
                    assert_eq!(bytes[0], bytes[1]);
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
        let deep = random_deep_file(&mut 5, 128, CASES);
        assert!(Network::from_bytes(&deep).is_ok());
        assert!(Network::from_bytes(&deep[..deep.len() - 1]).is_err());
        let mut bad = deep;
        bad[20] = 2;
        assert!(Network::from_bytes(&bad).is_err());
        let mut large = good;
        large[HEADER..HEADER + 2].copy_from_slice(&i16::MAX.to_le_bytes());
        assert!(Network::from_bytes(&large).is_err());
    }
}
