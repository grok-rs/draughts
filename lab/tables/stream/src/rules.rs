//! Positions and moves of Russian draughts in the numbering of the paper.
//!
//! Row `r` (0 to 7, upward, seen from the side to move) holds the squares
//! `4r` to `4r + 3` from left to right: a1 = 0, c1 = 1, b2 = 4, h8 = 31 with
//! White to move. A position is always seen from the side to move, who moves up.

use crate::random::Random;
use core::ops::{BitAnd, BitOr, Not, Shl, Shr};

/// A position: pieces of the side to move, of the opponent, kings of both.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct Pos {
    pub own: u32,
    pub enemy: u32,
    pub kings: u32,
}

pub const START: Pos = Pos { own: 0x0000_0FFF, enemy: 0xFFF0_0000, kings: 0 };
/// The row where the men of the side to move become kings.
const LAST: u32 = 0xF000_0000;
/// Rows that begin on file a, and the others.
const EVEN: u32 = 0x0F0F_0F0F;
const ODD: u32 = !EVEN;
const LEFT: u32 = 0x1111_1111;
const RIGHT: u32 = 0x8888_8888;

/// A board, or several side by side that the processor treats at once.
pub trait Word:
    Copy
    + BitAnd<Output = Self>
    + BitOr<Output = Self>
    + BitAnd<u32, Output = Self>
    + Shl<u32, Output = Self>
    + Shr<u32, Output = Self>
    + Not<Output = Self>
{
}
impl Word for u32 {}

/// Eight boards. The compiler makes vectors of arrays in one place and not in the next, so they are written down where the processor has them.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Eight(Lanes);
impl Word for Eight {}

#[cfg(target_feature = "avx2")]
mod lanes {
    use core::arch::x86_64::*;
    pub type Lanes = __m256i;

    // SAFETY for all: the processor has AVX2, and nothing but the last two touches memory: 32 bytes of an array of that size.
    #[inline(always)]
    pub fn all(x: u32) -> Lanes {
        unsafe { _mm256_set1_epi32(x as i32) }
    }
    #[inline(always)]
    pub fn and(a: Lanes, b: Lanes) -> Lanes {
        unsafe { _mm256_and_si256(a, b) }
    }
    #[inline(always)]
    pub fn or(a: Lanes, b: Lanes) -> Lanes {
        unsafe { _mm256_or_si256(a, b) }
    }
    #[inline(always)]
    pub fn not(a: Lanes) -> Lanes {
        unsafe { _mm256_xor_si256(a, _mm256_set1_epi32(-1)) }
    }
    #[inline(always)]
    pub fn up(a: Lanes, by: u32) -> Lanes {
        unsafe { _mm256_sll_epi32(a, _mm_cvtsi32_si128(by as i32)) }
    }
    #[inline(always)]
    pub fn down(a: Lanes, by: u32) -> Lanes {
        unsafe { _mm256_srl_epi32(a, _mm_cvtsi32_si128(by as i32)) }
    }
    /// A bit for each board that is empty.
    #[inline(always)]
    pub fn empty(a: Lanes) -> u8 {
        unsafe { _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpeq_epi32(a, _mm256_setzero_si256()))) as u8 }
    }
    #[inline(always)]
    pub fn load(a: &[u32; 8]) -> Lanes {
        unsafe { _mm256_loadu_si256(a.as_ptr().cast()) }
    }
}

#[cfg(not(target_feature = "avx2"))]
mod lanes {
    pub type Lanes = [u32; 8];
    pub fn all(x: u32) -> Lanes {
        [x; 8]
    }
    pub fn and(a: Lanes, b: Lanes) -> Lanes {
        core::array::from_fn(|i| a[i] & b[i])
    }
    pub fn or(a: Lanes, b: Lanes) -> Lanes {
        core::array::from_fn(|i| a[i] | b[i])
    }
    pub fn not(a: Lanes) -> Lanes {
        a.map(|b| !b)
    }
    pub fn up(a: Lanes, by: u32) -> Lanes {
        a.map(|b| b << by)
    }
    pub fn down(a: Lanes, by: u32) -> Lanes {
        a.map(|b| b >> by)
    }
    /// A bit for each board that is empty.
    pub fn empty(a: Lanes) -> u8 {
        (0..8).fold(0, |bits, i| bits | ((a[i] == 0) as u8) << i)
    }
    pub fn load(a: &[u32; 8]) -> Lanes {
        *a
    }
}
use lanes::Lanes;

