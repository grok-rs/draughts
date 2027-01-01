//! One pass over a class with men only, from the most advanced positions to the least.
//!
//! Without kings every move goes forward. The level of a position is the sum of the rows that all its men have come, and a move
//! without a capture leads to the level above, in the class with the sides exchanged. So both classes are done level by level, and
//! each value is final when it is written. A capture leads to fewer pieces: finished files. A man that becomes a king leaves
//! the men: with at most `border` pieces the published tables know the position, with more it is searched `plies` moves deep.

use crate::dense::{Dense, Numbering};
use crate::stand::Stand;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use stream::rules::step;
use stream::table::{INTERVALS, Table};
use stream::{Interval, Pos, Solved, UNKNOWN};

/// What answers for positions outside the class that is being built.
pub struct Known {
    /// The published tables, asked with at most `border` pieces.
    pub below: Solved,
    /// Our files, for men only and more pieces than that.
    pub ours: Option<Solved>,
    pub border: u32,
    /// Moves without a capture that are searched after a man became a king.
    pub plies: u8,
    /// Invented values in place of our files, for measuring the time of a class whose smaller ones are not there.
    pub stand: Option<Stand>,
}

impl Known {
    /// Where our files have a position with men only, a move and no capture.
    #[inline(always)]
    pub fn place(&self, p: &Pos) -> Option<(&Table, u64)> {
        match &self.stand {
            Some(stand) => Some(stand.place(p)),
            None => self.ours.as_ref()?.place(p),
        }
    }
}

/// Counts of a pass: positions with a move and no capture, by the number of their interval.
pub type Tally = [u64; 6];

/// How far a pass has come: levels that are done, and the counts of each table.
pub struct Progress {
    pub levels: usize,
    pub tallies: Vec<Tally>,
}

impl Progress {
    pub fn new(pair: &Pair) -> Progress {
        Progress { levels: 0, tallies: vec![[0; 6]; pair.tables.len()] }
    }

    /// Writes the pass down, so that another session can go on.
    pub fn save(&self, known: &Known, pair: &Pair, path: &Path) -> io::Result<()> {
        let draft = path.with_extension("part");
        let mut out = io::BufWriter::with_capacity(1 << 20, File::create(&draft)?);
        let head =
            Progress::head(known, pair).into_iter().chain([self.levels as u64]).chain(self.tallies.iter().flatten().copied());
        out.write_all(&head.flat_map(u64::to_le_bytes).collect::<Vec<u8>>())?;
        pair.tables.iter().try_for_each(|t| t.save(&mut out))?;
        out.into_inner()?.sync_all()?;
        std::fs::rename(&draft, path)
    }

    /// What a pass must have in common with the one that it goes on with.
    fn head(known: &Known, pair: &Pair) -> [u64; 4] {
        let class = pair.tables[0].numbers.class;
        [known.plies as u64, known.border as u64, class.w as u64, class.b as u64]
    }

    pub fn load(known: &Known, pair: &mut Pair, path: &Path) -> io::Result<Progress> {
        let mut from = io::BufReader::with_capacity(1 << 20, File::open(path)?);
        let mut word = || {
            let mut bytes = [0; 8];
            from.read_exact(&mut bytes).map(|()| u64::from_le_bytes(bytes))
        };
        if [word()?, word()?, word()?, word()?] != Progress::head(known, pair) {
            return Err(io::Error::other(format!(
                "{}: a pass of another class or with other --plies or --border",
                path.display()
            )));
        }
        let mut progress = Progress { levels: word()? as usize, ..Progress::new(pair) };
        for n in progress.tallies.iter_mut().flatten() {
            *n = word()?;
        }
        pair.tables.iter_mut().try_for_each(|t| t.load(&mut from))?;
        Ok(progress)
    }
}

/// Two classes that lead to each other; one if the sides are equal.
pub struct Pair {
    pub tables: Vec<Dense>,
}

impl Pair {
    pub fn new(own: u32, enemy: u32) -> Pair {
        let mut tables = vec![Dense::new(own, enemy)];
        if own != enemy {
            tables.push(Dense::new(enemy, own));
        }
        Pair { tables }
    }

