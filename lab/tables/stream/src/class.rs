//! Classes of positions and the number of a position within its class
//! (supplement, section 3, "The number of a position").

use crate::random::Random;
use crate::rules::Pos;
use std::sync::LazyLock;

const fn binomials() -> [[u64; 33]; 33] {
    let mut t = [[0; 33]; 33];
    let mut n = 0;
    while n <= 32 {
        t[n][0] = 1;
        let mut k = 1;
        while k <= n {
            t[n][k] = t[n - 1][k - 1] + if k < n { t[n - 1][k] } else { 0 };
            k += 1;
        }
        n += 1;
    }
    t
}

/// `C[n][k]`, 0 for `k > n`.
static C: [[u64; 33]; 33] = binomials();

const LOW: u32 = 0xF;
const HIGH: u32 = 0xF000_0000;
const MIDDLE: u32 = !(LOW | HIGH);

/// Men and kings of the side to move (`w`, `x`) and of the opponent (`b`, `y`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct Class {
    pub w: u32,
    pub x: u32,
    pub b: u32,
    pub y: u32,
}

impl core::fmt::Display for Class {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}m{}k.{}m{}k", self.w, self.x, self.b, self.y)
    }
}

/// Files with kings have at most six pieces of a kind; those with men only, which are ours, up to twelve a side.
pub const SLOTS: usize = 7 * 7 * 7 * 7 + 13 * 13;

impl Class {
    #[inline(always)]
    pub fn of(p: &Pos) -> Class {
        Class {
            w: (p.own & !p.kings).count_ones(),
            x: (p.own & p.kings).count_ones(),
            b: (p.enemy & !p.kings).count_ones(),
            y: (p.enemy & p.kings).count_ones(),
        }
    }

    pub fn pieces(&self) -> u32 {
        self.w + self.x + self.b + self.y
    }

    /// Place in a table of classes; `None` if there can be no file.
    #[inline(always)]
    pub fn slot(&self) -> Option<usize> {
        let most = self.w.max(self.x).max(self.b).max(self.y);
        if self.x + self.y == 0 && most <= 12 {
            return Some((7 * 7 * 7 * 7 + self.w * 13 + self.b) as usize);
        }
        (most <= 6).then_some((((self.w * 7 + self.x) * 7 + self.b) * 7 + self.y) as usize)
    }

    /// The six bases of the digits in a part.
    #[inline(always)]
    fn bases(&self, a: u32, c: u32) -> [u64; 6] {
        let Class { w, x, b, y } = *self;
        let free = 32 - w - b;
        if a > w || c > b || w - a > 24 {
            return [0; 6];
        }
        let c_of = |n: u32, k: u32| C[n as usize][k as usize];
        [c_of(4, a), c_of(24, w - a), c_of(4, c), c_of(24 - w + a, b - c), c_of(free, x), c_of(free - x, y)]
    }

    /// Where each part starts, and the number of positions at the end.
    pub fn parts(&self) -> [u64; 26] {
        let mut starts = [0; 26];
        for part in 0..25 {
            starts[part + 1] = starts[part] + self.bases(part as u32 / 5, part as u32 % 5).iter().product::<u64>();
        }
        starts
    }

    /// The number of a position of this class.
    #[inline(always)]
    pub fn number(&self, p: &Pos, parts: &[u64; 26]) -> u64 {
        let (wm, bm) = (p.own & !p.kings, p.enemy & !p.kings);
        let (wk, bk) = (p.own & p.kings, p.enemy & p.kings);
        let (a, c) = ((wm & LOW).count_ones(), (bm & HIGH).count_ones());
        let bases = self.bases(a, c);
        let free = !(wm | bm);
        let mut n = rank(wm & LOW, LOW);
        n = n * bases[1] + rank(wm & MIDDLE, MIDDLE);
        n = n * bases[2] + rank(bm & HIGH, HIGH);
        n = n * bases[3] + rank(bm & MIDDLE, MIDDLE & !wm);
        n = n * bases[4] + rank(wk, free);
        n = n * bases[5] + rank(bk, free & !wk);
        parts[(a * 5 + c) as usize] + n
    }

