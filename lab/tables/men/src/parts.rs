//! Classes that do not fit into memory: built part by part, see "Classes in parts" in README.md.
//!
//! A part has some cells (`stream::cells`) of both classes of a pair. Cells are put in an order in which every move goes back, and cut
//! into parts of about the same size, so that a move from a part leads to itself or to a part with a smaller number. Only the part that is being
//! built takes three bits for each position. What is behind it, in the same classes and in smaller ones, is asked in finished files.

use crate::dense::{Dense, Numbering};
use crate::pack;
use crate::pass::{Known, Pair, Pass, TOGETHER, Tally, Work, better, calm, index};
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use stream::cells::{self, CELLS, Cell, Cells, Head, NONE};
use stream::class::Class;
use stream::random::{Random, Weighted};
use stream::table::{INTERVALS, Table, values};
use stream::{Pos, Solved};

/// How a pair of classes is cut into parts. It follows from the numbers of men and `largest` alone.
pub struct Division {
    pub own: u32,
    pub enemy: u32,
    /// Positions of a part, both classes together. A single cell can have more: up to 3.4 billion.
    pub largest: u64,
    /// The cells of each part, as the first of the two classes has them.
    parts: Vec<Vec<u16>>,
    /// The part of each cell.
    of: Vec<Option<usize>>,
    pub sizes: Vec<u64>,
}

fn class(own: u32, enemy: u32) -> Class {
    Class { w: own, x: 0, b: enemy, y: 0 }
}