    /// For measuring the time.
    pub fn pretended(own: u32, enemy: u32) -> Pair {
        let classes = if own == enemy { vec![(own, enemy)] } else { vec![(own, enemy), (enemy, own)] };
        Pair { tables: classes.into_iter().map(|(own, enemy)| Dense::pretended(own, enemy)).collect() }
    }

    /// The table with so many men for the side to move, if a position with these men belongs here.
    #[inline(always)]
    pub fn table(&self, own: u32, enemy: u32) -> Option<&Dense> {
        self.tables.iter().find(|t| t.numbers.class.w == own && t.numbers.class.b == enemy)
    }
}

/// The number of an interval in the files.
#[inline(always)]
pub fn index((low, high): Interval) -> u8 {
    // (0,0) (0,1) (0,2) (1,1) (1,2) (2,2)
    [0, 1, 2, 255, 3, 4, 255, 255, 5][(low * 3 + high) as usize]
}

/// The better of what is known and what a move to a position with this value gives.
#[inline(always)]
pub(crate) fn better(best: Interval, (low, high): Interval) -> Interval {
    (best.0.max(2 - high), best.1.max(2 - low))
}

/// When the rest of a position's moves no longer matters to the one who asked: both bounds only rise, so as soon as the upper one
/// has come to `high` and the lower one to `low`, the move that led here is no better than what the other side has already.
#[derive(Clone, Copy)]
pub struct Cut {
    high: u8,
    low: u8,
}

impl Cut {
    /// Everything matters.
    pub const NONE: Cut = Cut { high: 3, low: 3 };

    #[inline(always)]
    fn done(self, (low, high): Interval) -> bool {
        low == 2 || low >= self.low && high >= self.high
    }

    /// For the positions after the next move, when this much is known. A bound that has come far enough here need not rise there.
    #[inline(always)]
    fn below(self, (low, high): Interval) -> Cut {
        Cut { high: if low >= self.low { 0 } else { 2 - low }, low: if high >= self.high { 0 } else { 2 - high } }
    }
}

/// All sets of so many men on the 28 squares where a man can stand, by the rows they have come.
fn sets(men: u32) -> Vec<Vec<u32>> {
    let mut by_rows = vec![Vec::new(); 6 * men as usize + 1];
    let mut set = (1u64 << men) - 1;
    while set < 1 << 28 {
        let rows: u32 = (1..7).map(|r| r * (set as u32 >> (4 * r) & 15).count_ones()).sum();
        by_rows[rows as usize].push(set as u32);
        let low = set.isolate_lowest_one();
        let up = set + low;
        set = (((up ^ set) >> 2) / low) | up;
    }
    by_rows
}

/// For some sets of enemy men, as the enemy sees them: whether the board is possible and the side to move has a move but no capture.
#[inline(always)]
pub(crate) fn calm<const N: usize>(own: u32, enemies: &[u32; N]) -> [bool; N] {
    std::array::from_fn(|i| {
        let enemy = enemies[i].reverse_bits();
        let empty = !(own | enemy);
        let captures = (0..4).fold(0, |found, dir| found | step(step(own, dir) & enemy, dir) & empty);
        (own & enemy == 0) & (captures == 0) & ((step(own, 0) | step(own, 1)) & empty != 0)
    })
}

pub struct Pass<'a> {
    pub known: &'a Known,
    pub pair: &'a Pair,
    /// 1, or only one of so many sets of own men and nothing written: a measurement of the time.
    pub every: usize,
}

/// A position with its moves sorted by what they cost: values that are in the table, captures to play out, new kings.
pub(crate) struct Work {
    pub p: Pos,
    ready: [u64; 24],
    readies: usize,
    others: [Pos; 24],
    captures: usize,
    kings: usize,
    /// Moves that leave the part that is being built: which of the lookups in finished parts are theirs.
    pub outside: std::ops::Range<usize>,
    /// Whether one of those leaves the other side without a move.
    pub stuck: bool,
}

impl Work {
    pub fn empty() -> Work {
        Work { p: NOBODY, ready: [0; 24], readies: 0, others: [NOBODY; 24], captures: 0, kings: 0, outside: 0..0, stuck: false }
    }
}

