//! Classes with men only that are kept in parts.
//!
//! A cell is all positions with the same SET of men on the first row of each side and the same NUMBER of men on the second. A move
//! without a capture can only take a man away from the first row, or one from the second, so between cells there is a direction, and
//! a man on the first row can never be captured. A part is a file with some cells of one class; the values in it are written as in
//! the published files, see `table`.

use crate::class::{Class, spread};
use crate::rules::Pos;
use crate::table::Table;
use std::io;
use std::path::Path;

/// Cells of a class, empty ones included.
pub const CELLS: usize = 16 * 16 * 25;
/// A place without a start.
pub const NONE: u64 = u64::MAX;
const PART: u32 = 48;

/// What the two sides have on their first two rows. Each side as it sees itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct Cell {
    /// Men of the side to move: which squares of its first row, and how many on the second.
    pub own: (u32, u32),
    pub enemy: (u32, u32),
}

impl Cell {
    #[inline(always)]
    pub fn of(own: u32, enemy: u32) -> Cell {
        let enemy = enemy.reverse_bits();
        let side = |men: u32| (men & 15, (men >> 4 & 15).count_ones());
        Cell { own: side(own), enemy: side(enemy) }
    }

    #[inline(always)]
    pub fn code(self) -> usize {
        (((self.own.0 * 16 + self.enemy.0) * 5 + self.own.1) * 5 + self.enemy.1) as usize
    }

    pub fn from(code: usize) -> Cell {
        let code = code as u32;
        Cell { own: (code / 400, code / 5 % 5), enemy: (code / 25 % 16, code % 5) }
    }

    /// The cell of the same men when the other side is to move.
    pub fn turned(self) -> Cell {
        Cell { own: self.enemy, enemy: self.own }
    }

    /// Moves without a capture that lead to other cells until the first two rows are empty. Every such move makes it one less.
    pub fn depth(self) -> u32 {
        let side = |(set, second): (u32, u32)| 2 * set.count_ones() + second;
        side(self.own) + side(self.enemy)
    }

    /// The cells that a move of the men of `own` without a capture can lead to, before the turn.
    pub fn after(self) -> Vec<Cell> {
        let (set, second) = self.own;
        let first = (0..4).filter(|i| set >> i & 1 != 0 && second < 4).map(|i| (set ^ 1 << i, second + 1));
        let last = (second > 0).then(|| (set, second - 1));
        first.chain(last).map(|own| Cell { own, ..self }).collect()
    }
}

const fn choose(n: u64, k: u64) -> u64 {
    let (mut product, mut i) = (1, 0);
    while i < k {
        product = if n > i { product * (n - i) / (i + 1) } else { 0 };
        i += 1;
    }
    product
}

/// `C(n, k)` for the 16 squares in the middle.
static C: [[u64; 17]; 17] = {
    let mut c = [[0; 17]; 17];
    let mut n = 0;
    while n < 17 * 17 {
        c[n / 17][n % 17] = choose((n / 17) as u64, (n % 17) as u64);
        n += 1;
    }
    c
};

/// For a row with own men (low four bits) and enemy men: the number of this arrangement among those with as many of both.
static ROW: [u8; 256] = {
    let (mut number, mut seen) = ([0; 256], [[0; 5]; 5]);
    let mut i = 0;
    while i < 256 {
        if i & i >> 4 == 0 {
            let seen = &mut seen[((i & 15) as u32).count_ones() as usize][((i >> 4) as u32).count_ones() as usize];
            number[i] = *seen;
            *seen += 1;
        }
        i += 1;
    }
    number
};

/// The rank of a set of the 16 squares among those with as many.
static RANKS: [u16; 1 << 16] = {
    let (mut rank, mut seen) = ([0; 1 << 16], [0; 17]);
    let mut set = 0;
    while set < 1 << 16 {
        let k = (set as u32).count_ones() as usize;
        rank[set] = seen[k];
        seen[k] += 1;
        set += 1;
    }
    rank
};

/// Arrangements of so many own and enemy men on a row.
fn rows(own: u32, enemy: u32) -> u64 {
    if own + enemy > 4 { 0 } else { C[4][own as usize] * C[4 - own as usize][enemy as usize] }
}

/// The numbers of positions within their cells.
pub struct Cells {
    pub class: Class,
    /// For the numbers of men on the first two rows of both sides, and then on the sixth rows: what comes before, and the base of the
    /// second digit.
    starts: Vec<[(u64, u64); 25]>,
    sizes: Vec<u64>,
}

