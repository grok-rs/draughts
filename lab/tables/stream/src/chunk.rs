//! Rows of 16 bytes in planes, as the shards of the collection hold them: how they are written and how a shard is read.

use crate::rules::Pos;
use crate::text::to_engine;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};

/// Rows of a chunk.
pub const ROWS: usize = 1 << 20;
/// Byte 14 of a row by the number of the interval: lost, loss or draw, (open: never written), drawn, draw or win, won.
const RESULT: [i8; 6] = [-1, 3, i8::MIN, 0, 2, 1];
/// Byte 15: a row of the tables, neither from a game (0) nor from a search (1).
const TABLES: u8 = 2;

/// Boards that nobody may learn from, because networks are judged by them.
pub struct Avoided {
    boards: Vec<u128>,
    /// A bit for each hash, so that most boards need no search.
    seen: Vec<u64>,
}

impl Default for Avoided {
    fn default() -> Self {
        Avoided::new(&[])
    }
}

impl Avoided {
    /// From records of 16 bytes one after the other. Only the boards count.
    pub fn new(records: &[u8]) -> Avoided {
        let mut boards: Vec<u128> = records.as_chunks().0.iter().map(|r| board(u128::from_le_bytes(*r))).collect();
        boards.sort_unstable();
        boards.dedup();
        let mut found = Avoided { seen: vec![0; (boards.len() / 2).next_power_of_two().max(16)], boards };
        for &b in &found.boards {
            let (word, bit) = place(b, found.seen.len());
            found.seen[word] |= bit;
        }
        found
    }

    pub fn len(&self) -> usize {
        self.boards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.boards.is_empty()
    }

    #[inline(always)]
    fn has(&self, row: u128) -> bool {
        let (word, bit) = place(board(row), self.seen.len());
        self.seen[word] & bit != 0 && self.boards.binary_search(&board(row)).is_ok()
    }
}

/// `white`, `black` and `kings` of a row.
#[inline(always)]
fn board(row: u128) -> u128 {
    row & ((1 << 96) - 1)
}

/// Where the bit of a board is among so many words, a power of two.
#[inline(always)]
fn place(board: u128, words: usize) -> (usize, u64) {
    let h = (board as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((board >> 64) as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    let h = (h ^ h >> 32).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h >> 32) as usize & (words - 1), 1 << (h >> 26 & 63))
}

/// Rows on their way out. They come in groups that have something in common, so each goes to a place far from the one before.
pub struct Chunk<'a> {
    avoided: &'a Avoided,
    rows: Vec<u128>,
    planes: Vec<u8>,
    at: usize,
    step: usize,
    filled: usize,
}