const NOBODY: Pos = Pos { own: 0, enemy: 0, kings: 0 };
/// Positions whose moves are looked up together, so that memory answers while the next are prepared.
pub(crate) const TOGETHER: usize = 16;

impl Pass<'_> {
    /// The value of any position, or something that leads the caller to the same result: see `Cut`.
    pub fn value(&self, p: &Pos, plies: u8, cut: Cut) -> Interval {
        if p.own == 0 {
            return (0, 0);
        }
        if p.enemy == 0 {
            return (2, 2);
        }
        let plies = if p.kings == 0 { self.known.plies } else { plies };
        if p.has_capture() {
            return self.best(p, true, plies, cut);
        }
        if !p.has_quiet() {
            return (0, 0);
        }
        let (own, enemy) = (p.own.count_ones(), p.enemy.count_ones());
        if own + enemy <= self.known.border && own <= 6 && enemy <= 6 {
            return self.known.below.stored(p);
        }
        if p.kings == 0 {
            if let Some(table) = self.pair.table(own, enemy) {
                let value = table.at(p);
                debug_assert!(value != 0, "asked before it was known: {p:?}");
                return INTERVALS[value as usize - 1];
            }
            return self.known.place(p).map_or(UNKNOWN, |(table, number)| INTERVALS[table.value(number) as usize]);
        }
        if plies == 0 { UNKNOWN } else { self.best(p, false, plies - 1, cut) }
    }

    fn best(&self, p: &Pos, capture: bool, plies: u8, cut: Cut) -> Interval {
        let mut best = (0, 0);
        let mut one = |q: Pos| {
            best = better(best, self.value(&q, plies, cut.below(best)));
            cut.done(best)
        };
        if capture {
            p.captures(&mut one)
        } else {
            p.quiets(&mut one)
        };
        best
    }

    /// The value of a position without a capture from the values after its moves: what its file must say.
    pub fn follows(&self, p: &Pos) -> Interval {
        self.best(p, false, self.known.plies, Cut::NONE)
    }

    /// Sorts the moves of a position. `place` has the number of the position after one, or notes where else its value is.
    #[inline(always)]
    pub(crate) fn prepare<N: Numbering>(
        &self,
        p: Pos,
        table: &Dense<N>,
        work: &mut Work,
        mut place: impl FnMut(&Pos) -> Option<u64>,
    ) {
        (work.p, work.readies, work.captures, work.kings) = (p, 0, 0, 0);
        p.quiets(&mut |q| {
            if q.kings != 0 {
                work.kings += 1;
                work.others[24 - work.kings] = q;
            } else if q.has_capture() {
                work.others[work.captures] = q;
                work.captures += 1;
            } else if let Some(number) = place(&q) {
                table.fetch(number);
                work.ready[work.readies] = number;
                work.readies += 1;
            }
            false
        });
    }

    /// The value of a position, given the best of the moves that are not in `table`.
    #[inline(always)]
    pub(crate) fn finish<N: Numbering>(&self, work: &Work, table: &Dense<N>, mut best: Interval) -> Interval {
        for &number in &work.ready[..work.readies] {
            // 0 is a position without a move, which is lost.
            best = better(best, INTERVALS[(table.get(number) as usize).saturating_sub(1)]);
        }
        for q in work.others[..work.captures].iter().chain(&work.others[24 - work.kings..]) {
            if best.0 == 2 {
                return best;
            }
            best = better(best, self.value(q, self.known.plies, Cut::NONE.below(best)));
        }
        best
    }

    /// Fills the tables of the pair from `progress` on, at least one level. Stops before a level that would not be done `until` then,
    /// at the pace of the level before it: the largest has 6% of a class. Returns whether all is done.
    pub fn run(&self, progress: &mut Progress, threads: usize, until: Option<Instant>) -> bool {
        let tables = &self.pair.tables;
        let sets: Vec<Vec<Vec<u32>>> = tables.iter().map(|t| sets(t.numbers.class.w)).collect();
        let last = tables.len() - 1;
        let top = sets[0].len() + sets[last].len() - 1;
        let begun = Instant::now();
        // Rows that a thread takes at once. A measurement has few on a level, and with 16 of them half of the threads would wait.
        let piece = if self.every == 1 { 16 } else { 1 };
        // Seconds for a pair of sets on the last level.
        let mut pace = None;
        while progress.levels < top {
            let level = top - 1 - progress.levels;
            let rows = (0..sets[0].len()).filter(|&rows| level >= rows && level - rows < sets[last].len());
            let pairs: f64 = rows.map(|rows| sets[0][rows].len() as f64 * sets[last][level - rows].len() as f64).sum();
            if let (Some(until), Some(pace)) = (until, pace)
                && Instant::now() + Duration::from_secs_f64(1.1 * pace * pairs) > until
            {
                return false;
            }
            let level_begun = Instant::now();
            for side in 0..tables.len() {
                // The other side's men are listed as that side sees them.
                let (own_sets, enemy_sets) = (&sets[side], &sets[last - side]);
                let (table, next_table) = (&tables[side], &tables[last - side]);
                let work: Vec<(u32, usize)> = (0..own_sets.len())
                    .filter(|&rows| level >= rows && level - rows < enemy_sets.len())
                    .flat_map(|rows| own_sets[rows].iter().map(move |&own| (own, level - rows)))
                    .skip(level * 7 % self.every)
                    .step_by(self.every)
                    .collect();
                let next = AtomicUsize::new(0);
                let sum = Mutex::new(&mut progress.tallies[side]);
                std::thread::scope(|scope| {
                    for _ in 0..threads {
                        scope.spawn(|| {
                            let (mut tally, mut desk) = (Tally::default(), Desk::new());
                            loop {
                                let at = next.fetch_add(piece, Relaxed);
                                let Some(work) = work.get(at..work.len().min(at + piece)).filter(|w| !w.is_empty()) else {
                                    break;
                                };
                                for &(own, rows) in work {
                                    self.row(own, &enemy_sets[rows], table, next_table, &mut desk, &mut tally);
                                }
                            }
                            sum.lock().unwrap().iter_mut().zip(tally).for_each(|(sum, n)| *sum += n);
                        });
                    }
                });
            }
            progress.levels += 1;
            // The first and the last levels of five men and more are empty.
            if pairs > 0.0 {
                pace = Some(level_begun.elapsed().as_secs_f64() / pairs);
            }
            if self.every == 1 && begun.elapsed().as_secs() > 60 && progress.levels.is_multiple_of(4) {
                let done: u64 = progress.tallies.iter().flatten().sum();
                eprintln!(
                    "  level {} of {top}, {:.0} million positions without a capture, {:.0} s",
                    progress.levels,
                    done as f64 / 1e6,
                    begun.elapsed().as_secs_f64()
                );
            }
        }
        true
    }

    /// All positions with these own men and one of these sets of enemy men.
    fn row(&self, own: u32, enemies: &[u32], table: &Dense, next_table: &Dense, desk: &mut Desk, tally: &mut Tally) {
        let Desk { list, works } = desk;
        list.clear();
        // Eight at once, which the processor does side by side.
        let (groups, rest) = enemies.as_chunks::<8>();
        for group in groups {
            let good = calm(own, group);
            list.extend((0..8).filter(|&i| good[i]).map(|i| group[i].reverse_bits()));
        }
        list.extend(rest.iter().filter(|&&e| calm(own, &[e])[0]).map(|e| e.reverse_bits()));
        for enemies in list.chunks(TOGETHER) {
            for (&enemy, work) in enemies.iter().zip(works.iter_mut()) {
                self.prepare(Pos { own, enemy, kings: 0 }, next_table, work, |q| Some(next_table.numbers.of(q.own, q.enemy)));
            }
            for work in &works[..enemies.len()] {
                let value = index(self.finish(work, next_table, (0, 0)));
                table.set(table.numbers.of(own, work.p.enemy), if self.every == 1 { value + 1 } else { 0 });
                tally[value as usize] += 1;
            }
        }
    }
}

/// Room of a thread.
struct Desk {
    list: Vec<u32>,
    works: Vec<Work>,
}

impl Desk {
    fn new() -> Desk {
        Desk { list: Vec::new(), works: std::iter::repeat_with(Work::empty).take(TOGETHER).collect() }
    }
}
