//! The small layers some networks have behind the accumulators.
//!
//! ```text
//! accumulators x 2 -> clipped square -> UNITS sums
//! LAYERS times: sums -> square and line of each -> output, and into the next sums
//! ```
//!
//! What enters a layer are numbers from 0 to 127 that stand for 0 to 1, and
//! weights have 8 bits. The sums of a layer are the mean of the sums before it
//! and of what its weights make of them. The first weights are chosen by the
//! number of pieces and, where the file says so, by which central squares the
//! opponent holds; all others by the number of pieces only.
//!
//! `lab/designs.py` trains these networks, and its `forward` with `rounded` is
//! the same arithmetic.

use super::nnue::{BUCKETS, MAX_WIDTH};

pub const UNITS: usize = 32;
pub const LAYERS: usize = 4;

/// Scale of what enters a layer.
const Q_IN: i32 = 127;
/// Scale of the weights of a layer.
const Q_WEIGHT: i32 = 64;
/// Scale of the output weights.
const Q_LAST: i32 = 128;
/// Scale of the sums.
const ONE: i32 = Q_IN * Q_WEIGHT;
/// Scale of `Deep::value`.
pub const Q_OUT: i32 = Q_IN * Q_LAST;

/// Weights of four neighbouring inputs for all units: those for a unit stand
/// together, as `vpdpbusd` wants them.
#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Group([[i8; 4]; UNITS]);

#[repr(C, align(64))]
pub(super) struct Aligned<T>(pub(super) T);

/// Room for what enters the first layer.
pub(super) type Inputs = Aligned<[u8; 2 * MAX_WIDTH]>;

impl Inputs {
    pub fn new() -> Box<Inputs> {
        Box::new(Aligned([0; 2 * MAX_WIDTH]))
    }
}

type Sums = Aligned<[i32; UNITS]>;

/// The layers of one bucket but the first, as the file has them.
struct Small {
    after: [i16; UNITS],
    /// Of the layers but the first.
    weights: [[Group; UNITS / 2]; LAYERS - 1],
    /// Times `Q_WEIGHT`.
    biases: [[i32; 2 * UNITS]; LAYERS],
    ends: [[i16; 2 * UNITS]; LAYERS],
}

pub struct Deep {
    /// Groups of one set of weights.
    groups: usize,
    /// For each of the `BUCKETS`, and in each case of the central squares, the
    /// sum of the weights for both.
    first: Box<[Group]>,
    /// For each of the `BUCKETS`, as the next.
    bias: Box<[Sums]>,
    tails: Box<[Tail]>,
}

/// Sums beyond this would not be safe from overflow.
const BIAS_LIMIT: i32 = 1 << 29;
/// The same for the other biases. The vector code clips a sum to 16 bits and
/// then adds the bias, and what was clipped has to stay beyond an activation
/// of 1.
const SMALL_BIAS_LIMIT: i32 = i16::MAX as i32 - Q_IN;

impl Deep {
    /// Bytes in a file, see `read`.
    pub const fn size(width: usize, cases: usize) -> usize {
        let more = if cases > 1 { cases } else { 0 };
        (BUCKETS + more) * 2 * width * UNITS
            + BUCKETS * UNITS * (4 + 1)
            + BUCKETS * 2 * UNITS * ((LAYERS - 1) * UNITS + LAYERS * (2 + 1))
    }