impl Cells {
    pub fn new(class: Class) -> Cells {
        let (mut starts, mut sizes) = (Vec::new(), Vec::new());
        for i in 0..625 {
            let [first, enemy_first, second, enemy_second] = [i / 125, i / 25 % 5, i / 5 % 5, i % 5];
            let mut sum = 0;
            starts.push(std::array::from_fn(|sixth| {
                let (sixth, enemy_sixth) = (sixth as u32 / 5, sixth as u32 % 5);
                let (own, enemy) = (first + second + sixth, enemy_first + enemy_second + enemy_sixth);
                let before = sum;
                let base = rows(sixth, enemy_second);
                if own <= class.w && enemy <= class.b && class.w - own + class.b - enemy <= 16 {
                    let (k, l) = ((class.w - own) as usize, (class.b - enemy) as usize);
                    sum += rows(second, enemy_sixth) * base * C[16][k] * C[16 - k][l];
                }
                (before, base)
            }));
            sizes.push(sum);
        }
        Cells { class, starts, sizes }
    }

    fn kind(cell: Cell) -> usize {
        let ((first, second), (enemy_first, enemy_second)) = (cell.own, cell.enemy);
        (((first.count_ones() * 5 + enemy_first.count_ones()) * 5 + second) * 5 + enemy_second) as usize
    }

    /// Positions of a cell.
    pub fn size(&self, cell: Cell) -> u64 {
        self.sizes[Cells::kind(cell)]
    }

    /// The cell of a position of this class and its number there.
    #[inline(always)]
    pub fn number(&self, own: u32, enemy: u32) -> (Cell, u64) {
        let cell = Cell::of(own, enemy);
        let sixth = (own >> 24 & 15).count_ones() * 5 + (enemy >> 4 & 15).count_ones();
        let (start, base) = self.starts[Cells::kind(cell)][sixth as usize];
        let row = |r: u32| ROW[((own >> (4 * r) & 15) | (enemy >> (4 * r) & 15) << 4) as usize] as u64;
        let (own, enemy) = (own >> 8 & 0xFFFF, enemy >> 8 & 0xFFFF);
        let (k, l) = (own.count_ones() as usize, enemy.count_ones() as usize);
        let n = (row(1) * base + row(6)) * C[16][k] + RANKS[own as usize] as u64;
        (cell, start + n * C[16 - k][l] + RANKS[gather(enemy, !own & 0xFFFF) as usize] as u64)
    }
}

/// The bits of `set` on the squares of `within`, moved together: the opposite of `spread`.
#[inline(always)]
pub fn gather(set: u32, within: u32) -> u32 {
    #[cfg(target_feature = "bmi2")]
    // SAFETY: the processor has it.
    return unsafe { core::arch::x86_64::_pext_u32(set, within) };
    #[cfg(not(target_feature = "bmi2"))]
    {
        let (mut set, mut out) = (set, 0);
        while set != 0 {
            let low = set.isolate_lowest_one();
            out |= 1 << (within & (low - 1)).count_ones();
            set ^= low;
        }
        out
    }
}

/// What a part says about itself, in front of its values.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Head {
    pub class: Class,
    /// Which part, and of how many.
    pub part: u32,
    pub parts: u32,
    /// How the class was divided and built: the same in all parts.
    pub largest: u64,
    pub plies: u8,
    pub border: u8,
    /// Codes of the cells, in the order of their numbers.
    pub cells: Vec<u16>,
}

const MAGIC: &[u8; 4] = b"MEN1";

impl Head {
    /// `7m0k.6m0k.012.eqm`
    pub fn name(class: &Class, part: usize) -> String {
        format!("{class}.{part:03}.eqm")
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend([self.class.w as u8, self.class.b as u8, self.plies, self.border]);
        bytes.extend([self.part, self.parts].map(u32::to_le_bytes).concat());
        bytes.extend(self.largest.to_le_bytes());
        bytes.extend((self.cells.len() as u64).to_le_bytes());
        bytes.extend(self.cells.iter().flat_map(|c| c.to_le_bytes()));
        bytes.resize(bytes.len().next_multiple_of(64), 0);
        bytes
    }