    /// The position with a number.
    pub fn position(&self, number: u64, parts: &[u64; 26]) -> Pos {
        let part = parts.partition_point(|&start| start <= number) as u32 - 1;
        let (a, c) = (part / 5, part % 5);
        let bases = self.bases(a, c);
        let mut n = number - parts[part as usize];
        let mut digits = [0; 6];
        for i in (0..6).rev() {
            digits[i] = n % bases[i];
            n /= bases[i];
        }
        let own_low = unrank(digits[0], a, LOW);
        let own = own_low | unrank(digits[1], self.w - a, MIDDLE);
        let enemy = unrank(digits[2], c, HIGH) | unrank(digits[3], self.b - c, MIDDLE & !own);
        let free = !(own | enemy);
        let own_kings = unrank(digits[4], self.x, free);
        let enemy_kings = unrank(digits[5], self.y, free & !own_kings);
        Pos { own: own | own_kings, enemy: enemy | enemy_kings, kings: own_kings | enemy_kings }
    }

    /// All classes with so many pieces and at least one on each side.
    pub fn all(pieces: u32) -> Vec<Class> {
        let mut list = Vec::new();
        for w in 0..=pieces {
            for x in 0..=pieces - w {
                for b in 0..=pieces - w - x {
                    let y = pieces - w - x - b;
                    if w + x > 0 && b + y > 0 {
                        list.push(Class { w, x, b, y });
                    }
                }
            }
        }
        list
    }
}

/// `SETS[k]`: all sets of `k` bits in the order of their ranks. The sets within the first `n` bits are the first `C(n, k)` of them.
/// With more than six bits only those within 24, the squares of men that are not on an edge row.
static SETS: [LazyLock<Vec<u32>>; 13] = {
    const fn of<const K: usize>() -> LazyLock<Vec<u32>> {
        LazyLock::new(|| {
            let end = C[if K > 6 { 24 } else { 32 }][K] as usize;
            let next = |&s: &u64| {
                let low = s.isolate_lowest_one();
                let up = s + low;
                Some(((up ^ s) >> 2).checked_div(low)? | up)
            };
            std::iter::successors(Some((1u64 << K) - 1), next).take(end).map(|s| s as u32).collect()
        })
    }
    [
        of::<0>(),
        of::<1>(),
        of::<2>(),
        of::<3>(),
        of::<4>(),
        of::<5>(),
        of::<6>(),
        of::<7>(),
        of::<8>(),
        of::<9>(),
        of::<10>(),
        of::<11>(),
        of::<12>(),
    ]
};

