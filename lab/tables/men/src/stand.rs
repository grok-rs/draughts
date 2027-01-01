//! Invented values in the place of smaller classes that are not there, for measuring the time of a large class, and a count of where
//! its captures look. Nothing that is written comes from here.

use crate::dense::{Dense, Numbers};
use crate::pack;
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use stream::cells::{CELLS, Cell, Cells};
use stream::class::Class;
use stream::random::Random;
use stream::table::Table;
use stream::{Pos, Solved};

/// Lost, loss or draw, open, drawn, draw or win, won: in 1,000 positions of 5 against 5, 6 against 4 and 4 against 6.
const SHARES: [[u64; 6]; 3] = [[120, 83, 43, 267, 154, 333], [2, 3, 6, 37, 107, 845], [607, 152, 42, 131, 28, 40]];

pub struct Stand {
    file: Solved,
    /// By 13 * own + enemy.
    cells: Vec<OnceLock<Cells>>,
    /// How often each cell was asked for, if that is wanted.
    asked: Option<Vec<OnceLock<Vec<AtomicU32>>>>,
}

const STAND: Class = Class { w: 4, x: 0, b: 3, y: 0 };

impl Stand {
    /// A compact file of 45 million values, the even, the winning and the losing classes a third each, with `open` of them open.
    pub fn new(folder: &Path, open: f64, count: bool, threads: usize) -> io::Result<Stand> {
        let dense = Dense::with(Numbers::new(STAND.w, STAND.b));
        let positions = STAND.parts()[25];
        let piece = positions.div_ceil(threads as u64).next_multiple_of(21);
        std::thread::scope(|scope| {
            for thread in 0..threads as u64 {
                let dense = &dense;
                scope.spawn(move || {
                    let mut random = Random::new(thread + 1);
                    for i in thread * piece..positions.min((thread + 1) * piece) {
                        let shares = &SHARES[(3 * i / positions) as usize];
                        let mut at = random.below(1000);
                        let value = shares.iter().position(|&s| {
                            let here = at < s;
                            at = at.wrapping_sub(s);
                            here
                        });
                        dense.set(i, if random.chance(open) { 3 } else { value.unwrap() as u8 + 1 });
                    }
                });
            }
        });
        std::fs::create_dir_all(folder)?;
        pack::write(&folder.join(format!("{STAND}.eq2")), &dense, threads)?;
        let file = Solved::open(folder)?;
        let empty = || (0..13 * 13).map(|_| OnceLock::new()).collect();
        Ok(Stand { file, cells: (0..13 * 13).map(|_| OnceLock::new()).collect(), asked: count.then(empty) })
    }

    #[inline(always)]
    pub fn place(&self, p: &Pos) -> (&Table, u64) {
        let class = Class::of(p);
        let slot = (class.w * 13 + class.b) as usize;
        let (cell, number) = self.cells[slot].get_or_init(|| Cells::new(class)).number(p.own, p.enemy);
        if let Some(asked) = &self.asked {
            asked[slot].get_or_init(|| (0..CELLS).map(|_| AtomicU32::new(0)).collect())[cell.code()].fetch_add(1, Relaxed);
        }
        let table = self.file.table(&STAND).unwrap();
        let third = table.positions() / 3;
        // Less, as many, more men than the enemy.
        let from = [2, 0, 1][(class.w.cmp(&class.b) as i8 + 1) as usize];
        (table, from * third + number.wrapping_add((cell.code() as u64) << 32).wrapping_mul(0x9E37_79B9_7F4A_7C15) % third)
    }

    /// For every cell that was asked for: class, positions, and how often.
    pub fn asked(&self) -> Vec<(Class, u64, u64)> {
        let mut list = Vec::new();
        for (slot, asked) in self.asked.iter().flatten().enumerate() {
            let Some(asked) = asked.get() else { continue };
            let cells = self.cells[slot].get().unwrap();
            let some =
                asked.iter().enumerate().map(|(code, n)| (cells.class, cells.size(Cell::from(code)), n.load(Relaxed) as u64));
            list.extend(some.filter(|x| x.2 > 0));
        }
        list
    }
}