    /// Reads `size` bytes. All parts go by bucket first: the first weights
    /// (`i8`, by accumulator and unit), then those by case, if there are more
    /// than one; the first biases (`i32`) and the output weights of the first
    /// units (`i8`); by layer the weights (`i8`, by input and unit), the
    /// biases (`i16`) and the output weights (`i8`). The few sums of two
    /// weights that leave 8 bits are clipped. `None` if a bias is too large.
    pub fn read(bytes: &[u8], width: usize, cases: usize) -> Option<Deep> {
        assert_eq!(bytes.len(), Deep::size(width, cases));
        let mut rest = bytes;
        let mut take = |count: usize| {
            let (part, after) = rest.split_at(count);
            rest = after;
            part
        };
        let set = 2 * width * UNITS;
        let by_bucket = take(BUCKETS * set);
        let by_case = take(if cases > 1 { cases * set } else { 0 });
        let mut first = Vec::with_capacity(cases * BUCKETS * width / 2);
        for case in 0..cases {
            for bucket in 0..BUCKETS {
                for group in 0..width / 2 {
                    let mut weights = Group([[0; 4]; UNITS]);
                    for (unit, four) in weights.0.iter_mut().enumerate() {
                        for (i, w) in four.iter_mut().enumerate() {
                            let at = (4 * group + i) * UNITS + unit;
                            let a = by_bucket[bucket * set + at] as i8;
                            let b = if cases > 1 { by_case[case * set + at] as i8 } else { 0 };
                            *w = a.saturating_add(b);
                        }
                    }
                    first.push(weights);
                }
            }
        }
        let bias = take(BUCKETS * UNITS * 4);
        let after = take(BUCKETS * UNITS);
        let weights = take((LAYERS - 1) * BUCKETS * 2 * UNITS * UNITS);
        let biases = take(LAYERS * BUCKETS * 2 * UNITS * 2);
        let ends = take(LAYERS * BUCKETS * 2 * UNITS);
        let bias: Box<[Sums]> = (bias.as_chunks::<4>().0.as_chunks::<UNITS>().0.iter())
            .map(|b| Aligned(b.map(i32::from_le_bytes)))
            .collect();
        let small: Vec<Small> = (0..BUCKETS)
            .map(|b| Small {
                after: core::array::from_fn(|u| after[b * UNITS + u] as i8 as i16),
                weights: core::array::from_fn(|layer| {
                    core::array::from_fn(|group| {
                        Group(core::array::from_fn(|unit| {
                            core::array::from_fn(|i| {
                                weights[((layer * BUCKETS + b) * 2 * UNITS + 4 * group + i) * UNITS + unit] as i8
                            })
                        }))
                    })
                }),
                biases: core::array::from_fn(|layer| {
                    core::array::from_fn(|i| {
                        let at = 2 * ((layer * BUCKETS + b) * 2 * UNITS + i);
                        i16::from_le_bytes([biases[at], biases[at + 1]]) as i32 * Q_WEIGHT
                    })
                }),
                ends: core::array::from_fn(|layer| {
                    core::array::from_fn(|i| ends[(layer * BUCKETS + b) * 2 * UNITS + i] as i8 as i16)
                }),
            })
            .collect();
        let within = |x: i32, limit: i32| (-limit..=limit).contains(&x);
        let fits = bias.iter().flat_map(|b| b.0).all(|b| within(b, BIAS_LIMIT))
            && small.iter().flat_map(|s| s.biases).flatten().all(|b| within(b, SMALL_BIAS_LIMIT * Q_WEIGHT));
        let tails = small.into_iter().map(Tail::from).collect();
        fits.then(|| Deep { groups: width / 2, first: first.into(), bias, tails })
    }

    /// The first weights of an output, see `Nnue::value`.
    #[inline(always)]
    fn set(&self, output: usize) -> &[Group] {
        &self.first[output * self.groups..][..self.groups]
    }

    /// What the layers add to the output, times `Q_OUT`. `inputs` has a
    /// `byte` for each accumulator, those of the side to move first.
    #[inline(always)]
    pub fn value(&self, output: usize, bucket: usize, inputs: &Inputs) -> i32 {
        let mut sums = Aligned(self.bias[bucket].0);
        layer(&inputs.0[..4 * self.groups], self.set(output), &mut sums);
        finish(&self.tails[bucket], &sums)
    }
}

/// What enters the first layer for `x`, the clipped square of an accumulator:
/// that in units of `1 / Q_IN`, rounded down, where for very few values it is
/// one too many or too few.
#[inline(always)]
pub(super) fn byte(x: i16) -> u8 {
    (((x as u32 + 7) * 254) >> 16) as u8
}

cfg_select! {
    all(target_arch = "x86_64", target_feature = "avx2") => {
        use avx2::{Tail, finish, layer};
    }
    all(target_arch = "wasm32", target_feature = "simd128") => {
        use portable::{Tail, finish};
        use wasm::layer;
    }
    _ => {
        use portable::{Tail, finish, layer};
    }
}