impl Division {
    pub fn new(own: u32, enemy: u32, largest: u64) -> Division {
        // 6v7 is 7v6: both names stand for the same files.
        let (own, enemy) = (own.max(enemy), own.min(enemy));
        let cells = Cells::new(class(own, enemy));
        // With as many men on both sides a cell and the turned one are in the same class. They are built together, and one stands for both.
        let single = own == enemy;
        let size = |code: usize| {
            let cell = Cell::from(code);
            cells.size(cell) * if single && cell == cell.turned() { 1 } else { 2 }
        };
        let mut list: Vec<usize> =
            (0..CELLS).filter(|&c| size(c) > 0 && (!single || c <= Cell::from(c).turned().code())).collect();
        // Cells with the same men on the first rows one after the other: then a session has more to do before it needs another one.
        list.sort_by_key(|&c| {
            let cell = Cell::from(c);
            let (own, enemy) = (cell.own.0, cell.enemy.0);
            (own.count_ones() + enemy.count_ones(), own, enemy, cell.depth(), c)
        });
        let (mut parts, mut sizes, mut of) = (Vec::<Vec<u16>>::new(), Vec::new(), vec![None; CELLS]);
        for code in list {
            if sizes.last().is_none_or(|&s| s + size(code) > largest) {
                parts.push(vec![]);
                sizes.push(0);
            }
            parts.last_mut().unwrap().push(code as u16);
            *sizes.last_mut().unwrap() += size(code);
            of[code] = Some(parts.len() - 1);
            if single {
                of[Cell::from(code).turned().code()] = of[code];
            }
        }
        Division { own, enemy, largest, parts, of, sizes }
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// The parts that one move from this part can lead to, without itself. All have smaller numbers.
    pub fn needs(&self, part: usize) -> Vec<usize> {
        let cells = self.parts[part].iter().map(|&c| Cell::from(c as usize));
        let after = cells.flat_map(|c| c.after().into_iter().chain(c.turned().after().into_iter().map(Cell::turned)));
        let found: BTreeSet<usize> = after.filter_map(|c| self.of[c.code()]).filter(|&i| i != part).collect();
        found.into_iter().collect()
    }

    /// The cells of a part in each class of the pair.
    fn lists(&self, part: usize) -> Vec<Vec<u16>> {
        let cells = self.parts[part].clone();
        let mut turned: Vec<u16> = cells.iter().map(|&c| Cell::from(c as usize).turned().code() as u16).collect();
        if self.own != self.enemy {
            return vec![cells, turned];
        }
        turned.extend(cells);
        turned.sort_unstable();
        turned.dedup();
        vec![turned]
    }

    fn classes(&self) -> Vec<Class> {
        let (one, other) = (class(self.own, self.enemy), class(self.enemy, self.own));
        if one == other { vec![one] } else { vec![one, other] }
    }

    /// The files of a part in a folder.
    pub fn files(&self, part: usize, folder: &Path) -> Vec<PathBuf> {
        self.classes().iter().map(|c| folder.join(Head::name(c, part))).collect()
    }

    /// An error unless the parts that the moves of this part lead to are all there.
    pub fn ready(&self, part: usize, ours: Option<&Solved>) -> Result<(), String> {
        self.there(part, &self.needs(part), ours)
    }

    /// An error unless these parts, which are needed for `part`, are all there.
    pub fn there(&self, part: usize, needed: &[usize], ours: Option<&Solved>) -> Result<(), String> {
        let there = |need: usize| {
            self.classes().iter().zip(self.lists(need)).all(|(class, list)| {
                let split = ours.and_then(|o| o.split(class));
                split.is_some_and(|s| list.iter().all(|&c| s.has(Cell::from(c as usize))))
            })
        };
        let missing: Vec<usize> = needed.iter().copied().filter(|&need| !there(need)).collect();
        if missing.is_empty() {
            return Ok(());
        }
        Err(format!("{}v{}: part {part} needs the files of the parts {missing:?}", self.own, self.enemy))
    }

    /// An error if there are parts of this pair that were cut or built in another way.
    pub fn agrees(&self, known: &Known) -> Result<(), String> {
        for split in self.classes().iter().filter_map(|c| known.ours.as_ref()?.split(c)) {
            let head = split.about();
            if (head.largest, head.parts as usize, head.plies, head.border as u32)
                != (self.largest, self.len(), known.plies, known.border)
            {
                return Err(format!(
                    "{}: the parts that are there have --largest {}, --plies {} and --border {}",
                    head.class,
                    head.largest as f64 / 1e6,
                    head.plies,
                    head.border
                ));
            }
        }
        Ok(())
    }

    /// An error if a part of this pair that is there was cut off, see `Table::check`.
    pub fn undamaged(&self, known: &Known) -> Result<(), String> {
        let mut splits = self.classes().into_iter().filter_map(|c| known.ours.as_ref()?.split(&c));
        splits.try_for_each(|s| s.parts().try_for_each(Table::check))
    }

    /// Random positions of a part without a capture and with a move, until `count` were drawn, captures included.
    pub fn draw(&self, part: usize, count: usize, random: &mut Random, mut f: impl FnMut(&Pos)) {
        for (class, list) in self.classes().iter().zip(self.lists(part)) {
            let cells = Cells::new(*class);
            let which = Weighted::new(&list.iter().map(|&c| cells.size(Cell::from(c as usize)) as f64).collect::<Vec<f64>>());
            let mut left = count / self.classes().len();
            while left > 0 {
                let cell = Cell::from(list[which.draw(random)] as usize);
                // Men on the same square: drawn again in the same cell, or small cells would come too often.
                let p = loop {
                    if let Some(p) = cells::some(class, cell, random) {
                        break p;
                    }
                };
                left -= 1;
                if !p.has_capture() && p.has_quiet() {
                    f(&p);
                }
            }
        }
    }
}

/// The numbers of the positions of a part, in one of its classes.
pub struct Numbers {
    cells: Cells,
    list: Vec<u16>,
    starts: Vec<u64>,
    count: u64,
}

impl Numbers {
    fn new(class: Class, list: Vec<u16>) -> Numbers {
        let cells = Cells::new(class);
        let (begin, count) = cells::starts(&cells, &list);
        let mut starts = vec![NONE; CELLS];
        begin.into_iter().for_each(|(code, start)| starts[code as usize] = start);
        Numbers { cells, list, starts, count }
    }

    /// The number of a position, `None` if it is in another part.
    #[inline(always)]
    pub fn of(&self, own: u32, enemy: u32) -> Option<u64> {
        let (cell, number) = self.cells.number(own, enemy);
        let start = self.starts[cell.code()];
        (start != NONE).then(|| start + number)
    }
}

impl Numbering for Numbers {
    fn class(&self) -> Class {
        self.cells.class
    }

    fn count(&self) -> u64 {
        self.count
    }
}

/// A part that is being built.
pub struct Part<'a> {
    pub known: &'a Known,
    pub division: &'a Division,
    pub part: usize,
    /// 1, or only one of so many sets of own men and nothing kept: a measurement of the time.
    pub every: usize,
}