    /// The head, and where the values begin.
    pub fn read(bytes: &[u8]) -> Option<(Head, usize)> {
        let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().unwrap()));
        let long = |at: usize| Some(word(at)? as u64 | (word(at + 4)? as u64) << 32);
        let count = long(24)?;
        if &bytes[..4] != MAGIC || count > CELLS as u64 || bytes[4] > 12 || bytes[5] > 12 {
            return None;
        }
        let end = 32 + 2 * count as usize;
        let cells: Vec<u16> = bytes.get(32..end)?.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        let class = Class { w: bytes[4] as u32, x: 0, b: bytes[5] as u32, y: 0 };
        let head = Head { class, part: word(8)?, parts: word(12)?, largest: long(16)?, plies: bytes[6], border: bytes[7], cells };
        let good = head.part < head.parts && head.parts < 1 << 15 && head.cells.iter().all(|&c| (c as usize) < CELLS);
        good.then_some((head, end.next_multiple_of(64)))
    }
}

/// Where the cells of a part begin in it, and the number of its positions.
pub fn starts(cells: &Cells, list: &[u16]) -> (Vec<(u16, u64)>, u64) {
    let mut sum = 0;
    let starts = list.iter().map(|&code| {
        let start = sum;
        sum += cells.size(Cell::from(code as usize));
        (code, start)
    });
    (starts.collect(), sum)
}

/// A class of which the parts are read.
pub struct Split {
    pub cells: Cells,
    /// For each cell the part that has it, in the upper bits, and where it begins there.
    places: Vec<u64>,
    parts: Vec<Option<Table>>,
    about: Head,
}

impl Split {
    /// Adds the part at `path` to those of its class.
    pub fn add(to: &mut Option<Box<Split>>, path: &Path, bytes: &'static [u8]) -> io::Result<()> {
        let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {what}", path.display()));
        let (head, from) = Head::read(bytes).filter(|_| bytes.len() > 32).ok_or_else(|| bad("not a part of a class"))?;
        if path.file_name().is_none_or(|n| n.to_string_lossy() != Head::name(&head.class, head.part as usize)) {
            return Err(bad(&format!("holds part {} of {}", head.part, head.class)));
        }
        let split = to.get_or_insert_with(|| {
            let parts = (0..head.parts).map(|_| None).collect();
            Box::new(Split { cells: Cells::new(head.class), places: vec![NONE; CELLS], parts, about: head.clone() })
        });
        if (Head { part: 0, cells: vec![], ..head.clone() }) != (Head { part: 0, cells: vec![], ..split.about.clone() }) {
            return Err(bad("made in another way than the other parts: with other --largest, --plies or --border"));
        }
        if split.parts[head.part as usize].is_some() {
            return Err(bad("there twice"));
        }
        let (starts, count) = starts(&split.cells, &head.cells);
        for (code, start) in starts {
            let place = &mut split.places[code as usize];
            if *place != NONE {
                return Err(bad("has a cell that another part has, too"));
            }
            *place = (head.part as u64) << PART | start;
        }
        split.parts[head.part as usize] = Some(Table::part(path, &bytes[from..], count)?);
        Ok(())
    }

    /// The parts that are not there.
    pub fn missing(&self) -> Vec<usize> {
        (0..self.parts.len()).filter(|&i| self.parts[i].is_none()).collect()
    }

    /// An error if a part or a cell is missing.
    pub fn whole(&self) -> Result<(), String> {
        let (class, missing) = (self.cells.class, self.missing());
        if !missing.is_empty() {
            return Err(format!("{class}: {} of {} parts are missing: {missing:?}", missing.len(), self.parts.len()));
        }
        match (0..CELLS).find(|&c| self.places[c] == NONE && self.cells.size(Cell::from(c)) > 0) {
            Some(code) => Err(format!("{class}: no part has the cell {:?}", Cell::from(code))),
            None => Ok(()),
        }
    }

    pub fn has(&self, cell: Cell) -> bool {
        self.places[cell.code()] != NONE
    }

    pub fn about(&self) -> &Head {
        &self.about
    }

    pub fn parts(&self) -> impl Iterator<Item = &Table> {
        self.parts.iter().flatten()
    }

    /// Where the value of a position is. Stops the program if its part is not there: a guess would be worse.
    #[inline(always)]
    pub fn place(&self, p: &Pos) -> (&Table, u64) {
        let (cell, number) = self.cells.number(p.own, p.enemy);
        let place = self.places[cell.code()];
        if place == NONE {
            panic!("{}: the part with {cell:?} is missing", self.cells.class);
        }
        (self.parts[(place >> PART) as usize].as_ref().unwrap(), (place & ((1 << PART) - 1)) + number)
    }
}

