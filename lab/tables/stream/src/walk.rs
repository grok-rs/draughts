//! Positions close to our games: from rows of our own shards some moves on, most of them sensible, to positions that the tables know.

use crate::chunk::{Chunk, ROWS, Source, shard};
use crate::draw::Pieces;
use crate::random::Random;
use crate::rules::{Boards, Pos};
use crate::text::from_engine;
use crate::{OPEN, Solved, Waiting};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

/// How a walk goes.
#[derive(Clone, Debug)]
pub struct Way {
    /// Pieces of the rows that walks begin with.
    pub start: RangeInclusive<u32>,
    /// Moves and captures from the row of ours to the first that is given. After one alone, two walks often meet.
    pub first: u8,
    /// Mean number of rows that a walk gives before the next one begins.
    pub rows: f64,
    /// A drawn move that lets the opponent capture is taken back with this chance, and another one drawn. In games most moves are not of
    /// this kind, and of the random ones many are.
    pub care: f64,
    /// The chance that a man moves where men and kings can. Kings have many more moves, and random ones would hardly ever move a man.
    pub men: f64,
}

/// Files in use at once, so that rows of several jobs are in every chunk.
const FILES: u64 = 3;
/// Walks that go on side by side in a chunk.
const WALKS: usize = 1024;
/// A walk that finds no row for so long is given up.
const LONGEST: u8 = 60;

type Starts = Arc<Vec<[u32; 3]>>;
/// By the number of the turn in which a file comes.
type Held = BTreeMap<u64, Result<Starts, String>>;

/// Rows to begin with. A thread brings the next file in time.
struct Shelf {
    files: Vec<PathBuf>,
    start: RangeInclusive<u32>,
    /// Chunks after which the oldest file makes room for the next.
    every: u64,
    /// And the first that is still in use.
    held: Mutex<(Held, u64)>,
    changed: Condvar,
}

impl Shelf {
    fn load(&self, file: &Path) -> Result<Starts, String> {
        let (planes, rows) = shard(file, 12).map_err(|e| e.to_string())?;
        let word = |row: usize, at: usize| u32::from_le_bytes(std::array::from_fn(|i| planes[(at + i) * rows + row]));
        let mut found = Vec::with_capacity(rows);
        for row in 0..rows {
            let (white, black) = (word(row, 0), word(row, 4));
            if self.start.contains(&(white | black).count_ones()) {
                found.push([white, black, word(row, 8)].map(from_engine));
            }
        }
        found.shrink_to_fit();
        if found.is_empty() { Err(format!("{}: no row to begin with", file.display())) } else { Ok(Arc::new(found)) }
    }

    /// In a thread of its own, for ever. In the place of a file that cannot be read comes the next that can.
    fn bring(&self, first: u64) {
        let many = self.files.len() as u64;
        for n in first.. {
            let mut found = Err(String::new());
            for file in (n..n + many).map(|i| &self.files[(i % many) as usize]) {
                found = self.load(file);
                match &found {
                    Ok(_) => break,
                    Err(e) => eprintln!("stream: left out: {e}"),
                }
            }
            let mut held = self.held.lock().unwrap();
            held.0.insert(n, found);
            self.changed.notify_all();
            if many <= FILES && n + 1 == first + many {
                return;
            }
            // One more than are in use.
            drop(self.changed.wait_while(held, |h| n >= h.1 + FILES).unwrap());
        }
    }

    fn get(&self, chunk: u64) -> Vec<Starts> {
        let first = chunk / self.every;
        let many = FILES.min(self.files.len() as u64);
        let mut held = self.held.lock().unwrap();
        if first > held.1 {
            held.1 = first;
            // Another thread may still ask for the chunk before, and if files change after a chunk or two, for some more.
            held.0.retain(|&n, _| n + 1 + 16 / self.every >= first);
            self.changed.notify_all();
        }
        let held = self.changed.wait_while(held, |h| (first..first + many).any(|n| !h.0.contains_key(&n))).unwrap();
        (first..first + many)
            .map(|n| {
                held.0[&n].clone().unwrap_or_else(|_| {
                    eprintln!("stream: none of the shards can be read");
                    std::process::exit(1)
                })
            })
            .collect()
    }
}

pub struct Walks<'a> {
    solved: &'a Solved,
    way: Way,
    seed: u64,
    pieces: Pieces,
    shelf: Arc<Shelf>,
    /// For each number of pieces the chance that a position is taken, by the first file in use.
    taken: Mutex<BTreeMap<u64, [f64; 25]>>,
}

#[derive(Clone, Copy)]
struct Walk {
    at: Pos,
    /// Rounds so far, and moves made in them.
    rounds: u8,
    moves: u8,
    capture: bool,
}