/// `layer` adds to every sum the products of the inputs with its weights, and
/// `finish` is all that comes after the first layer.
#[cfg_attr(all(target_arch = "x86_64", target_feature = "avx2"), allow(dead_code))]
mod portable {
    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    use super::Group;
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    use super::wasm::layer;
    use super::{Aligned, LAYERS, ONE, Q_WEIGHT, Small, Sums, UNITS};

    pub type Tail = Small;

    #[inline(always)]
    pub fn finish(small: &Tail, sums: &Sums) -> i32 {
        let mut sums = Aligned(sums.0);
        let mut total = 0;
        for (s, w) in sums.0.iter().zip(small.after) {
            total += ((*s).clamp(0, ONE) >> 6) as i16 as i32 * w as i32;
        }
        let mut active = Aligned([0u8; 2 * UNITS]);
        for i in 0..LAYERS {
            if i > 0 {
                layer(&active.0, &small.weights[i - 1], &mut sums);
                for s in &mut sums.0 {
                    *s = (*s >> 7) * Q_WEIGHT;
                }
            }
            total += activate(&sums, &small.biases[i], &small.ends[i], &mut active);
        }
        total
    }

    /// Both activations of every sum, and their share of the output. Both
    /// are in units of `1 / Q_IN`, rounded down.
    #[inline(always)]
    pub fn activate(
        sums: &Sums,
        bias: &[i32; 2 * UNITS],
        ends: &[i16; 2 * UNITS],
        active: &mut Aligned<[u8; 2 * UNITS]>,
    ) -> i32 {
        let mut x = [0i16; 2 * UNITS];
        let (square, line) = x.split_at_mut(UNITS);
        for u in 0..UNITS {
            let t = (sums.0[u] + bias[u]).clamp(-ONE, ONE) as i16 * 4;
            // t * t / (Q_IN * Q_WEIGHT^2).
            let t = ((t as i32 * t as i32) >> 16) as i16;
            square[u] = (((t + 1) as i32 * (129 * 4)) >> 16) as i16;
        }
        for u in 0..UNITS {
            line[u] = ((sums.0[u] + bias[UNITS + u]).clamp(0, ONE) >> 6) as i16;
        }
        for (a, x) in active.0.iter_mut().zip(x) {
            *a = x as u8;
        }
        x.iter().zip(ends).map(|(&x, &w)| x as i32 * w as i32).sum()
    }

    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    #[inline(always)]
    pub fn layer(inputs: &[u8], weights: &[Group], sums: &mut Sums) {
        for (four, group) in inputs.as_chunks::<4>().0.iter().zip(weights) {
            for (sum, w) in sums.0.iter_mut().zip(&group.0) {
                *sum += four.iter().zip(w).map(|(&x, &w)| x as i32 * w as i32).sum::<i32>();
            }
        }
    }
}

/// The website's engine runs in WebAssembly, whose compiler makes no dot
/// products of the portable code.
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wasm {
    use super::{Group, Sums, UNITS};
    use core::arch::wasm32::*;

    /// Vectors of sums.
    const VECTORS: usize = UNITS / 4;

    /// `sum + x * w`, four products for each of four sums. Inputs are at most
    /// 127, so two products fit 16 bits, and the relaxed instruction gives the
    /// same on every machine.
    #[inline(always)]
    fn dot(sum: v128, x: v128, w: v128) -> v128 {
        cfg_select! {
            target_feature = "relaxed-simd" => { i32x4_relaxed_dot_i8x16_i7x16_add(w, x, sum) }
            _ => {
                let (a, b) = (i16x8_extmul_low_i8x16(x, w), i16x8_extmul_high_i8x16(x, w));
                let pairs = i16x8_add(
                    i16x8_shuffle::<0, 2, 4, 6, 8, 10, 12, 14>(a, b),
                    i16x8_shuffle::<1, 3, 5, 7, 9, 11, 13, 15>(a, b),
                );
                i32x4_add(sum, i32x4_extadd_pairwise_i16x8(pairs))
            }
        }
    }

    #[inline(always)]
    pub fn layer(inputs: &[u8], weights: &[Group], sums: &mut Sums) {
        let fours = inputs.as_chunks::<4>().0;
        assert!(fours.len() == weights.len());
        // SAFETY: the vectors are inside `sums` and the groups, and any bytes
        // are one.
        unsafe {
            let to = sums.0.as_mut_ptr().cast::<v128>();
            let mut all: [v128; VECTORS] = core::array::from_fn(|v| v128_load(to.add(v)));
            for (four, group) in fours.iter().zip(weights) {
                let x = i32x4_splat(i32::from_le_bytes(*four));
                let w = group.0.as_ptr().cast::<v128>();
                for (v, sum) in all.iter_mut().enumerate() {
                    *sum = dot(*sum, x, v128_load(w.add(v)));
                }
            }
            for (v, sum) in all.into_iter().enumerate() {
                v128_store(to.add(v), sum);
            }
        }
    }
}