/// All sets of `count` men on the 24 squares behind the first row with `second` of them on the second row, by the rows they have come.
pub fn behind(count: u32, second: u32) -> Vec<Vec<u32>> {
    let mut by_rows = vec![Vec::new(); 6 * count as usize + 1];
    if count < second {
        return by_rows;
    }
    let firsts = (0..16u32).filter(|s| s.count_ones() == second);
    let rest = count - second;
    for first in firsts {
        let mut set = (1u64 << rest) - 1;
        while set < 1 << 20 {
            let men = first << 4 | (set as u32) << 8;
            let rows: u32 = (1..7).map(|r| r * (men >> (4 * r) & 15).count_ones()).sum();
            by_rows[rows as usize].push(men);
            let low = set.isolate_lowest_one();
            let up = set + low;
            set = if set == 0 { 1 << 20 } else { (((up ^ set) >> 2) / low) | up };
        }
    }
    by_rows
}

/// A random position of a cell, for samples. `None` if the draw did not fit.
pub fn some(class: &Class, cell: Cell, random: &mut crate::random::Random) -> Option<Pos> {
    let side = |men: u32, (first, second): (u32, u32), random: &mut crate::random::Random| {
        let mut draw = |count: u32, within: u32| {
            let mut set = 0u32;
            while set.count_ones() < count {
                set |= spread(1 << random.below(within.count_ones() as u64), within);
            }
            set
        };
        let rest = men.checked_sub(first.count_ones() + second)?;
        Some(first | draw(second, 0xF0) | draw(rest, 0x0FFF_FF00))
    };
    let (own, enemy) = (side(class.w, cell.own, random)?, side(class.b, cell.enemy, random)?.reverse_bits());
    (own & enemy == 0).then_some(Pos { own, enemy, kings: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_position_has_its_own_number_in_its_cell() {
        for (w, b) in [(1, 1), (2, 1), (1, 3), (2, 2), (3, 2)] {
            let class = Class { w, x: 0, b, y: 0 };
            let (cells, parts) = (Cells::new(class), class.parts());
            let all: Vec<u16> = (0..CELLS as u16).collect();
            let (starts, count) = starts(&cells, &all);
            assert_eq!(count, parts[25], "{class}");
            let mut seen = vec![false; count as usize];
            for i in 0..count {
                let p = class.position(i, &parts);
                let (cell, number) = cells.number(p.own, p.enemy);
                assert!(number < cells.size(cell), "{p:?}");
                assert!(!std::mem::replace(&mut seen[(starts[cell.code()].1 + number) as usize], true), "{p:?}");
                assert_eq!(Cell::from(cell.code()), cell);
            }
        }
    }

    #[test]
    fn large_classes_have_as_many_positions_as_before() {
        for (w, b) in [(5, 5), (7, 6), (9, 9), (12, 12), (9, 2)] {
            let class = Class { w, x: 0, b, y: 0 };
            let cells = Cells::new(class);
            assert_eq!((0..CELLS).map(|c| cells.size(Cell::from(c))).sum::<u64>(), class.parts()[25], "{class}");
            let mut random = crate::random::Random::new(5);
            for code in (0..CELLS).step_by(7) {
                let cell = Cell::from(code);
                if let Some(p) = some(&class, cell, &mut random) {
                    let (found, number) = cells.number(p.own, p.enemy);
                    assert!(found == cell && number < cells.size(cell), "{p:?}");
                }
            }
        }
    }

    #[test]
    fn a_quiet_move_stays_or_leads_to_a_cell_that_is_named() {
        let class = Class { w: 4, x: 0, b: 4, y: 0 };
        let (parts, mut random) = (class.parts(), crate::random::Random::new(2));
        let mut left = 0;
        for _ in 0..20_000 {
            let p = class.position(random.below(parts[25]), &parts);
            let cell = Cell::of(p.own, p.enemy);
            p.quiets(&mut |q| {
                let to = Cell::of(q.own, q.enemy).turned();
                if to != cell {
                    assert!(cell.after().contains(&to) && to.depth() + 1 == cell.depth(), "{p:?} {q:?}");
                    left += 1;
                }
                false
            });
        }
        assert!(left > 1000);
    }
}
