//! Reader of the endgame tables of "Russian draughts is a draw" (Naumik & Naumik, arXiv 2612.47009), written from the text of its
//! supplement with its own move generator and numbering, and what makes training positions of them; see README.md.
//!
//! ```no_run
//! let tables = stream::Solved::open("tables").unwrap();
//! let p = stream::text::parse("W:Wa1,Kc3:Bh8").unwrap();
//! let (low, high) = tables.value(&p); // 0 loss, 1 draw, 2 win for the side to move
//! ```

pub mod cells;
pub mod chunk;
pub mod class;
pub mod draw;
pub mod map;
pub mod mark;
pub mod random;
pub mod rules;
pub mod table;
pub mod text;
pub mod walk;

use cells::{Head, Split};
use class::{Class, SLOTS};
pub use map::Memory;
pub use rules::Pos;
use std::io;
use std::path::{Path, PathBuf};
use table::{BATCH, INTERVALS, Table};

/// At least, at most: 0 loss, 1 draw, 2 win for the side to move. (0, 2) is unknown.
pub type Interval = (u8, u8);
pub const UNKNOWN: Interval = (0, 2);
/// `UNKNOWN` as a number of `table::INTERVALS`.
pub const OPEN: u8 = 2;

/// Ending of a file with a part of a class.
const PARTS: &str = "eqm";

/// All tables found in some folders. Can be used from many threads.
pub struct Solved {
    tables: Vec<Option<Table>>,
    /// Classes with men only that are there in parts, by 13 * own + enemy.
    splits: Vec<Option<Box<Split>>>,
}

impl Solved {
    /// Opens every compact file (`*.eq2`) in a folder and below, and classes in parts (`*.eqm`).
    pub fn open(folder: impl AsRef<Path>) -> io::Result<Solved> {
        Solved::open_all(&[folder.as_ref().to_path_buf()], Memory::Shared, 1)
    }

    /// The files of several folders. What an earlier folder has is not taken from a later one. A class of which a part is missing is
    /// an error.
    pub fn open_all(folders: &[PathBuf], memory: Memory, threads: usize) -> io::Result<Solved> {
        let solved = Solved::open_some(folders, memory, threads)?;
        solved.splits.iter().flatten().try_for_each(|s| s.whole().map_err(io::Error::other))?;
        Ok(solved)
    }

    /// The same for a class that is still being built: parts may be missing, and whoever asks for one of them stops the program.
    pub fn open_some(folders: &[PathBuf], memory: Memory, threads: usize) -> io::Result<Solved> {
        let mut paths: Vec<PathBuf> = Vec::new();
        for folder in folders {
            let mut found = Vec::new();
            files(folder, &mut |p| p.extension().is_some_and(|e| e == "eq2" || e == PARTS), &mut found)?;
            if found.is_empty() {
                return Err(io::Error::other(format!("{}: no *.eq2 files", folder.display())));
            }
            found.retain(|p| !paths.iter().any(|q| q.file_name() == p.file_name()));
            paths.extend(found);
        }
        let read = match memory {
            Memory::Huge => map::copied(&paths, threads)?,
            _ => paths.iter().map(|p| map::mapped(p, memory == Memory::Ready)).collect::<io::Result<_>>()?,
        };
        let mut solved = Solved { tables: (0..SLOTS).map(|_| None).collect(), splits: (0..13 * 13).map(|_| None).collect() };
        paths.iter().zip(read).try_for_each(|(path, bytes)| solved.put(path, bytes))?;
        Ok(solved)
    }

    /// Opens one more file.
    pub fn add(&mut self, path: &Path) -> io::Result<()> {
        self.put(path, map::mapped(path, false)?)
    }

    fn put(&mut self, path: &Path, bytes: &'static [u8]) -> io::Result<()> {
        let twice = || Err(io::Error::other(format!("{}: a second file of its class", path.display())));
        if path.extension().is_some_and(|e| e == PARTS) {
            let (head, _) = Head::read(bytes).ok_or_else(|| io::Error::other(format!("{}: not a part", path.display())))?;
            if self.table(&head.class).is_some() {
                return twice();
            }
            return Split::add(&mut self.splits[(head.class.w * 13 + head.class.b) as usize], path, bytes);
        }
        let table = Table::new(path, bytes)?;
        if path.file_stem().is_none_or(|n| n.to_string_lossy() != table.class.to_string()) {
            return Err(io::Error::other(format!("{}: holds the class {}", path.display(), table.class)));
        }
        let class = table.class;
        if self.split(&class).is_some() || self.tables[class.slot().unwrap()].replace(table).is_some() {
            return twice();
        }
        Ok(())
    }

    /// The files with a whole class that are there, fewer pieces first. For classes in parts see `classes`.
    pub fn tables(&self) -> Vec<&Table> {
        let mut list: Vec<&Table> = self.tables.iter().flatten().collect();
        list.sort_by_key(|t| (t.class.pieces(), t.class));
        list
    }