/// Men behind the first row by the rows they have come, see `cells::behind`.
type Sets = Arc<Vec<Vec<u32>>>;

/// The values of a part in each class of the pair, and their counts.
pub struct Done {
    pub tables: Vec<Dense<Numbers>>,
    pub tallies: Vec<Tally>,
    /// Seconds of all threads with positions, without the lists of sets.
    pub busy: f64,
}

impl Part<'_> {
    /// Fills the tables from the most advanced positions to the least. `None` if it was not done `until` then.
    pub fn run(&self, threads: usize, until: Option<Instant>, open: f64) -> Option<Done> {
        let numbers =
            self.division.classes().into_iter().zip(self.division.lists(self.part)).map(|(c, list)| Numbers::new(c, list));
        let tables: Vec<Dense<Numbers>> =
            numbers.map(|n| if self.every == 1 { Dense::with(n) } else { Dense::invented(n, open) }).collect();
        let mut tallies = vec![[0; 6]; tables.len()];
        let busy = Mutex::new(0.0);
        let mut skip = self.every / 2;
        let last = tables.len() - 1;
        let mut kept: HashMap<(u32, u32), Sets> = HashMap::new();
        // For each cell the men of both sides, as each sees itself.
        let men: Vec<Vec<(Cell, Sets, Sets)>> = tables
            .iter()
            .map(|t| {
                let class = t.numbers.cells.class;
                let mut sets = |men: u32, (first, second): (u32, u32)| {
                    let key = (men - first.count_ones(), second);
                    kept.entry(key).or_insert_with(|| Arc::new(cells::behind(key.0, key.1))).clone()
                };
                let cells = t.numbers.list.iter().map(|&c| Cell::from(c as usize));
                cells.map(|c| (c, sets(class.w, c.own), sets(class.b, c.enemy))).collect()
            })
            .collect();
        let none = Pair { tables: vec![] };
        let pass = Pass { known: self.known, pair: &none, every: self.every };
        let piece = if self.every == 1 { 16 } else { 1 };
        for level in (0..=6 * (self.division.own + self.division.enemy) as usize).rev() {
            for side in 0..tables.len() {
                let (table, next_table) = (&tables[side], &tables[last - side]);
                // Own men, which cell, rows of the enemy.
                let mut work: Vec<(u32, u32, u32)> = Vec::new();
                for (i, (cell, own, enemy)) in men[side].iter().enumerate() {
                    for (rows, sets) in own.iter().enumerate().filter(|(rows, _)| *rows <= level) {
                        if enemy.get(level - rows).is_some_and(|e| !e.is_empty()) {
                            work.extend(sets.iter().map(|&set| (set | cell.own.0, i as u32, (level - rows) as u32)));
                        }
                    }
                }
                // One in `every` of all sets, however few a level has.
                let (first, count) = (skip, work.len());
                skip = if count > first { (self.every - (count - first) % self.every) % self.every } else { first - count };
                let work: Vec<_> = work.into_iter().skip(first).step_by(self.every).collect();
                let next = AtomicUsize::new(0);
                let sum = Mutex::new(&mut tallies[side]);
                std::thread::scope(|scope| {
                    for _ in 0..threads.min(work.len()) {
                        scope.spawn(|| {
                            let (mut tally, mut desk, begun) = (Tally::default(), Desk::new(), Instant::now());
                            loop {
                                let at = next.fetch_add(piece, Relaxed);
                                let Some(work) = work.get(at..work.len().min(at + piece)).filter(|w| !w.is_empty()) else {
                                    break;
                                };
                                for &(own, cell, rows) in work {
                                    let (cell, _, enemies) = &men[side][cell as usize];
                                    let enemies = &enemies[rows as usize];
                                    self.row(&pass, (own, cell.enemy.0), enemies, [table, next_table], &mut desk, &mut tally);
                                }
                            }
                            *busy.lock().unwrap() += begun.elapsed().as_secs_f64();
                            sum.lock().unwrap().iter_mut().zip(tally).for_each(|(sum, n)| *sum += n);
                        });
                    }
                });
            }
            if until.is_some_and(|until| Instant::now() > until) {
                return None;
            }
        }
        Some(Done { tables, tallies, busy: busy.into_inner().unwrap() })
    }

    /// All positions with these own men, these enemy men on their first row, and one of these sets behind it.
    fn row<'a>(
        &'a self,
        pass: &Pass,
        (own, first): (u32, u32),
        enemies: &[u32],
        [table, next_table]: [&Dense<Numbers>; 2],
        desk: &mut Desk<'a>,
        tally: &mut Tally,
    ) {
        let Desk { list, works, asked, found } = desk;
        list.clear();
        let (groups, rest) = enemies.as_chunks::<8>();
        for group in groups {
            let group = group.map(|e| e | first);
            let good = calm(own, &group);
            list.extend((0..8).filter(|&i| good[i]).map(|i| group[i].reverse_bits()));
        }
        list.extend(rest.iter().map(|e| e | first).filter(|&e| calm(own, &[e])[0]).map(|e| e.reverse_bits()));
        for enemies in list.chunks(TOGETHER) {
            asked.clear();
            for (&enemy, work) in enemies.iter().zip(works.iter_mut()) {
                let (begin, mut stuck) = (asked.len(), false);
                pass.prepare(Pos { own, enemy, kings: 0 }, next_table, work, |q| {
                    let number = next_table.numbers.of(q.own, q.enemy);
                    if number.is_none() {
                        // Without a move it is lost, and its place in the file says nothing.
                        if q.has_quiet() {
                            asked.push(self.known.place(q).unwrap_or_else(|| panic!("{q:?}: no file has its class")));
                        } else {
                            stuck = true;
                        }
                    }
                    number
                });
                (work.outside, work.stuck) = (begin..asked.len(), stuck);
            }
            found.resize(asked.len(), 0);
            values(asked, found);
            for work in &works[..enemies.len()] {
                let p = work.p;
                let first = if work.stuck { (2, 2) } else { (0, 0) };
                let outside = found[work.outside.clone()].iter().fold(first, |best, &v| better(best, INTERVALS[v as usize]));
                let value = index(pass.finish(work, next_table, outside));
                let number = table.numbers.of(p.own, p.enemy).expect("a position of this part");
                table.set(number, if self.every == 1 { value + 1 } else { 0 });
                tally[value as usize] += 1;
            }
        }
    }
}