impl BitAnd for Eight {
    type Output = Eight;
    #[inline(always)]
    fn bitand(self, other: Eight) -> Eight {
        Eight(lanes::and(self.0, other.0))
    }
}
impl BitAnd<u32> for Eight {
    type Output = Eight;
    #[inline(always)]
    fn bitand(self, other: u32) -> Eight {
        Eight(lanes::and(self.0, lanes::all(other)))
    }
}
impl BitOr for Eight {
    type Output = Eight;
    #[inline(always)]
    fn bitor(self, other: Eight) -> Eight {
        Eight(lanes::or(self.0, other.0))
    }
}
impl Shl<u32> for Eight {
    type Output = Eight;
    #[inline(always)]
    fn shl(self, by: u32) -> Eight {
        Eight(lanes::up(self.0, by))
    }
}
impl Shr<u32> for Eight {
    type Output = Eight;
    #[inline(always)]
    fn shr(self, by: u32) -> Eight {
        Eight(lanes::down(self.0, by))
    }
}
impl Not for Eight {
    type Output = Eight;
    #[inline(always)]
    fn not(self) -> Eight {
        Eight(lanes::not(self.0))
    }
}

/// `step` for boards side by side.
#[inline(always)]
fn stepped<W: Word>(b: W, dir: usize) -> W {
    match dir {
        0 => (b & (EVEN & !LEFT)) << 3 | (b & ODD) << 4,
        1 => (b & EVEN) << 4 | (b & (ODD & !RIGHT)) << 5,
        2 => (b & EVEN) >> 4 | (b & (ODD & !RIGHT)) >> 3,
        _ => (b & (EVEN & !LEFT)) >> 5 | (b & ODD) >> 4,
    }
}

/// Boards in columns, as many as are treated together.
pub struct Boards<const N: usize> {
    pub own: [[u32; 8]; N],
    pub enemy: [[u32; 8]; N],
    pub kings: [[u32; 8]; N],
}

impl<const N: usize> Boards<N> {
    pub fn new() -> Self {
        Boards { own: [[0; 8]; N], enemy: [[0; 8]; N], kings: [[0; 8]; N] }
    }

    #[inline(always)]
    pub fn set(&mut self, i: usize, p: &Pos) {
        (self.own[i / 8][i % 8], self.enemy[i / 8][i % 8], self.kings[i / 8][i % 8]) = (p.own, p.enemy, p.kings);
    }

    #[inline(always)]
    pub fn get(&self, i: usize) -> Pos {
        Pos { own: self.own[i / 8][i % 8], enemy: self.enemy[i / 8][i % 8], kings: self.kings[i / 8][i % 8] }
    }

    /// For the boards `8 * i` to `8 * i + 7` a bit each: whether the side to move has a capture, and whether it has another move.
    /// `with_kings`: false if it has no king on any of them.
    #[inline(always)]
    pub fn moves(&self, i: usize, with_kings: bool) -> (u8, u8) {
        let [own, enemy, kings] = [&self.own[i], &self.enemy[i], &self.kings[i]].map(|b| Eight(lanes::load(b)));
        let empty = !(own | enemy);
        let (men, crowned) = (own & !kings, own & kings);
        let mut captures = own & enemy; // none
        let mut moves = (stepped(men, 0) | stepped(men, 1)) & empty;
        for dir in 0..4 {
            let mut from = men;
            if with_kings {
                // A king reaches a piece from every empty square before it. Six squares lie between the corners.
                let mut line = crowned;
                for _ in 0..5 {
                    line = line | stepped(line, dir) & empty;
                }
                from = men | line;
                moves = moves | stepped(crowned, dir) & empty;
            }
            captures = captures | stepped(stepped(from, dir) & enemy, dir) & empty;
        }
        (!lanes::empty(captures.0), !lanes::empty(moves.0))
    }
}

impl<const N: usize> Default for Boards<N> {
    fn default() -> Self {
        Boards::new()
    }
}

