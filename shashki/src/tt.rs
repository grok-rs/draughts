//! Transposition table shared by all search threads.
//!
//! An entry is one `AtomicU64`, so it can be read and written without locks
//! and can never be seen half-written:
//!
//! ```text
//! bits  0..7   index of the best move in the generated list, 127 = none
//! bits  7..21  score + 8192
//! bits 21..28  depth
//! bits 28..30  bound (0 = empty entry)
//! bits 30..34  age
//! bits 34..64  low 30 bits of the hash
//! ```
//!
//! Storing the move as an index works because the generator's order depends on
//! the position alone. The bucket is chosen by the high bits of the hash, the
//! key is taken from the low ones.

use crate::score::{EVAL_LIMIT, MAX_PLY, is_decisive, per_ply};
use std::collections::TryReserveError;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

cfg_select! {
    all(target_os = "linux", target_pointer_width = "64") => { pub use huge_pages::HugePages; }
    _ => { pub use std::alloc::Global as HugePages; }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Bound {
    /// The score is at most this.
    Upper = 1,
    /// The score is at least this.
    Lower = 2,
    Exact = 3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub score: i32,
    pub depth: i32,
    pub bound: Bound,
    /// Index into the generated move list; may be out of range.
    pub best: usize,
}

pub const NO_MOVE: usize = 127;
const MAX_DEPTH: i32 = 127;
const KEY_SHIFT: u32 = 34;
const AGE_SHIFT: u32 = 30;
const AGES: u64 = 16;

const WAYS: usize = 4;

#[derive(Default)]
#[repr(C, align(32))]
struct Bucket([AtomicU64; WAYS]);

pub struct Table {
    /// Never empty.
    buckets: Vec<Bucket, HugePages>,
    age: AtomicU64,
    /// Whether anything may have been stored since the table was empty.
    used: AtomicBool,
    /// See `is_far`.
    far: bool,
}

/// Random access to a table on 4 KiB pages misses the address translation
/// caches nearly every time, which costs more than the cache miss itself. The
/// request for huge pages has to come before the first touch, so the memory
/// comes straight from the system.
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod huge_pages {
    use core::ffi::c_void;
    use core::ptr::NonNull;
    use std::alloc::{AllocError, Allocator, Layout};

    const HUGE_PAGE: usize = 2 << 20;

    unsafe extern "C" {
        fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut c_void;
        fn munmap(addr: *mut c_void, len: usize) -> i32;
        fn madvise(addr: *mut c_void, len: usize, advice: i32) -> i32;
    }

    /// Gives every allocation its own mapping, on huge pages if there are any.
    pub struct HugePages;

    // SAFETY: a block is a mapping of at least the size asked for, aligned to
    // a huge page, and nothing but `deallocate` unmaps it.
    unsafe impl Allocator for HugePages {
        fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
            const READ_WRITE: i32 = 1 | 2;
            const PRIVATE_ANONYMOUS: i32 = 0x02 | 0x20;
            const HUGEPAGE: i32 = 14;
            if layout.align() > HUGE_PAGE {
                return Err(AllocError);
            }
            let bytes = layout.size().next_multiple_of(4096);
            // SAFETY: asks for fresh memory, gives back the ends that were
            // only needed for the alignment, and advises on what is left. If
            // the advice is not taken, ordinary pages do. The sum cannot
            // overflow because a layout has at most isize::MAX bytes.
            unsafe {
                let start = mmap(core::ptr::null_mut(), bytes + HUGE_PAGE, READ_WRITE, PRIVATE_ANONYMOUS, -1, 0);
                if start.addr() == usize::MAX {
                    return Err(AllocError);
                }
                let before = start.addr().next_multiple_of(HUGE_PAGE) - start.addr();
                let aligned = start.byte_add(before);
                if before > 0 {
                    munmap(start, before);
                }
                if HUGE_PAGE > before {
                    munmap(aligned.byte_add(bytes), HUGE_PAGE - before);
                }
                madvise(aligned, bytes, HUGEPAGE);
                let start = NonNull::new(aligned.cast()).ok_or(AllocError)?;
                Ok(NonNull::slice_from_raw_parts(start, bytes))
            }
        }

        unsafe fn deallocate(&self, start: NonNull<u8>, layout: Layout) {
            // SAFETY: the caller vouches for the block; the system rounds its
            // size up to whole pages as `allocate` did.
            unsafe { munmap(start.as_ptr().cast(), layout.size()) };
        }
    }
}

