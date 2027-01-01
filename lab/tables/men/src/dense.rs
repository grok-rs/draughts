//! The table that is being built: three bits for each position of a class with men only, in the numbering of the published files.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use stream::Pos;
use stream::cells::gather;
use stream::class::Class;
use stream::random::Random;

const MIDDLE: u32 = 0x0FFF_FFF0;
/// Values in a word.
const EACH: u64 = 21;

/// Ranks of sets within 24 squares, eight squares at a time: `[which eight][how many before][the eight]`.
struct Ranks([Vec<[u32; 256]>; 3]);

impl Ranks {
    fn new() -> Ranks {
        let mut c = [[0u32; 14]; 25];
        for n in 0..25 {
            c[n][0] = 1;
            for k in 1..14 {
                c[n][k] = if n == 0 { 0 } else { c[n - 1][k - 1] + c[n - 1][k] };
            }
        }
        let part = |base: usize, before: usize, set: usize| {
            let squares = (0..8).filter(|i| set >> i & 1 != 0);
            squares.zip(before + 1..).map(|(i, k)| if k < 14 { c[base + i][k] } else { 0 }).sum()
        };
        Ranks(
            [0, 8, 16].map(|base| (0..=base.min(12)).map(|before| std::array::from_fn(|set| part(base, before, set))).collect()),
        )
    }

    #[inline(always)]
    fn of(&self, set: u32) -> u64 {
        let (low, both) = ((set & 0xFF).count_ones(), (set & 0xFFFF).count_ones());
        let of = |i: usize, before: u32| self.0[i][before as usize][(set >> (8 * i) & 0xFF) as usize] as u64;
        of(0, 0) + of(1, low) + of(2, both)
    }
}

/// Ranks of sets of at most four squares.
const FEW: [u8; 16] = [0, 0, 1, 0, 2, 1, 2, 0, 3, 3, 4, 1, 5, 2, 3, 0];

/// The numbering of `stream::class`, for men only and faster.
pub struct Numbers {
    pub class: Class,
    pub parts: [u64; 26],
    bases: [[u64; 3]; 25],
    ranks: Ranks,
}

impl Numbers {
    pub fn new(own: u32, enemy: u32) -> Numbers {
        let class = Class { w: own, x: 0, b: enemy, y: 0 };
        let c = |n: u32, k: u32| if k > n { 0 } else { (0..k as u64).fold(1, |r, i| r * (n as u64 - i) / (i + 1)) };
        let bases = std::array::from_fn(|part| {
            let (a, e) = (part as u32 / 5, part as u32 % 5);
            if a > own || e > enemy || own - a > 24 { [0; 3] } else { [c(24, own - a), c(4, e), c(24 - (own - a), enemy - e)] }
        });
        Numbers { class, parts: class.parts(), bases, ranks: Ranks::new() }
    }

    /// The number of a position with these men, both seen from the side to move.
    #[inline(always)]
    pub fn of(&self, own: u32, enemy: u32) -> u64 {
        let part = ((own & 15).count_ones() * 5 + (enemy >> 28).count_ones()) as usize;
        let b = &self.bases[part];
        let n = FEW[(own & 15) as usize] as u64 * b[0] + self.ranks.of(own >> 4 & 0xFF_FFFF);
        let n = n * b[1] + FEW[(enemy >> 28) as usize] as u64;
        self.parts[part] + n * b[2] + self.ranks.of(gather(enemy & MIDDLE, MIDDLE & !own))
    }
}

/// The positions that a table holds, each with a number.
pub trait Numbering: Sync {
    fn class(&self) -> Class;
    fn count(&self) -> u64;
}

impl Numbering for Numbers {
    fn class(&self) -> Class {
        self.class
    }

    fn count(&self) -> u64 {
        self.parts[25]
    }
}

/// Values of all positions of a class, or of a part of one. 0: not known yet, or no move and no capture. Otherwise 1 + the number of
/// the interval.
pub struct Dense<N = Numbers> {
    pub numbers: N,
    words: Vec<AtomicU64>,
    /// All ones, except in a table that only pretends.
    fold: usize,
}

impl Dense {
    pub fn new(own: u32, enemy: u32) -> Dense {
        Dense::with(Numbers::new(own, enemy))
    }