impl<'a> Walks<'a> {
    /// `skip`: the number of the first chunk that is wanted.
    pub fn new(
        solved: &'a Solved,
        files: Vec<PathBuf>,
        way: Way,
        pieces: &Pieces,
        every: u64,
        seed: u64,
        skip: u64,
    ) -> Result<Walks<'a>, String> {
        let mut files = files;
        let mut random = Random::new(seed ^ 0x5EED);
        for i in (1..files.len()).rev() {
            files.swap(i, random.below(i as u64 + 1) as usize);
        }
        if files.is_empty() {
            return Err("no shards to begin with".into());
        }
        let every = if files.len() as u64 <= FILES { u64::MAX } else { every };
        let first = skip / every;
        let shelf = Arc::new(Shelf {
            files,
            start: way.start.clone(),
            every,
            held: Mutex::new((BTreeMap::new(), first)),
            changed: Condvar::new(),
        });
        let brings = shelf.clone();
        std::thread::spawn(move || brings.bring(first));
        Ok(Walks { solved, way, seed, pieces: pieces.clone(), shelf, taken: Mutex::default() })
    }

    /// What has to be left out of the numbers of pieces as they come by themselves, so that their shares are the wanted ones.
    fn taken(&self, chunk: u64, starts: &[Starts]) -> [f64; 25] {
        let allowed = self.pieces.weights.map(|w| if w > 0.0 { 1.0 } else { 0.0 });
        if !self.pieces.shares {
            return allowed;
        }
        let file = chunk / self.shelf.every;
        *self.taken.lock().unwrap().entry(file).or_insert_with(|| {
            let mut seen = [0.0; 25];
            self.rows(starts, &allowed, 1 << 18, &mut Random::new(self.seed ^ file), |p, _| {
                seen[p.pieces() as usize] += 1.0;
                true
            });
            let wanted: [f64; 25] = std::array::from_fn(|n| self.pieces.weights[n] / f64::max(seen[n], 1.0));
            let most = wanted.iter().copied().fold(0.0, f64::max);
            wanted.map(|w| w / most)
        })
    }

    /// Gives rows to `f`, those of 1,024 walks in turn, until it has taken `wanted`.
    fn rows(
        &self,
        starts: &[Starts],
        taken: &[f64; 25],
        wanted: usize,
        random: &mut Random,
        mut f: impl FnMut(&Pos, u8) -> bool,
    ) {
        let least = (2..25).find(|&n| self.pieces.weights[n] > 0.0).unwrap() as u32;
        let ends = 1.0 / self.way.rows.max(1.0);
        let new = |random: &mut Random| {
            let file = &starts[random.below(starts.len() as u64) as usize];
            let row = &file[random.below(file.len() as u64) as usize];
            fetch(row);
            row
        };
        let mut walks = [Walk { at: NOBODY, rounds: LONGEST, moves: 0, capture: false }; WALKS];
        let mut next: Vec<&[u32; 3]> = (0..WALKS).map(|_| new(random)).collect();
        let mut boards = Boards::<{ WALKS / 8 }>::new();
        let mut waiting = Waiting::new();
        let mut left = wanted;
        loop {
            // One move in every walk.
            for (i, walk) in walks.iter_mut().enumerate() {
                if walk.rounds >= LONGEST {
                    let [own, enemy, kings] = *std::mem::replace(&mut next[i], new(random));
                    walk.at = Pos { own, enemy, kings };
                    (walk.rounds, walk.moves, walk.capture) = (0, 0, walk.at.has_capture());
                }
                let to = if walk.capture { walk.at.some_capture(random) } else { walk.at.some_quiet(random, self.way.men) };
                // An empty board has no moves, and the walk ends below.
                boards.set(i, &to.unwrap_or(NOBODY));
            }
            for (eight, walks) in walks.chunks_mut(8).enumerate() {
                let (captures, quiets) = boards.moves(eight, true);
                for (i, walk) in walks.iter_mut().enumerate() {
                    let (capture, quiet) = (captures >> i & 1 != 0, quiets >> i & 1 != 0);
                    walk.rounds += 1;
                    if capture && !walk.capture && random.chance(self.way.care) {
                        // It stays where it is and tries again in the next round.
                        continue;
                    }
                    let to = boards.get(8 * eight + i);
                    let pieces = to.pieces();
                    (walk.at, walk.capture) = (to, capture);
                    walk.moves += 1;
                    if pieces < least || to.enemy == 0 || !capture && !quiet {
                        walk.rounds = LONGEST;
                        continue;
                    }
                    let taken = taken[pieces as usize];
                    if capture || taken == 0.0 || walk.moves < self.way.first {
                        continue;
                    }
                    let Some(place) = self.solved.place(&to) else { continue };
                    if taken == 1.0 || random.chance(taken) {
                        waiting.add(place, to, |p, value| {
                            if value != OPEN && left > 0 && f(&p, value) {
                                left -= 1;
                            }
                        });
                        if left == 0 {
                            return;
                        }
                    }
                    if random.chance(ends) {
                        walk.rounds = LONGEST;
                    }
                }
            }
        }
    }
}

const NOBODY: Pos = Pos { own: 0, enemy: 0, kings: 0 };

impl Source for Walks<'_> {
    fn fill(&self, number: u64, chunk: &mut Chunk) {
        let mut random = Random::new(self.seed ^ number << 32 ^ 1);
        let starts = self.shelf.get(number);
        let taken = self.taken(number, &starts);
        self.rows(&starts, &taken, chunk.room(), &mut random, |p, value| chunk.push(p, value));
    }
}

/// Asks for a row that a walk will begin with in its next turn.
#[inline(always)]
fn fetch(row: &[u32; 3]) {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: a prefetch may take any address.
    unsafe {
        core::arch::x86_64::_mm_prefetch::<{ core::arch::x86_64::_MM_HINT_T0 }>(row.as_ptr().cast())
    };
    #[cfg(not(target_arch = "x86_64"))]
    let _ = row;
}

/// Chunks between two files, if none is said: so many rows come of the rows of a file.
pub const EVERY: u64 = (64 << 20) / ROWS as u64;