    #[inline(always)]
    pub fn table(&self, class: &Class) -> Option<&Table> {
        self.tables[class.slot()?].as_ref()
    }

    /// A class that is there in parts.
    #[inline(always)]
    pub fn split(&self, class: &Class) -> Option<&Split> {
        if class.x + class.y > 0 || class.w.max(class.b) > 12 {
            return None;
        }
        self.splits[(class.w * 13 + class.b) as usize].as_deref()
    }

    /// All classes that are there, in one file or in parts, fewer pieces first.
    pub fn classes(&self) -> Vec<Class> {
        let parts = self.splits.iter().flatten().map(|s| s.cells.class);
        let mut list: Vec<Class> = self.tables.iter().flatten().map(|t| t.class).chain(parts).collect();
        list.sort_by_key(|c| (c.pieces(), *c));
        list
    }

    pub fn has(&self, class: &Class) -> bool {
        self.table(class).is_some() || self.split(class).is_some()
    }

    /// Whether the files of a class are whole, see `Table::check`.
    pub fn check(&self, class: &Class) -> Result<(), String> {
        match (self.table(class), self.split(class)) {
            (Some(table), _) => table.check(),
            (_, Some(split)) => split.whole().and_then(|()| split.parts().try_for_each(Table::check)),
            _ => Err(format!("{class}: no file")),
        }
    }

    /// The function T of the paper. The position must be valid. Captures are played out, and what they lead to is looked up.
    ///
    /// One addition: if only the opponent has no pieces, it is (2, 2) when there is a move.
    pub fn value(&self, p: &Pos) -> Interval {
        if p.own == 0 {
            return (0, 0);
        }
        if p.has_capture() {
            let mut best = (0, 0);
            p.captures(&mut |q| {
                let (low, high) = self.value(&q);
                best = (best.0.max(2 - high), best.1.max(2 - low));
                best.0 == 2
            });
            return best;
        }
        if !p.has_quiet() {
            return (0, 0);
        }
        if p.enemy == 0 {
            return (2, 2);
        }
        self.stored(p)
    }

    /// What the file says about a position in which the side to move has a move and no capture.
    pub fn stored(&self, p: &Pos) -> Interval {
        self.place(p).map_or(UNKNOWN, |(table, number)| INTERVALS[table.value(number) as usize])
    }

    /// Where the value of such a position is. `None` without a file.
    #[inline(always)]
    pub fn place(&self, p: &Pos) -> Option<(&Table, u64)> {
        let class = Class::of(p);
        if let Some(table) = self.table(&class) {
            return Some((table, class.number(p, &table.parts)));
        }
        Some(self.split(&class)?.place(p))
    }

    /// What follows for a position without captures from the values one move later.
    pub fn one_move_later(&self, p: &Pos) -> Interval {
        let mut best = (0, 0);
        p.quiets(&mut |q| {
            let (low, high) = self.value(&q);
            best = (best.0.max(2 - high), best.1.max(2 - low));
            best.0 == 2
        });
        best
    }
}

/// Lookups that wait until there are enough of them.
pub struct Waiting<'a, T> {
    asked: Vec<(&'a Table, u64)>,
    about: Vec<T>,
    found: Vec<u8>,
}

impl<'a, T: Copy> Waiting<'a, T> {
    pub fn new() -> Self {
        const ROOM: usize = 8 * BATCH;
        Waiting { asked: Vec::with_capacity(ROOM), about: Vec::with_capacity(ROOM), found: vec![0; ROOM] }
    }

    /// Adds one, and looks all up if that makes them enough: then `f` gets each with its value, the number of an interval.
    #[inline(always)]
    pub fn add(&mut self, place: (&'a Table, u64), about: T, f: impl FnMut(T, u8)) {
        self.asked.push(place);
        self.about.push(about);
        if self.asked.len() == self.found.len() {
            self.look(f);
        }
    }

    pub fn look(&mut self, mut f: impl FnMut(T, u8)) {
        table::values(&self.asked, &mut self.found);
        self.about.iter().zip(&self.found).for_each(|(&about, &found)| f(about, found));
        self.asked.clear();
        self.about.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.asked.is_empty()
    }
}

impl<T: Copy> Default for Waiting<'_, T> {
    fn default() -> Self {
        Waiting::new()
    }
}

/// Files in a folder and below that are `wanted`, by name.
pub fn files(folder: &Path, wanted: &mut dyn FnMut(&Path) -> bool, found: &mut Vec<PathBuf>) -> io::Result<()> {
    let list = std::fs::read_dir(folder).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", folder.display())))?;
    let mut list = list.map(|entry| Ok(entry?.path())).collect::<io::Result<Vec<_>>>()?;
    list.sort_unstable();
    for path in list {
        if path.is_dir() {
            files(&path, wanted, found)?;
        } else if wanted(&path) {
            found.push(path);
        }
    }
    Ok(())
}