    /// A table with invented values, as common as in 5 against 5, which takes at most 1 GB. Only for measuring the time of a pass.
    pub fn pretended(own: u32, enemy: u32) -> Dense {
        Dense::invented(Numbers::new(own, enemy), 0.0)
    }

    pub fn at(&self, p: &Pos) -> u8 {
        self.get(self.numbers.of(p.own, p.enemy))
    }
}

impl<N: Numbering> Dense<N> {
    pub fn with(numbers: N) -> Dense<N> {
        let mut words = Vec::new();
        words.resize_with(numbers.count().div_ceil(EACH) as usize, || AtomicU64::new(0));
        Dense { numbers, words, fold: usize::MAX }
    }

    /// The same for any numbers, and with this share of values that are open.
    pub fn invented(numbers: N, open: f64) -> Dense<N> {
        let size = (numbers.count().div_ceil(EACH) as usize).next_power_of_two().min(1 << 27);
        let mut random = Random::new(1);
        let mut value = || {
            let value = [1, 2, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 6, 6][random.below(14) as usize];
            if open > 0.0 && random.chance(open) { 3 } else { value }
        };
        let mut word = || (0..EACH).fold(0, |w, _| w << 3 | value());
        let some: Vec<u64> = (0..1 << 16).map(|_| word()).collect();
        Dense { numbers, words: some.into_iter().cycle().take(size).map(AtomicU64::new).collect(), fold: size - 1 }
    }

    #[inline(always)]
    fn word(&self, number: u64) -> usize {
        (number / EACH) as usize & self.fold
    }

    #[inline(always)]
    pub fn get(&self, number: u64) -> u8 {
        (self.words[self.word(number)].load(Relaxed) >> (3 * (number % EACH)) & 7) as u8
    }

    /// Each value is set once, so there is nothing to clear.
    #[inline(always)]
    pub fn set(&self, number: u64, value: u8) {
        self.words[self.word(number)].fetch_or((value as u64) << (3 * (number % EACH)), Relaxed);
    }

    /// Asks for the word of a position that will be read soon.
    #[inline(always)]
    #[allow(unsafe_code)]
    pub fn fetch(&self, number: u64) {
        #[cfg(target_arch = "x86_64")]
        {
            use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            // SAFETY: a prefetch may take any address.
            unsafe { _mm_prefetch::<_MM_HINT_T0>(self.words.as_ptr().wrapping_add(self.word(number)).cast()) };
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = number;
    }

    /// Writes the values as they are, for a pass that goes on later.
    pub fn save(&self, out: &mut impl Write) -> io::Result<()> {
        self.words
            .chunks(1 << 13)
            .try_for_each(|words| out.write_all(&words.iter().flat_map(|w| w.load(Relaxed).to_le_bytes()).collect::<Vec<u8>>()))
    }

    pub fn load(&mut self, from: &mut impl Read) -> io::Result<()> {
        let mut bytes = vec![0; 8 << 13];
        self.words.chunks_mut(1 << 13).try_for_each(|words| {
            let bytes = &mut bytes[..8 * words.len()];
            from.read_exact(bytes)?;
            let values = bytes.as_chunks().0.iter().map(|b| u64::from_le_bytes(*b));
            words.iter_mut().zip(values).for_each(|(w, v)| *w.get_mut() = v);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stream::class::Drawer;

    #[test]
    fn numbers_are_those_of_the_files() {
        let mut random = Random::new(7);
        for (own, enemy) in [(1, 1), (4, 4), (5, 3), (6, 4), (5, 5), (6, 6), (7, 6), (12, 12), (0, 2)] {
            let numbers = Numbers::new(own, enemy);
            let drawer = Drawer::new(&numbers.class);
            for _ in 0..2000 {
                let (p, number) = drawer.draw(&mut random);
                assert_eq!(numbers.of(p.own, p.enemy), number, "{own} against {enemy}: {p:?}");
            }
        }
    }

    #[test]
    fn values_stay_where_they_were_put() {
        let dense = Dense::new(2, 1);
        let values: Vec<u8> = (0..dense.numbers.count()).map(|i| (i * i % 7) as u8).collect();
        for i in (0..values.len()).rev() {
            dense.set(i as u64, values[i]);
        }
        assert!((0..values.len()).all(|i| dense.get(i as u64) == values[i]));
    }
}