/// Asks for the cache line in which `place` begins.
#[inline(always)]
pub fn prefetch<T>(place: &T) {
    cfg_select! {
        target_arch = "x86_64" => {
            use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            // SAFETY: SSE is part of the x86-64 baseline.
            unsafe { _mm_prefetch::<_MM_HINT_T0>(core::ptr::from_ref(place).cast()) };
        }
        _ => { let _ = place; }
    }
}

impl Table {
    /// Allocates a table of `kb` KiB, at least one.
    pub fn new(kb: usize) -> Result<Table, TryReserveError> {
        let len = kb.max(1).saturating_mul(1 << 10) / size_of::<Bucket>();
        let mut buckets = Vec::new_in(HugePages);
        buckets.try_reserve_exact(len)?;
        // The system hands out memory when it is first touched, and may have to
        // tidy up for a huge page first. Filling the table here keeps that off
        // the clock of the first search.
        buckets.resize_with(len, Bucket::default);
        let far = cfg!(target_arch = "x86_64") && size_of_val(&buckets[..]) > 2 << 20;
        Ok(Table { buckets, age: AtomicU64::new(0), used: AtomicBool::new(false), far })
    }

    /// Empties the table, on several threads when it is large.
    pub fn clear(&mut self) {
        /// Below this a thread costs more than it saves.
        const PART: usize = (64 << 20) / size_of::<Bucket>();
        if !core::mem::take(self.used.get_mut()) {
            return;
        }
        // Otherwise a new game depends on how many searches came before it: an
        // empty slot has age 0, so the age decides whether it is filled before
        // an old entry is replaced.
        *self.age.get_mut() = 0;
        let wipe = |part: &mut [Bucket]| part.fill_with(Bucket::default);
        if self.buckets.len() <= PART {
            return wipe(&mut self.buckets);
        }
        let part = self.buckets.len().div_ceil(8).max(PART);
        std::thread::scope(|scope| {
            for part in self.buckets.chunks_mut(part) {
                scope.spawn(move || wipe(part));
            }
        });
    }

    /// Marks everything stored so far as older than what comes next. To be
    /// called before every search, after any `clear`: from here on the table
    /// counts as used, and the next `clear` empties it.
    pub fn next_age(&self) {
        self.used.store(true, Relaxed);
        self.age.store((self.age.load(Relaxed) + 1) % AGES, Relaxed);
    }

    /// Whether the table is larger than the caches of a core, so that most
    /// entries come from memory, and `prefetch` can do something about it.
    pub fn is_far(&self) -> bool {
        self.far
    }

    /// For tests of the search, which must be the same either way.
    #[cfg(test)]
    pub(crate) fn pretend_far(&mut self, far: bool) {
        self.far = far;
    }

    #[inline(always)]
    fn bucket(&self, hash: u64) -> &[AtomicU64; WAYS] {
        let index = ((hash as u128 * self.buckets.len() as u128) >> 64) as usize;
        // SAFETY: `index < len` because `hash / 2^64 < 1` and `len > 0`.
        unsafe { &self.buckets.get_unchecked(index).0 }
    }

    #[inline(always)]
    pub fn prefetch(&self, hash: u64) {
        prefetch(self.bucket(hash));
    }

    #[inline(always)]
    pub fn probe(&self, hash: u64, ply: usize) -> Option<Entry> {
        let key = hash << KEY_SHIFT;
        for slot in self.bucket(hash) {
            let e = slot.load(Relaxed);
            if (e ^ key) >> KEY_SHIFT == 0 {
                let bound = match (e >> 28) & 3 {
                    0 => return None,
                    1 => Bound::Upper,
                    2 => Bound::Lower,
                    _ => Bound::Exact,
                };
                return Some(Entry {
                    score: from_table((e >> 7 & 0x3FFF) as i32 - 8192, ply),
                    depth: (e >> 21 & 127) as i32,
                    bound,
                    best: (e & 127) as usize,
                });
            }
        }
        None
    }

