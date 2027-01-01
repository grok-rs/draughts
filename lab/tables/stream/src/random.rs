//! Random numbers: SplitMix64.

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        let mut r = Random(seed);
        // Neighbouring seeds shall not begin alike.
        Random(r.bits())
    }

    #[inline(always)]
    pub fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }

    #[inline(always)]
    pub fn below(&mut self, n: u64) -> u64 {
        ((self.bits() as u128 * n as u128) >> 64) as u64
    }

    /// True with this chance.
    #[inline(always)]
    pub fn chance(&mut self, share: f64) -> bool {
        ((self.bits() >> 11) as f64) < share * (1u64 << 53) as f64
    }
}

/// Draws numbers with given weights, each in the same short time (the alias method).
pub struct Weighted(Vec<(f64, u32, u32)>);

impl Weighted {
    pub fn new(weights: &[f64]) -> Weighted {
        let some: Vec<usize> = (0..weights.len()).filter(|&i| weights[i] > 0.0).collect();
        let (n, sum) = (some.len(), some.iter().map(|&i| weights[i]).sum::<f64>());
        assert!(n > 0 && sum.is_finite(), "weights without a sum");
        let mut share: Vec<f64> = some.iter().map(|&i| weights[i] * n as f64 / sum).collect();
        let (mut small, mut large): (Vec<_>, Vec<_>) = (0..n).partition(|&i| share[i] < 1.0);
        let mut table: Vec<_> = some.iter().map(|&i| (1.0, i as u32, i as u32)).collect();
        while let (Some(s), Some(&l)) = (small.pop(), large.last()) {
            table[s] = (share[s], some[s] as u32, some[l] as u32);
            share[l] -= 1.0 - share[s];
            if share[l] < 1.0 {
                small.extend(large.pop());
            }
        }
        Weighted(table)
    }

    #[inline(always)]
    pub fn draw(&self, random: &mut Random) -> usize {
        let (share, one, other) = self.0[random.below(self.0.len() as u64) as usize];
        if random.chance(share) { one as usize } else { other as usize }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_are_kept() {
        let (weighted, mut random) = (Weighted::new(&[1.0, 0.0, 5.0, 2.0]), Random::new(3));
        let mut seen = [0; 4];
        (0..80_000).for_each(|_| seen[weighted.draw(&mut random)] += 1);
        for (n, want) in seen.into_iter().zip([10_000i32, 0, 50_000, 20_000]) {
            assert!((n - want).abs() < 600, "{seen:?}");
        }
    }
}