/// Room of a thread.
struct Desk<'a> {
    list: Vec<u32>,
    works: Vec<Work>,
    /// Lookups in finished parts, and what they found.
    asked: Vec<(&'a Table, u64)>,
    found: Vec<u8>,
}

impl Desk<'_> {
    fn new() -> Self {
        Desk { list: vec![], works: std::iter::repeat_with(Work::empty).take(TOGETHER).collect(), asked: vec![], found: vec![] }
    }
}

impl Done {
    /// Writes the files of a part and returns their sizes.
    pub fn write(&self, known: &Known, division: &Division, part: usize, folder: &Path, threads: usize) -> io::Result<Vec<u64>> {
        let files = division.files(part, folder);
        let write = |(table, path): (&Dense<Numbers>, &PathBuf)| {
            let head = Head {
                class: table.numbers.cells.class,
                part: part as u32,
                parts: division.len() as u32,
                largest: division.largest,
                plies: known.plies,
                border: known.border as u8,
                cells: table.numbers.list.clone(),
            };
            pack::write_after(path, &head.bytes(), table, threads)
        };
        self.tables.iter().zip(&files).map(write).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_in_an_order_that_moves_follow() {
        for (own, enemy) in [(7, 6), (7, 7), (9, 9)] {
            let division = Division::new(own, enemy, 2_000_000_000);
            let sides = if own == enemy { 1 } else { 2 };
            assert_eq!(division.sizes.iter().sum::<u64>(), sides * class(own, enemy).parts()[25]);
            // A part is larger than asked for only if it is a single cell.
            assert!((0..division.len()).all(|i| division.sizes[i] <= division.largest || division.parts[i].len() == 1));
            assert!(division.sizes.iter().all(|&s| s < 3_500_000_000));
            for part in 0..division.len() {
                let needs = division.needs(part);
                assert!(needs.iter().all(|&need| need < part) && needs.is_empty() == (part == 0), "{part}: {needs:?}");
            }
            let other = Division::new(enemy, own, 2_000_000_000);
            assert!(other.parts == division.parts && other.files(1, Path::new("")) == division.files(1, Path::new("")));
        }
    }
}
