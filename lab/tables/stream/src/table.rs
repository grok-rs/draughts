//! One compact file (supplement, section 3, "Layout of a compact file" and "Reading a value").
//!
//! The text of the PDF loses superscripts: a group has `2^s` positions, and
//! the seed of a hash is `(i * 9E37..) ^ (t * 2^56) ^ t`.

use crate::class::Class;
use std::io;
use std::path::Path;

/// What the values 0 to 5 stand for: at least, at most (0 loss, 1 draw, 2 win for the side to move).
pub const INTERVALS: [(u8, u8); 6] = [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)];

#[derive(Clone, Copy)]
struct Code {
    /// Bits of the first table to compare, and the value if they differ.
    r: u8,
    d: u8,
    /// Values by the bits read so far, with a leading one; 255 if there are more to read.
    tree: [u8; 64],
}

pub struct Table {
    bytes: &'static [u8],
    pub class: Class,
    /// Starts of the parts of the class; the last is the number of its positions.
    pub parts: [u64; 26],
    /// Positions in this file: all of the class, or those of some cells, see `cells`.
    count: u64,
    s: u32,
    codes: Vec<Code>,
    headers: usize,
    groups: usize,
    data: usize,
}

#[inline(always)]
fn mix(mut x: u64) -> u64 {
    x = (x ^ x >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x = (x ^ x >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x ^ x >> 32
}

/// The place of a position in one of the bit tables, and later the 128 bits from there on.
#[derive(Clone, Copy)]
struct Bits {
    h: u64,
    from: usize,
    shift: u32,
    low: u64,
    high: u64,
}

impl Bits {
    const NONE: Bits = Bits { h: 0, from: 0, shift: 0, low: 0, high: 0 };

    /// `m` bits from byte `at` on.
    #[inline(always)]
    fn ask(bytes: &[u8], at: usize, m: u32, t: u8, i: u64) -> Bits {
        let h = mix(i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (t as u64) << 56 ^ t as u64);
        let bit = ((h >> 32) * (m as u64 - 127)) >> 32;
        let from = at + (bit / 8) as usize;
        fetch(bytes, from);
        if from % 64 > 47 {
            fetch(bytes, from + 16);
        }
        Bits { h, from, shift: (bit % 8) as u32, low: 0, high: 0 }
    }

    #[inline(always)]
    fn read(&mut self, bytes: &[u8]) {
        let b: &[u8; 17] = bytes[self.from..self.from + 17].try_into().unwrap();
        let word = u128::from_le_bytes(b[..16].try_into().unwrap());
        // The 17th byte is only there for a shift of 1 to 7.
        let v = word >> self.shift | ((b[16] as u128) << 120) << (8 - self.shift);
        (self.low, self.high) = (v as u64, (v >> 64) as u64);
    }

    #[inline(always)]
    fn bit(&self, j: u32) -> u32 {
        let alpha = mix(self.h.wrapping_add((2 * j as u64 + 1).wrapping_mul(0xA076_1D64_78BD_642F)));
        let beta = alpha.wrapping_mul(0xE703_7ED1_A0B4_28DB) ^ alpha >> 29;
        (self.low & (alpha | 1) ^ self.high & beta).count_ones() & 1
    }
}

#[inline(always)]
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Bytes of a table of `m` bits.
#[inline(always)]
fn table_size(m: u32) -> usize {
    if m == 0 { 0 } else { 8 * (m as usize).div_ceil(64) + 8 }
}

impl Table {
    /// The file at `path`, whose bytes are in memory. `check` looks at what this takes for granted.
    pub fn new(path: &Path, bytes: &'static [u8]) -> io::Result<Table> {
        Table::read(path, bytes, None)
    }

    /// The values of one part of a class, with so many positions.
    pub fn part(path: &Path, bytes: &'static [u8], count: u64) -> io::Result<Table> {
        Table::read(path, bytes, Some(count))
    }

    fn read(path: &Path, bytes: &'static [u8], positions: Option<u64>) -> io::Result<Table> {
        let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {what}", path.display()));
        if bytes.len() < 32 {
            return Err(bad("too short"));
        }
        let (s, start) = match &bytes[..4] {
            b"EQB2" => (8, 16),
            b"EQB3" => (bytes[16] as u32, 32),
            _ => return Err(bad("not a compact file")),
        };
        let class = Class { w: bytes[4] as u32, x: bytes[5] as u32, b: bytes[6] as u32, y: bytes[7] as u32 };
        if class.slot().is_none() || class.pieces() > 9 && class.x + class.y > 0 || !(1..=16).contains(&s) {
            return Err(bad("strange header"));
        }
        let parts = class.parts();
        let positions = positions.unwrap_or(parts[25]);
        let (count, blocks) = (word(bytes, 8) as usize, word(bytes, 12) as usize);
        let headers = (start + 14 * count).next_multiple_of(16);
        let groups = headers + 16 * blocks;
        let data = (groups + positions.div_ceil(1 << s) as usize).next_multiple_of(8);
        if blocks as u64 != positions.div_ceil(65536) || count > 256 || data > bytes.len() {
            return Err(bad("sizes do not fit"));
        }
        let mut codes = Vec::new();
        for code in bytes[start..start + 14 * count].chunks(14) {
            let (values, lengths) = (&code[2..8], &code[8..14]);
            let mut tree = [255; 64];
            for u in 0..6 {
                if lengths[u] != 255 {
                    let node = (1usize << lengths[u].min(6)) | values[u] as usize;
                    if node >= 64 || tree[node] != 255 {
                        return Err(bad("strange code"));
                    }
                    tree[node] = u as u8;
                }
            }
            if code[0] > 6 || code[0] > 0 && code[1] > 5 {
                return Err(bad("strange code"));
            }
            codes.push(Code { r: code[0], d: code[1], tree });
        }
        Ok(Table { bytes, class, parts, count: positions, s, codes, headers, groups, data })
    }

    /// The blocks fill the data exactly, one after the other: this shows that the layout is understood and the file is whole.
    pub fn check(&self) -> Result<(), String> {
        let bytes = self.bytes;
        let bad = |what: &str| format!("{}: {what}", self.class);
        let mut end = self.data;
        for block in 0..(self.groups - self.headers) / 16 {
            let at = self.headers + 16 * block;
            let [z, m1, m2] = [0, 4, 8].map(|i| word(bytes, at + i));
            if self.data + 8 * z as usize != end || m1 != 0 && m1 < 128 || m2 != 0 && m2 < 128 {
                return Err(bad("blocks do not follow each other"));
            }
            end += table_size(m1) + table_size(m2);
        }
        if end != bytes.len() {
            return Err(bad("the data have another length"));
        }
        if bytes[self.groups..self.groups + self.count.div_ceil(1 << self.s) as usize]
            .iter()
            .any(|&g| g as usize >= self.codes.len())
        {
            return Err(bad("a group without a code"));
        }
        Ok(())
    }

    pub fn positions(&self) -> u64 {
        self.count
    }

    /// Bytes of the values.
    pub fn bytes(&self) -> &'static [u8] {
        self.bytes
    }

    /// The value, 0 to 5, of a position without a capture by its number.
    pub fn value(&self, i: u64) -> u8 {
        let mut found = [0];
        values(&[(self, i)], &mut found);
        found[0]
    }
}

/// How many lookups are on their way at once. Memory answers some of them while the others are being prepared.
pub const BATCH: usize = 64;

/// The values of positions by their numbers. Each may be in another table.
///
/// A lookup reads up to four places far apart: its group and header, then a table of bits, for some a second one. So all of a
/// batch ask for the first, then all use it and ask for the next.
#[inline]
pub fn values(asked: &[(&Table, u64)], out: &mut [u8]) {
    for (asked, out) in asked.chunks(BATCH).zip(out.chunks_mut(BATCH)) {
        for &(t, i) in asked {
            assert!(i < t.count);
            fetch(t.bytes, t.groups + (i >> t.s) as usize);
            fetch(t.bytes, t.headers + 16 * (i >> 16) as usize);
        }
        // Lookups in a first table of bits and in a second one.
        let mut first = [(0, Bits::NONE); BATCH];
        let mut second = [(0, Bits::NONE); BATCH];
        let (mut firsts, mut seconds) = (0, 0);
        let code = |n: usize| {
            let (t, i) = asked[n];
            (t, i, &t.codes[t.bytes[t.groups + (i >> t.s) as usize] as usize])
        };
        for (n, out) in out[..asked.len()].iter_mut().enumerate() {
            let (t, i, code) = code(n);
            if code.r > 0 {
                let [z, m1, _, seeds] = t.header(i);
                if m1 == 0 {
                    *out = code.d;
                } else {
                    first[firsts] = (n, Bits::ask(t.bytes, t.data + 8 * z as usize, m1, seeds as u8, i));
                    firsts += 1;
                }
            } else if code.tree[1] != 255 {
                // Without a first table and with a single value there is nothing to look up.
                *out = code.tree[1];
            } else {
                second[seconds] = (n, t.ask_second(i));
                seconds += 1;
            }
        }
        for (n, bits) in &mut first[..firsts] {
            let (t, i, code) = code(*n);
            bits.read(t.bytes);
            let q = (bits.h.wrapping_mul(0x8EBC_6AF0_9C88_C6E3) >> 58) as u32;
            if (0..code.r as u32).any(|j| bits.bit(j) != q >> j & 1) {
                out[*n] = code.d;
            } else if code.tree[1] != 255 {
                out[*n] = code.tree[1];
            } else {
                second[seconds] = (*n, t.ask_second(i));
                seconds += 1;
            }
        }
        for (n, bits) in &mut second[..seconds] {
            let (t, _, code) = code(*n);
            bits.read(t.bytes);
            let (mut length, mut v) = (0, 0);
            out[*n] = loop {
                v |= (bits.bit(length) as usize) << length;
                length += 1;
                let found = code.tree[1 << length | v];
                if found != 255 {
                    break found;
                }
            };
        }
    }
}

impl Table {
    #[inline(always)]
    fn header(&self, i: u64) -> [u32; 4] {
        let header: &[u8; 16] = self.bytes[self.headers + 16 * (i >> 16) as usize..][..16].try_into().unwrap();
        [0, 4, 8, 12].map(|at| word(header, at))
    }

    #[inline(always)]
    fn ask_second(&self, i: u64) -> Bits {
        let [z, m1, m2, seeds] = self.header(i);
        assert!(m2 != 0, "a value without its table");
        Bits::ask(self.bytes, self.data + 8 * z as usize + table_size(m1), m2, (seeds >> 8) as u8, i)
    }
}

/// Asks for a byte that will be read soon.
#[inline(always)]
fn fetch(bytes: &[u8], at: usize) {
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
        // SAFETY: a prefetch may take any address.
        unsafe { _mm_prefetch::<_MM_HINT_T0>(bytes.as_ptr().wrapping_add(at).cast()) };
    }
    #[cfg(not(target_arch = "x86_64"))]
    let _ = (bytes, at);
}