impl<'a> Chunk<'a> {
    pub fn new(avoided: &'a Avoided) -> Chunk<'a> {
        Chunk { avoided, rows: Vec::new(), planes: Vec::new(), at: 0, step: 1, filled: 0 }
    }

    pub fn begin(&mut self, rows: usize) {
        self.rows.resize(rows, 0);
        // About 0.618 of all rows on each time, and no place twice.
        let apart =
            |a: usize, b: usize| (1..).try_fold((a, b), |(a, b), _| if b == 0 { Err(a) } else { Ok((b, a % b)) }).unwrap_err();
        self.step = (rows * 618_034 / 1_000_000 + 1..).find(|&s| apart(rows, s) == 1).unwrap() % rows.max(1);
        (self.at, self.filled) = (0, 0);
    }

    /// Rows that are still wanted.
    #[inline(always)]
    pub fn room(&self) -> usize {
        self.rows.len() - self.filled
    }

    /// A position and the number of its interval. The chunk must have room. False if it is one of the boards to avoid, and not taken.
    #[inline(always)]
    pub fn push(&mut self, p: &Pos, value: u8) -> bool {
        let last = (RESULT[value as usize] as u8 as u128) << 112 | (TABLES as u128) << 120;
        let row = to_engine(p.own) as u128 | (to_engine(p.enemy) as u128) << 32 | (to_engine(p.kings) as u128) << 64 | last;
        if self.avoided.has(row) {
            return false;
        }
        self.rows[self.at] = row;
        self.filled += 1;
        self.at += self.step;
        if self.at >= self.rows.len() {
            self.at -= self.rows.len();
        }
        true
    }

    /// First byte 0 of all rows, then byte 1 of all, ...
    pub fn planes(&mut self) -> &[u8] {
        let n = self.rows.len();
        self.planes.resize(16 * n, 0);
        let whole = n - n % 16;
        for (i, rows) in self.rows.as_chunks().0.iter().enumerate() {
            for (plane, bytes) in turned(rows).into_iter().enumerate() {
                self.planes[plane * n + 16 * i..][..16].copy_from_slice(&bytes);
            }
        }
        for i in whole..n {
            for (plane, byte) in self.rows[i].to_le_bytes().into_iter().enumerate() {
                self.planes[plane * n + i] = byte;
            }
        }
        &self.planes
    }
}

/// 16 rows of 16 bytes to 16 planes of 16 bytes.
#[inline(always)]
fn turned(rows: &[u128; 16]) -> [[u8; 16]; 16] {
    let mut x = rows.map(u128::to_le_bytes);
    // Four times: every byte goes to twice its number. After that the two halves of the number have changed places.
    for _ in 0..4 {
        x = core::array::from_fn(|i| {
            let (a, b, from) = (&x[i / 2], &x[i / 2 + 8], i % 2 * 8);
            core::array::from_fn(|j| if j % 2 == 0 { a[from + j / 2] } else { b[from + j / 2] })
        });
    }
    x
}

/// What fills chunks. The number of a chunk says everything about it, so that two runs, or threads, give the same.
pub trait Source: Sync {
    fn fill(&self, number: u64, chunk: &mut Chunk);
}

/// Writes `rows` rows, or for ever if 0, in the order of the numbers of their chunks. Ends without a word when nobody reads any more.
pub fn write(
    source: &impl Source,
    avoided: &Avoided,
    rows: u64,
    skip: u64,
    threads: usize,
    out: impl Write + Send,
) -> io::Result<()> {
    let (next, turn) = (AtomicU64::new(skip), (Mutex::new((skip, out, Ok(()))), Condvar::new()));
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                let mut chunk = Chunk::new(avoided);
                loop {
                    let number = next.fetch_add(1, Relaxed);
                    let left = if rows == 0 { u64::MAX } else { rows.saturating_sub((number - skip) * ROWS as u64) };
                    if left == 0 {
                        return;
                    }
                    chunk.begin(left.min(ROWS as u64) as usize);
                    source.fill(number, &mut chunk);
                    assert_eq!(chunk.room(), 0);
                    let planes = chunk.planes();
                    let mut state = turn.1.wait_while(turn.0.lock().unwrap(), |s| s.0 != number && s.2.is_ok()).unwrap();
                    if state.2.is_ok() {
                        state.2 = state.1.write_all(planes);
                        state.0 += 1;
                    }
                    turn.1.notify_all();
                    if state.2.is_err() {
                        return;
                    }
                }
            });
        }
    });
    match turn.0.into_inner().unwrap().2 {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

/// The first planes of a shard (`big-JOB-NN.zst`, or unpacked already), and the number of rows. A shard is unpacked by `zstd`, or by Python where that is missing.
pub fn shard(path: &Path, planes: usize) -> io::Result<(Vec<u8>, usize)> {
    let named = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
    let mut file = std::fs::File::open(path).map_err(named)?;
    if path.extension().is_none_or(|e| e != "zst") {
        let rows = file.metadata()?.len() as usize / 16;
        let mut data = vec![0; planes * rows];
        file.read_exact(&mut data).map_err(named)?;
        return Ok((data, rows));
    }
    let mut head = [0; 18];
    file.read_exact(&mut head).map_err(named)?;
    let rows = content_size(&head).ok_or_else(|| named(io::Error::other("does not say how long it is")))? / 16;
    let python = "import sys, zstandard; zstandard.ZstdDecompressor().copy_stream(sys.stdin.buffer, sys.stdout.buffer)";
    let mut data = vec![0; planes * rows];
    let mut found = Ok(());
    for (program, words) in [("zstd", &["-dcq"][..]), ("python3", &["-c", python])] {
        // The file itself and not its name, as `zstd` refuses links.
        let file = std::fs::File::open(path).map_err(named)?;
        found = Command::new(program).args(words).stdin(file).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().and_then(
            |mut child| {
                let read = child.stdout.take().unwrap().read_exact(&mut data);
                // The pipe is closed now. If not all was wanted, the program breaks off, and that is no fault.
                child.wait()?;
                read
            },
        );
        if found.is_ok() {
            break;
        }
    }
    found.map_err(named)?;
    Ok((data, rows))
}

/// How long the content of a zstd file is, from its header.
fn content_size(head: &[u8; 18]) -> Option<usize> {
    if head[..4] != [0x28, 0xB5, 0x2F, 0xFD] {
        return None;
    }
    let (flag, single, dictionary) = (head[4] >> 6, head[4] >> 5 & 1, [0, 1, 2, 4][(head[4] & 3) as usize]);
    let at = 5 + (1 - single as usize) + dictionary;
    let word = |bytes: usize| (0..bytes).fold(0, |n, i| n | (head[at + i] as usize) << (8 * i));
    match flag {
        0 if single == 0 => None,
        0 => Some(word(1)),
        1 => Some(word(2) + 256),
        2 => Some(word(4)),
        _ => Some(word(8)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes_hold_the_rows() {
        let none = Avoided::default();
        let mut chunk = Chunk::new(&none);
        for n in [1, 5, 16, 48, 1000] {
            chunk.begin(n);
            for i in 0..n as u32 {
                chunk.push(&Pos { own: i, enemy: i << 8, kings: i << 16 }, 5);
            }
            assert_eq!(chunk.room(), 0);
            let planes = chunk.planes().to_vec();
            let mut seen = vec![false; n];
            for row in 0..n {
                let word = |at: usize| u32::from_le_bytes(core::array::from_fn(|i| planes[(at + i) * n + row]));
                let own = crate::text::from_engine(word(0));
                assert_eq!([word(4), word(8), word(12)], [to_engine(own << 8), to_engine(own << 16), 0x0201_0000]);
                assert!(!std::mem::replace(&mut seen[own as usize], true));
            }
        }
    }

    #[test]
    fn boards_to_avoid_are_not_taken() {
        let some = |i: u32| Pos { own: 1 << (i % 13) | 1 << 20, enemy: i << 21, kings: i << 21 };
        let record = |p: &Pos| [to_engine(p.own), to_engine(p.enemy), to_engine(p.kings), 7].map(u32::to_le_bytes).concat();
        let avoided = Avoided::new(&(0..1000).step_by(3).flat_map(|i| record(&some(i))).collect::<Vec<_>>());
        assert_eq!(avoided.len(), 334);
        let mut chunk = Chunk::new(&avoided);
        chunk.begin(1000);
        for i in 0..1000 {
            assert_eq!(chunk.push(&some(i), 0), i % 3 != 0, "{i}");
        }
        assert_eq!(chunk.room(), 334);
    }
}