#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
mod avx2 {
    use super::{Group, LAYERS, ONE, Q_IN, Q_WEIGHT, Small, Sums, UNITS};
    use core::arch::x86_64::*;

    /// `sum + x * w`, four products for each of eight sums. Inputs are at most
    /// 127, so two products fit 16 bits.
    #[inline(always)]
    fn dot(sum: __m256i, x: __m256i, w: __m256i) -> __m256i {
        // SAFETY: the features are statically enabled.
        unsafe {
            cfg_select! {
                target_feature = "avxvnni" => { _mm256_dpbusd_avx_epi32(sum, x, w) }
                _ => {
                    let pairs = _mm256_maddubs_epi16(x, w);
                    _mm256_add_epi32(sum, _mm256_madd_epi16(pairs, _mm256_set1_epi16(1)))
                }
            }
        }
    }

    /// The vector `i` of some constants.
    #[inline(always)]
    fn vector<T, const N: usize>(all: &[T; N], i: usize) -> __m256i {
        assert!((i + 1) * size_of::<__m256i>() <= size_of_val(all));
        // SAFETY: the vector is inside `all`, and any bytes are one.
        unsafe { _mm256_loadu_si256(all.as_ptr().cast::<__m256i>().add(i)) }
    }

    /// The same numbers as in `Small`, in the order that `finish` wants.
    ///
    /// Packing numbers into fewer bits works inside the halves of vectors, so
    /// the activations do not come out in the order of the units. To put them
    /// in order would take three cycles in every layer, and all that follows
    /// waits for them. The constants are in the order of the activations
    /// instead. The sums stay in the order of the units.
    #[repr(C, align(64))]
    pub struct Tail {
        after: [i8; UNITS],
        /// For the squares of the first sums, times `Q_WEIGHT`.
        fine: [i32; UNITS],
        /// Lines first, then squares, as in all that follows: lines are ready
        /// sooner.
        biases: [[i16; 2 * UNITS]; LAYERS],
        ends: [[i8; 2 * UNITS]; LAYERS],
        weights: [[Group; UNITS / 2]; LAYERS - 1],
    }

    /// The unit at place `i` after `_mm256_packs_epi32`.
    const fn word(i: usize) -> usize {
        i / 16 * 16 + [0, 2, 1, 3][i / 4 % 4] * 4 + i % 4
    }

    /// The unit at place `i` after `_mm256_packus_epi16` of such words.
    const fn byte(i: usize) -> usize {
        i / 4 % 4 * 8 + i / 16 * 4 + i % 4
    }

    impl From<Small> for Tail {
        fn from(small: Small) -> Tail {
            // `Small` has the squares first.
            let other = |i: usize| (1 - i / UNITS) * UNITS;
            let input = |i: usize| other(i) + byte(i % UNITS);
            Tail {
                after: core::array::from_fn(|i| small.after[byte(i)] as i8),
                fine: core::array::from_fn(|u| small.biases[0][u]),
                biases: small.biases.map(|b| core::array::from_fn(|i| (b[other(i) + word(i % UNITS)] / Q_WEIGHT) as i16)),
                ends: small.ends.map(|e| core::array::from_fn(|i| e[input(i)] as i8)),
                // See `mix`: which four bytes group `g` meets in the half of a
                // vector where the unit is.
                weights: small.weights.map(|w| {
                    core::array::from_fn(|g| {
                        Group(core::array::from_fn(|u| {
                            let half = (u / 4 + g / 4) % 2;
                            core::array::from_fn(|i| {
                                let input = input(g / 8 * UNITS + half * 16 + g % 4 * 4 + i);
                                w[input / 4].0[u][input % 4]
                            })
                        }))
                    })
                }),
            }
        }
    }