/// One step: 0 up-left, 1 up-right, 2 down-right, 3 down-left. What leaves the board is gone.
#[inline(always)]
pub const fn step(b: u32, dir: usize) -> u32 {
    match dir {
        0 => (b & EVEN & !LEFT) << 3 | (b & ODD) << 4,
        1 => (b & EVEN) << 4 | (b & ODD & !RIGHT) << 5,
        2 => (b & EVEN) >> 4 | (b & ODD & !RIGHT) >> 3,
        _ => (b & EVEN & !LEFT) >> 5 | (b & ODD) >> 4,
    }
}

/// All squares beyond a square in a direction.
static RAY: [[u32; 32]; 4] = {
    let mut rays = [[0; 32]; 4];
    let mut dir = 0;
    while dir < 4 {
        let mut s = 0;
        while s < 32 {
            let mut b = step(1 << s, dir);
            while b != 0 {
                rays[dir][s] |= b;
                b = step(b, dir);
            }
            s += 1;
        }
        dir += 1;
    }
    rays
};

/// The first piece of `occ` that a king on `sq` meets, as a bit; 0 if none.
#[inline(always)]
fn first(sq: u32, dir: usize, occ: u32) -> u32 {
    let hit = RAY[dir][sq as usize] & occ;
    if hit == 0 {
        0
    } else if dir < 2 {
        hit.isolate_lowest_one()
    } else {
        1 << (31 - hit.leading_zeros())
    }
}

/// Empty squares of a king on `sq` up to the first piece.
#[inline(always)]
fn slide(sq: u32, dir: usize, occ: u32) -> u32 {
    let hit = first(sq, dir, occ);
    let ray = RAY[dir][sq as usize];
    if hit == 0 { ray } else { ray & !hit & !RAY[dir][hit.trailing_zeros() as usize] }
}

impl Pos {
    #[inline(always)]
    pub fn pieces(&self) -> u32 {
        (self.own | self.enemy).count_ones()
    }

    /// The same board seen by the other player, whose turn it is then.
    #[inline(always)]
    fn turned(own: u32, enemy: u32, kings: u32) -> Pos {
        Pos { own: enemy.reverse_bits(), enemy: own.reverse_bits(), kings: kings.reverse_bits() }
    }

    /// Possible in the sense of the paper, a side without pieces included.
    pub fn is_valid(&self) -> bool {
        self.own & self.enemy == 0
            && self.kings & !(self.own | self.enemy) == 0
            && self.own & !self.kings & LAST == 0
            && self.enemy & !self.kings & 0xF == 0
            && self.own.count_ones() <= 12
            && self.enemy.count_ones() <= 12
    }

    /// The enemy piece that a king on `sq` can jump in a direction, 0 if none.
    #[inline(always)]
    fn target(sq: u32, dir: usize, occ: u32, enemy: u32) -> u32 {
        let hit = first(sq, dir, occ) & enemy;
        if step(hit, dir) & !occ != 0 { hit } else { 0 }
    }

    #[inline(always)]
    pub fn has_capture(&self) -> bool {
        let occ = self.own | self.enemy;
        let men = self.own & !self.kings;
        for dir in 0..4 {
            if step(step(men, dir) & self.enemy, dir) & !occ != 0 {
                return true;
            }
        }
        let mut kings = self.own & self.kings;
        while kings != 0 {
            let sq = kings.trailing_zeros();
            kings &= kings - 1;
            for dir in 0..4 {
                if Pos::target(sq, dir, occ, self.enemy) != 0 {
                    return true;
                }
            }
        }
        false
    }

    /// Whether there is a move that is not a capture.
    #[inline(always)]
    pub fn has_quiet(&self) -> bool {
        let empty = !(self.own | self.enemy);
        let (men, kings) = (self.own & !self.kings, self.own & self.kings);
        (step(men, 0) | step(men, 1) | step(kings, 0) | step(kings, 1) | step(kings, 2) | step(kings, 3)) & empty != 0
    }