    #[inline(always)]
    pub fn store(&self, hash: u64, ply: usize, entry: Entry) {
        let key = hash << KEY_SHIFT;
        let age = self.age.load(Relaxed);
        let bucket = self.bucket(hash);
        let mut victim = &bucket[0];
        let mut lowest = i32::MAX;
        let mut best = entry.best.min(NO_MOVE) as u64;
        for slot in bucket {
            let e = slot.load(Relaxed);
            if (e ^ key) >> KEY_SHIFT == 0 {
                if best == NO_MOVE as u64 {
                    best = e & 127;
                }
                victim = slot;
                break;
            }
            let staleness = (age + AGES - (e >> AGE_SHIFT) % AGES) % AGES;
            let worth = (e >> 21 & 127) as i32 - 4 * staleness as i32;
            if worth < lowest {
                lowest = worth;
                victim = slot;
            }
        }
        let score = (to_table(entry.score, ply) + 8192) as u64 & 0x3FFF;
        let depth = entry.depth.clamp(0, MAX_DEPTH) as u64;
        victim.store(
            key | age << AGE_SHIFT | (entry.bound as u64) << 28 | depth << 21 | score << 7 | best,
            Relaxed,
        );
    }

    /// Share of the first thousand entries written since the last
    /// `next_age`, in thousandths.
    pub fn permille_used(&self) -> usize {
        let age = self.age.load(Relaxed);
        let sample = &self.buckets[..self.buckets.len().min(1000 / WAYS)];
        let used = sample
            .iter()
            .flat_map(|b| &b.0)
            .map(|e| e.load(Relaxed))
            .filter(|e| e >> 28 & 3 != 0 && (e >> AGE_SHIFT) % AGES == age)
            .count();
        used * 1000 / (sample.len() * WAYS)
    }
}

/// Decisive scores and wins by method count plies from the root; in the table
/// they count from the node, so that they stay true at any other ply.
#[inline(always)]
fn to_table(score: i32, ply: usize) -> i32 {
    debug_assert!(ply <= MAX_PLY);
    let there = score + per_ply(score) * ply as i32;
    // A bound can come from another ply; no estimate may look like a proof.
    if is_decisive(score) { there } else { there.clamp(-EVAL_LIMIT, EVAL_LIMIT) }
}

#[inline(always)]
fn from_table(score: i32, ply: usize) -> i32 {
    score - per_ply(score) * ply as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::WIN;

    #[test]
    fn entries_round_trip() {
        let t = Table::new(64).unwrap();
        let mut hash = 0x1234_5678_9ABC_DEF1u64;
        for i in 0..2000i32 {
            hash = hash.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ hash >> 29;
            let bound = [Bound::Upper, Bound::Lower, Bound::Exact][i as usize % 3];
            let entry = Entry { score: i * 13 % 12801 - 6400, depth: i % 128, bound, best: i as usize % 127 };
            t.store(hash, 5, entry);
            assert_eq!(t.probe(hash, 5), Some(entry));
            assert_eq!(t.probe(hash ^ 1, 5), None);
        }
    }

    #[test]
    fn decisive_scores_are_relative_to_the_node() {
        let t = Table::new(64).unwrap();
        for sign in [1, -1] {
            let entry = Entry { score: sign * (WIN - 20), depth: 3, bound: Bound::Exact, best: 0 };
            t.store(42, 10, entry);
            assert_eq!(t.probe(42, 4).unwrap().score, sign * (WIN - 14));
            // A win by method loses more than a point a ply, an estimate none.
            t.store(43, 10, Entry { score: sign * 4000, ..entry });
            assert_eq!(t.probe(43, 4).unwrap().score, sign * (4000 + 6 * per_ply(4000)));
            t.store(44, 10, Entry { score: sign * 300, ..entry });
            assert_eq!(t.probe(44, 4).unwrap().score, sign * 300);
        }
    }

    /// A table that was cleared fills its empty slots first, as a new one
    /// does, however many searches came before.
    #[test]
    fn clear_resets_the_age() {
        let mut t = Table::new(1).unwrap();
        for _ in 1..AGES {
            t.next_age();
        }
        t.clear();
        t.next_age();
        let entry = Entry { score: 0, depth: 0, bound: Bound::Exact, best: 0 };
        // Two hashes of one bucket.
        t.store(1, 0, entry);
        t.store(2, 0, entry);
        assert_eq!(t.probe(1, 0), Some(entry));
    }

    #[test]
    fn a_missing_move_keeps_the_old_one() {
        let mut t = Table::new(64).unwrap();
        t.next_age();
        let entry = Entry { score: 1, depth: 3, bound: Bound::Exact, best: 9 };
        t.store(7, 0, entry);
        t.store(7, 0, Entry { best: NO_MOVE, bound: Bound::Upper, ..entry });
        assert_eq!(t.probe(7, 0).unwrap().best, 9);
        t.clear();
        assert_eq!(t.probe(7, 0), None);
    }
}