    /// As the portable one. Nothing goes through memory, and the sums of the
    /// layers but the first are multiples of `Q_WEIGHT`, so 16 bits are enough
    /// to activate them.
    #[inline(always)]
    pub fn finish(tail: &Tail, sums: &Sums) -> i32 {
        const { assert!(UNITS == 32) };
        // SAFETY: AVX2 is statically enabled.
        unsafe {
            let top = _mm256_set1_epi8(Q_IN as i8);
            let mut sums: [__m256i; 4] = core::array::from_fn(|i| vector(&sums.0, i));
            // `t * t / Q_IN` for `t * t` that is at most `Q_IN^2`.
            let divide = |t| _mm256_mulhi_epi16(_mm256_sub_epi16(t, _mm256_set1_epi16(-1)), _mm256_set1_epi16(129 * 4));
            let line = |words: [__m256i; 2], layer: usize| {
                let one = |i: usize| _mm256_adds_epi16(words[i], vector(&tail.biases[layer], i));
                _mm256_min_epu8(_mm256_packus_epi16(one(0), one(1)), top)
            };

            let words = pack(sums.map(|s| _mm256_srai_epi32::<6>(s)));
            let after = _mm256_min_epu8(_mm256_packus_epi16(words[0], words[1]), top);
            let mut total = dot(_mm256_setzero_si256(), after, vector(&tail.after, 0));
            let fine = pack(core::array::from_fn(|i| _mm256_add_epi32(sums[i], vector(&tail.fine, i))));
            let square = fine.map(|t| {
                let t = _mm256_slli_epi16::<2>(_mm256_min_epu16(_mm256_abs_epi16(t), _mm256_set1_epi16(ONE as i16)));
                divide(_mm256_mulhi_epi16(t, t))
            });
            let mut active = [line(words, 0), _mm256_packus_epi16(square[0], square[1])];
            for (i, weights) in tail.weights.iter().enumerate() {
                for (x, half) in active.into_iter().zip(0..) {
                    total = dot(total, x, vector(&tail.ends[i], half));
                }
                let means = mix(sums, active, weights);
                sums = means.map(|s| _mm256_slli_epi32::<6>(s));
                let words = pack(means);
                let square = |v: usize| {
                    let t = _mm256_adds_epi16(words[v], vector(&tail.biases[i + 1], 2 + v));
                    let t = _mm256_min_epu16(_mm256_abs_epi16(t), _mm256_set1_epi16(Q_IN as i16));
                    divide(_mm256_mullo_epi16(t, t))
                };
                active = [line(words, i + 1), _mm256_packus_epi16(square(0), square(1))];
            }
            for (x, half) in active.into_iter().zip(0..) {
                total = dot(total, x, vector(&tail.ends[LAYERS - 1], half));
            }
            let t = _mm_add_epi32(_mm256_castsi256_si128(total), _mm256_extracti128_si256::<1>(total));
            let t = _mm_add_epi32(t, _mm_shuffle_epi32::<0b01_00_11_10>(t));
            _mm_cvtsi128_si32(_mm_add_epi32(t, _mm_shuffle_epi32::<0b10_11_00_01>(t)))
        }
    }

    #[inline(always)]
    fn pack(x: [__m256i; 4]) -> [__m256i; 2] {
        // SAFETY: AVX2 is statically enabled.
        unsafe { [_mm256_packs_epi32(x[0], x[1]), _mm256_packs_epi32(x[2], x[3])] }
    }