    /// Calls `f` with every position after a capture, until `f` returns true.
    /// A position can come more than once. Returns whether `f` stopped it.
    #[inline(always)]
    pub fn captures<F: FnMut(Pos) -> bool>(&self, f: &mut F) -> bool {
        let occ = self.own | self.enemy;
        let mut men = self.own & !self.kings;
        while men != 0 {
            let from = men.isolate_lowest_one();
            men ^= from;
            let run = Run { pos: self, from, occ: occ & !from };
            for dir in 0..4 {
                let over = step(from, dir) & self.enemy;
                let to = step(over, dir) & !occ;
                if to != 0 && run.man(to, over, f) {
                    return true;
                }
            }
        }
        let mut kings = self.own & self.kings;
        while kings != 0 {
            let from = kings.isolate_lowest_one();
            kings ^= from;
            let run = Run { pos: self, from, occ: occ & !from };
            if run.king(from.trailing_zeros(), 0, f) == Some(true) {
                return true;
            }
        }
        false
    }

    /// Calls `f` with every position after a move that is not a capture, until `f` returns true.
    #[inline(always)]
    pub fn quiets<F: FnMut(Pos) -> bool>(&self, f: &mut F) -> bool {
        let occ = self.own | self.enemy;
        let men = self.own & !self.kings;
        for dir in 0..2 {
            let mut to = step(men, dir) & !occ;
            while to != 0 {
                let bit = to.isolate_lowest_one();
                to ^= bit;
                let from = step(bit, dir + 2);
                if f(Pos::turned(self.own ^ from ^ bit, self.enemy, self.kings | bit & LAST)) {
                    return true;
                }
            }
        }
        let mut kings = self.own & self.kings;
        while kings != 0 {
            let from = kings.isolate_lowest_one();
            kings ^= from;
            for dir in 0..4 {
                let mut to = slide(from.trailing_zeros(), dir, occ);
                while to != 0 {
                    let bit = to.isolate_lowest_one();
                    to ^= bit;
                    if f(Pos::turned(self.own ^ from ^ bit, self.enemy, self.kings ^ from ^ bit)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// The position after a move without a capture that is drawn; `None` if there is none. All moves have the same chance, except
    /// that with `men` above 0 it is a man's move with this chance wherever men and kings can move.
    #[inline(always)]
    pub fn some_quiet(&self, random: &mut Random, men: f64) -> Option<Pos> {
        let occ = self.own | self.enemy;
        let own_men = self.own & !self.kings;
        let up = [step(own_men, 0) & !occ, step(own_men, 1) & !occ];
        let by_men = up[0].count_ones() + up[1].count_ones();
        let (mut lines, mut by_kings) = ([(0, 0); 12], 0);
        let mut kings = self.own & self.kings;
        let mut n = 0;
        while kings != 0 {
            let sq = kings.trailing_zeros();
            kings &= kings - 1;
            let to = (0..4).fold(0, |to, dir| to | slide(sq, dir, occ));
            lines[n] = (1 << sq, to);
            by_kings += to.count_ones();
            n += 1;
        }
        if by_men + by_kings == 0 {
            return None;
        }
        let mut i = if men > 0.0 && by_men > 0 && by_kings > 0 {
            if random.chance(men) { random.below(by_men as u64) as u32 } else { by_men + random.below(by_kings as u64) as u32 }
        } else {
            random.below((by_men + by_kings) as u64) as u32
        };
        for (dir, to) in up.into_iter().enumerate() {
            if i < to.count_ones() {
                let to = nth(to, i);
                return Some(Pos::turned(self.own ^ step(to, dir + 2) ^ to, self.enemy, self.kings | to & LAST));
            }
            i -= to.count_ones();
        }
        for (from, to) in lines {
            if i < to.count_ones() {
                let to = nth(to, i);
                return Some(Pos::turned(self.own ^ from ^ to, self.enemy, self.kings ^ from ^ to));
            }
            i -= to.count_ones();
        }
        unreachable!("fewer moves than counted")
    }

    /// The position after a capture that is drawn jump by jump; `None` if there is none. Every capture has a chance, not the same for all.
    pub fn some_capture(&self, random: &mut Random) -> Option<Pos> {
        let occ = self.own | self.enemy;
        let men = self.own & !self.kings;
        // All first jumps: those of men by direction and landing square, those of kings by direction and king.
        let by_men: [u32; 4] = core::array::from_fn(|dir| step(step(men, dir) & self.enemy, dir) & !occ);
        let mut by_kings = [0u32; 4];
        let mut kings = self.own & self.kings;
        while kings != 0 {
            let sq = kings.trailing_zeros();
            kings &= kings - 1;
            for (dir, by) in by_kings.iter_mut().enumerate() {
                *by |= ((Pos::target(sq, dir, occ, self.enemy) != 0) as u32) << sq;
            }
        }
        let count: u32 = by_men.iter().chain(&by_kings).map(|b| b.count_ones()).sum();
        if count == 0 {
            return None;
        }
        let mut i = random.below(count as u64) as u32;
        for (n, &set) in by_men.iter().chain(&by_kings).enumerate() {
            if i >= set.count_ones() {
                i -= set.count_ones();
                continue;
            }
            let (dir, one) = (n % 4, nth(set, i));
            if n < 4 {
                let over = step(one, dir ^ 2);
                let from = step(over, dir ^ 2);
                return Some(Run { pos: self, from, occ: occ & !from }.on(one, over, false, random));
            }
            let run = Run { pos: self, from: one, occ: occ & !one };
            let over = Pos::target(one.trailing_zeros(), dir, run.occ, self.enemy);
            return Some(run.land(over, dir, 0, random));
        }
        unreachable!("fewer captures than counted")
    }

    /// The positions after all legal moves, each once, sorted.
    pub fn successors(&self) -> Vec<Pos> {
        let mut list = Vec::new();
        let mut keep = |q| {
            list.push(q);
            false
        };
        if self.has_capture() {
            self.captures(&mut keep);
        } else {
            self.quiets(&mut keep);
        }
        list.sort_unstable();
        list.dedup();
        list
    }
}

/// Bit `i` of a set, counted from the lowest.
#[inline(always)]
fn nth(set: u32, i: u32) -> u32 {
    crate::class::spread(1 << i, set)
}

/// One capturing piece. Captured pieces stay on the board, the square it came from is empty.
struct Run<'a> {
    pos: &'a Pos,
    from: u32,
    occ: u32,
}

impl Run<'_> {
    #[inline(always)]
    fn end<F: FnMut(Pos) -> bool>(&self, at: u32, taken: u32, king: bool, f: &mut F) -> bool {
        let kings = self.pos.kings & !taken & !self.from | if king { at } else { 0 };
        f(Pos::turned(self.pos.own & !self.from | at, self.pos.enemy & !taken, kings))
    }

    /// The position after a drawn capture that has come to `at` and taken `taken`.
    fn on(&self, at: u32, taken: u32, king: bool, random: &mut Random) -> Pos {
        let king = king || at & LAST != 0;
        let free = self.pos.enemy & !taken;
        let over: [u32; 4] = core::array::from_fn(|dir| {
            if king {
                return Pos::target(at.trailing_zeros(), dir, self.occ, free);
            }
            let over = step(at, dir) & free;
            if step(over, dir) & !self.occ != 0 { over } else { 0 }
        });
        let ways = (0..4).fold(0, |ways, dir| ways | ((over[dir] != 0) as u32) << dir);
        if ways == 0 {
            let mut end = *self.pos;
            self.end(at, taken, king, &mut |q| {
                end = q;
                true
            });
            return end;
        }
        let dir = nth(ways, random.below(ways.count_ones() as u64) as u32).trailing_zeros() as usize;
        if king {
            self.land(over[dir], dir, taken, random)
        } else {
            self.on(step(over[dir], dir), taken | over[dir], false, random)
        }
    }

    /// The same for a king that is about to take the piece on `over`.
    fn land(&self, over: u32, dir: usize, taken: u32, random: &mut Random) -> Pos {
        let taken = taken | over;
        let free = self.pos.enemy & !taken;
        let landings = slide(over.trailing_zeros(), dir, self.occ);
        let (mut rest, mut goes_on) = (landings, 0);
        while rest != 0 {
            let sq = rest.trailing_zeros();
            rest &= rest - 1;
            goes_on |= ((0..4).any(|dir| Pos::target(sq, dir, self.occ, free) != 0) as u32) << sq;
        }
        let among = if goes_on != 0 { goes_on } else { landings };
        self.on(nth(among, random.below(among.count_ones() as u64) as u32), taken, true, random)
    }

    /// A man stands on `at` after it took `taken`.
    fn man<F: FnMut(Pos) -> bool>(&self, at: u32, taken: u32, f: &mut F) -> bool {
        if at & LAST != 0 {
            // A king now, which goes on as one if it can.
            return self.king(at.trailing_zeros(), taken, f).unwrap_or_else(|| self.end(at, taken, true, f));
        }
        let mut stopped = true;
        for dir in 0..4 {
            let over = step(at, dir) & self.pos.enemy & !taken;
            let to = step(over, dir) & !self.occ;
            if to != 0 {
                stopped = false;
                if self.man(to, taken | over, f) {
                    return true;
                }
            }
        }
        stopped && self.end(at, taken, false, f)
    }

    /// A king stands on `sq` after it took `taken`: all further jumps. `None` if there is none.
    fn king<F: FnMut(Pos) -> bool>(&self, sq: u32, taken: u32, f: &mut F) -> Option<bool> {
        let free = self.pos.enemy & !taken;
        let mut found = None;
        for dir in 0..4 {
            let over = Pos::target(sq, dir, self.occ, free);
            if over == 0 {
                continue;
            }
            found = Some(false);
            let taken = taken | over;
            let landings = slide(over.trailing_zeros(), dir, self.occ);
            // A landing square from which it goes on must be chosen if there is one.
            let (mut rest, mut goes_on) = (landings, false);
            while rest != 0 {
                let to = rest.trailing_zeros();
                rest &= rest - 1;
                match self.king(to, taken, f) {
                    Some(true) => return Some(true),
                    Some(false) => goes_on = true,
                    None => {}
                }
            }
            let mut rest = if goes_on { 0 } else { landings };
            while rest != 0 {
                let to = rest.isolate_lowest_one();
                rest ^= to;
                if self.end(to, taken, true, f) {
                    return Some(true);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::class::{Class, Drawer};

    #[test]
    fn eight_boards_at_once_give_what_each_gives() {
        let mut random = Random::new(4);
        for class in (2..=9).flat_map(Class::all).filter(|c| c.slot().is_some()).step_by(3) {
            let drawer = Drawer::new(&class);
            for _ in 0..40 {
                let mut boards = Boards::<1>::new();
                let p: [Pos; 8] = core::array::from_fn(|_| drawer.draw(&mut random).0);
                (0..8).for_each(|i| boards.set(i, &p[i]));
                let (captures, quiets) = boards.moves(0, class.x > 0);
                let found: [_; 8] = core::array::from_fn(|i| (boards.get(i), captures >> i & 1 != 0, quiets >> i & 1 != 0));
                assert_eq!(found, p.map(|p| (p, p.has_capture(), p.has_quiet())), "{class}");
            }
        }
    }

    #[test]
    fn drawn_moves_are_the_legal_ones() {
        let mut random = Random::new(5);
        for class in (2..=9).flat_map(Class::all).filter(|c| c.slot().is_some()).step_by(23) {
            let drawer = Drawer::new(&class);
            for i in 0..60 {
                let p = drawer.draw(&mut random).0;
                let legal = p.successors();
                let mut found: Vec<Pos> = (0..200 * legal.len())
                    .filter_map(|_| {
                        if p.has_capture() {
                            p.some_capture(&mut random)
                        } else {
                            p.some_quiet(&mut random, if i % 2 == 0 { 0.0 } else { 0.5 })
                        }
                    })
                    .collect();
                found.sort_unstable();
                found.dedup();
                assert_eq!(found, legal, "{p:?}");
            }
        }
    }

    fn lines(p: Pos, depth: u32) -> u64 {
        if depth == 0 { 1 } else { p.successors().into_iter().map(|q| lines(q, depth - 1)).sum() }
    }

    /// Published numbers of move sequences (moves to the same position counted once).
    #[test]
    fn move_counts_from_the_start() {
        for (depth, count) in [(1, 7), (2, 49), (3, 302), (4, 1469), (5, 7482), (6, 37986), (7, 190146), (8, 929899)] {
            assert_eq!(lines(START, depth), count, "depth {depth}");
        }
    }
}