/// Draws positions of a class, all with the same chance. Much faster than `position` of a random number, and the number comes with it.
pub struct Drawer {
    starts: [u64; 26],
    bases: [[u64; 6]; 25],
    /// For each part the sets that its six digits stand for.
    sets: [[&'static [u32]; 6]; 25],
}

impl Drawer {
    pub fn new(class: &Class) -> Drawer {
        let part = |i: usize| (i as u32 / 5, i as u32 % 5);
        let bases = std::array::from_fn(|i| class.bases(part(i).0, part(i).1));
        let sets = std::array::from_fn(|i| {
            let (a, c) = part(i);
            if bases[i][0] == 0 {
                return [&[][..]; 6];
            }
            [a, class.w - a, c, class.b - c, class.x, class.y].map(|k| SETS[k as usize].as_slice())
        });
        Drawer { starts: class.parts(), bases, sets }
    }

    #[inline(always)]
    pub fn draw(&self, random: &mut Random) -> (Pos, u64) {
        let place = random.below(self.starts[25]);
        let part = self.starts[1..25].iter().map(|&s| (s <= place) as usize).sum::<usize>();
        let (bases, sets) = (&self.bases[part], &self.sets[part]);
        let mut number = 0;
        // A base is below 2^23, so 32 random bits are enough.
        let mut digit = |i: usize, random: u32| {
            let d = (random as u64 * bases[i]) >> 32;
            number = number * bases[i] + d;
            sets[i][d as usize]
        };
        let r = [random.bits(), random.bits(), random.bits()];
        let own = digit(0, r[0] as u32) | digit(1, (r[0] >> 32) as u32) << 4;
        let enemy = digit(2, r[1] as u32) << 28 | spread(digit(3, (r[1] >> 32) as u32), MIDDLE & !own);
        let free = !(own | enemy);
        let own_kings = spread(digit(4, r[2] as u32), free);
        let enemy_kings = spread(digit(5, (r[2] >> 32) as u32), free & !own_kings);
        let p = Pos { own: own | own_kings, enemy: enemy | enemy_kings, kings: own_kings | enemy_kings };
        (p, self.starts[part] + number)
    }
}

/// The bits of `set` on the squares of `within`, the lowest on the lowest.
#[inline(always)]
pub fn spread(set: u32, within: u32) -> u32 {
    #[cfg(target_feature = "bmi2")]
    // SAFETY: the processor has it.
    return unsafe { core::arch::x86_64::_pdep_u32(set, within) };
    #[cfg(not(target_feature = "bmi2"))]
    {
        let (mut rest, mut set, mut out) = (within, set, 0);
        while set != 0 {
            let low = rest.isolate_lowest_one();
            out |= if set & 1 != 0 { low } else { 0 };
            rest ^= low;
            set >>= 1;
        }
        out
    }
}

/// Rank of a set within a larger one: the sum of `C(p_i, i)`.
#[inline(always)]
fn rank(mut set: u32, within: u32) -> u64 {
    let (mut sum, mut i) = (0, 1);
    while set != 0 {
        let below = (set.isolate_lowest_one()) - 1;
        sum += C[(within & below).count_ones() as usize][i];
        set &= set - 1;
        i += 1;
    }
    sum
}

fn unrank(mut number: u64, count: u32, within: u32) -> u32 {
    let mut squares = [0; 32];
    let mut n = 0;
    let mut rest = within;
    while rest != 0 {
        squares[n] = rest.isolate_lowest_one();
        rest &= rest - 1;
        n += 1;
    }
    let mut set = 0;
    let mut p = n;
    for i in (1..=count as usize).rev() {
        p -= 1;
        while C[p][i] > number {
            p -= 1;
        }
        number -= C[p][i];
        set |= squares[p];
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_position_has_its_own_number() {
        for class in (2..=3).flat_map(Class::all) {
            let parts = class.parts();
            for i in 0..parts[25] {
                let p = class.position(i, &parts);
                assert!(p.is_valid() && Class::of(&p) == class, "{class} {i} {p:?}");
                assert_eq!(class.number(&p, &parts), i);
            }
        }
    }

    #[test]
    fn a_drawn_position_comes_with_its_number() {
        let mut random = Random::new(1);
        let men = (10..=14).map(|n| Class { w: n / 2, x: 0, b: n - n / 2, y: 0 });
        for class in (2..=9).flat_map(Class::all).filter(|c| c.slot().is_some()).step_by(7).chain(men).chain([Class {
            w: 12,
            x: 0,
            b: 12,
            y: 0,
        }]) {
            let (parts, drawer) = (class.parts(), Drawer::new(&class));
            let mut seen = 0u32;
            for _ in 0..500 {
                let (p, number) = drawer.draw(&mut random);
                assert!(p.is_valid() && Class::of(&p) == class, "{class} {p:?}");
                assert_eq!((class.number(&p, &parts), class.position(number, &parts)), (number, p), "{class}");
                seen |= 1 << (32 * number / parts[25]);
            }
            assert!(seen.count_ones() > 26 || parts[25] < 32, "{class}: not spread evenly, {seen:x}");
        }
    }

    /// Sums of the paper, table S1.
    #[test]
    fn numbers_of_positions_are_those_of_the_paper() {
        let count = |pieces| {
            let side = |c: &Class| c.w + c.x <= 6 && c.b + c.y <= 6;
            Class::all(pieces).into_iter().filter(side).map(|c| c.parts()[25]).sum::<u64>()
        };
        assert_eq!((2..=6).map(count).sum::<u64>(), 2_571_945_320);
        assert_eq!(count(7), 34_243_113_624);
        assert_eq!(count(8), 378_018_103_041);
    }
}