    /// Adds the products of the activations with the weights of a layer to the
    /// sums and returns half of that in units of `1 / Q_IN`.
    #[inline(always)]
    fn mix(sums: [__m256i; 4], active: [__m256i; 2], weights: &[Group; UNITS / 2]) -> [__m256i; 4] {
        // SAFETY: AVX2 is statically enabled.
        unsafe {
            // Two sets of sums: the products are ready when the next bytes are.
            let mut sets = [sums, [_mm256_setzero_si256(); 4]];
            for (i, x) in active.into_iter().enumerate() {
                // Each half of a vector repeats one of its four groups of
                // bytes, which takes one cycle instead of the three for a
                // group from anywhere. Then the halves change places.
                for (j, x) in [x, _mm256_permute4x64_epi64::<0b01_00_11_10>(x)].into_iter().enumerate() {
                    let groups = [
                        _mm256_shuffle_epi32::<0b00_00_00_00>(x),
                        _mm256_shuffle_epi32::<0b01_01_01_01>(x),
                        _mm256_shuffle_epi32::<0b10_10_10_10>(x),
                        _mm256_shuffle_epi32::<0b11_11_11_11>(x),
                    ];
                    for (k, x) in groups.into_iter().enumerate() {
                        add(&mut sets[k % 2], x, &weights[8 * i + 4 * j + k]);
                    }
                }
            }
            core::array::from_fn(|v| _mm256_srai_epi32::<7>(_mm256_add_epi32(sets[0][v], sets[1][v])))
        }
    }

    #[inline(always)]
    fn add(sums: &mut [__m256i; 4], x: __m256i, weights: &Group) {
        for (v, sum) in sums.iter_mut().enumerate() {
            *sum = dot(*sum, x, vector(&weights.0, v));
        }
    }

    /// Skipping groups of zeros does not pay: nine in ten have another number.
    #[inline(always)]
    pub fn layer(inputs: &[u8], weights: &[Group], sums: &mut Sums) {
        let fours = inputs.as_chunks::<4>().0;
        assert!(fours.len() == weights.len());
        // SAFETY: AVX2 is statically enabled.
        let repeat = |four: &[u8; 4]| unsafe { _mm256_set1_epi32(i32::from_le_bytes(*four)) };
        // Three sets of sums, as a product takes five cycles and two can start
        // in each.
        // SAFETY: AVX2 is statically enabled.
        let mut sets = [[unsafe { _mm256_setzero_si256() }; 4]; 3];
        sets[0] = core::array::from_fn(|v| vector(&sums.0, v));
        // The width of 256 without a loop. With `vpdpbusd` an evaluation takes
        // 3% less for it; without, where a product takes three instructions, a
        // search took 4.6% longer.
        #[cfg(target_feature = "avxvnni")]
        if let (Ok(fours), Ok(weights)) = (<&[_; 128]>::try_from(fours), <&[_; 128]>::try_from(weights)) {
            macro_rules! eights {
                ($($i:literal)*) => { $(for at in 8 * $i..8 * $i + 8 {
                    add(&mut sets[at % 3], repeat(&fours[at]), &weights[at]);
                })* };
            }
            eights!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
            store(sets, sums);
            return;
        }
        let (x3, x_rest) = fours.as_chunks::<3>();
        let (w3, w_rest) = weights.as_chunks::<3>();
        for (x, w) in x3.iter().zip(w3) {
            for (i, set) in sets.iter_mut().enumerate() {
                add(set, repeat(&x[i]), &w[i]);
            }
        }
        for (x, w) in x_rest.iter().zip(w_rest) {
            add(&mut sets[0], repeat(x), w);
        }
        store(sets, sums);
    }

    /// Adds up the sets of `layer` into `sums`.
    #[inline(always)]
    fn store([a, b, c]: [[__m256i; 4]; 3], sums: &mut Sums) {
        // SAFETY: AVX2 is statically enabled; `Sums` are four vectors, aligned.
        unsafe {
            for v in 0..4 {
                let sum = _mm256_add_epi32(_mm256_add_epi32(a[v], b[v]), c[v]);
                _mm256_store_si256(sums.0.as_mut_ptr().cast::<__m256i>().add(v), sum);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::nnue::QA;
    use super::*;

    /// The shortcuts for divisions.
    #[test]
    fn activations() {
        let mut wrong = 0;
        for a in -400..=400i16 {
            let a = (a as i32).clamp(0, QA);
            let exact = a * a * Q_IN / (QA * QA);
            let byte = byte((a * a) as i16) as i32;
            assert!((byte - exact).abs() <= 1 && (a % QA != 0 || byte == exact), "{a}");
            wrong += (byte != exact) as i32;
        }
        assert!(wrong <= 6, "{wrong}");
        for s in -2 * ONE..=2 * ONE {
            let mut active = Aligned([0; 2 * UNITS]);
            let sums = Aligned(core::array::from_fn(|u| s + 5 * u as i32));
            let bias = core::array::from_fn(|u| 64 - 5 * (u % UNITS) as i32);
            let total = portable::activate(&sums, &bias, &[1; 2 * UNITS], &mut active);
            let t = (s + 64).clamp(-ONE, ONE) as i64;
            let (square, line) = (t * t * Q_IN as i64 / (ONE as i64).pow(2), t.max(0) / Q_WEIGHT as i64);
            assert_eq!((active.0[3] as i64, active.0[40] as i64), (square, line), "{s}");
            assert_eq!(total as i64, UNITS as i64 * (square + line));
        }
    }

    fn generator() -> impl FnMut() -> u32 {
        let mut state = 1u64;
        move || {
            state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (state >> 33) as u32
        }
    }

    /// The vector code equals the portable one.
    #[test]
    fn layers() {
        let mut random = generator();
        for size in [64, 128, 512, 640, 2048] {
            for kind in 0..3 {
                let inputs: Vec<u8> = (0..size)
                    .map(|_| [127, if random().is_multiple_of(4) { random() % 128 } else { 0 }, 0][kind] as u8)
                    .collect();
                let mut weight = || if kind == 0 { -128 } else { random() as i8 };
                let weights: Vec<Group> =
                    (0..size / 4).map(|_| Group(core::array::from_fn(|_| core::array::from_fn(|_| weight())))).collect();
                let (mut a, mut b) = (Aligned([5; UNITS]), Aligned([5; UNITS]));
                layer(&inputs, &weights, &mut a);
                portable::layer(&inputs, &weights, &mut b);
                assert_eq!(a.0, b.0);
            }
        }
    }

    /// The same for all that comes after the first layer: for sums around
    /// every step of an activation, for sums and biases as large as can be,
    /// and for weights that make later sums large.
    #[test]
    fn tails() {
        let mut random = generator();
        for kind in 0..6 {
            let mut weight = || [random() as i8, random() as i8 / 8, 127, -128, 0, 1][kind];
            let after = core::array::from_fn(|_| weight() as i16);
            let weights = core::array::from_fn(|_| {
                core::array::from_fn(|_| Group(core::array::from_fn(|_| core::array::from_fn(|_| weight()))))
            });
            let ends = core::array::from_fn(|_| core::array::from_fn(|_| weight() as i16));
            let biases = core::array::from_fn(|_| {
                core::array::from_fn(|_| {
                    let large = if random().is_multiple_of(2) { SMALL_BIAS_LIMIT } else { -SMALL_BIAS_LIMIT };
                    let small = random() as i32 % 300 - 150;
                    Q_WEIGHT * if random().is_multiple_of(8) { large } else { small }
                })
            });
            let small = Small { after, weights, biases, ends };
            let mut sums = Vec::new();
            for s in -2 * ONE..=2 * ONE {
                sums.push(Aligned(core::array::from_fn(|u| s + 37 * u as i32)));
                let wide = |random: u32| (random as i32 - (1 << 30)) >> (random % 18);
                sums.push(Aligned(core::array::from_fn(|_| wide(random()))));
            }
            let expected: Vec<i32> = sums.iter().map(|s| portable::finish(&small, s)).collect();
            let tail = Tail::from(small);
            for (s, e) in sums.iter().zip(expected) {
                assert_eq!(finish(&tail, s), e, "{:?}", s.0);
            }
        }
    }

    #[test]
    fn large_biases_are_rejected() {
        let width = 64;
        let good = vec![0; Deep::size(width, 1)];
        assert!(Deep::read(&good, width, 1).is_some());
        let first = BUCKETS * 2 * width * UNITS;
        let last = good.len() - BUCKETS * LAYERS * 2 * UNITS - 2;
        for (at, bias) in [(first, &(BIAS_LIMIT + 1).to_le_bytes()[..]), (last, &i16::MIN.to_le_bytes()[..])] {
            let mut bad = good.clone();
            bad[at..at + bias.len()].copy_from_slice(bias);
            assert!(Deep::read(&bad, width, 1).is_none());
        }
    }
}
