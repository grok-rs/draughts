//! Writes a finished table as a compact file (EQB3) in the format of the published ones, so that the same reader opens it.
//!
//! The values of a block of 65,536 positions are bits of short codes, and every bit is one linear equation: the parity of some of
//! the 128 bits of a table that begin at a place which follows from the number of the position. Solving them gives a table
//! hardly longer than the number of equations. Positions with a capture ask for nothing, and most of them have one.

use crate::dense::{Dense, Numbering};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;
use stream::random::Random;

const BLOCK: u64 = 65536;
/// A group of 2^8 positions shares a code.
const GROUP_BITS: u32 = 8;
const GROUP: u64 = 1 << GROUP_BITS;
/// Value of a position that nobody asks for.
const ANY: u8 = 255;
/// Cost of a value that a code does not have.
const NEVER: f64 = 1e9;

/// Bits for each value. With `r` above 0, a first table says with `r` bits who is not `d`; some `d` slip through and have a code too.
#[derive(Clone, Debug)]
pub struct Code {
    r: u8,
    d: u8,
    bits: [u8; 6],
    len: [u8; 6],
    cost: [f64; 6],
}

impl Code {
    /// The best code for values that come so often. One that does not come has none.
    fn new(count: [f64; 6]) -> Code {
        let most = (0..6).max_by(|&a, &b| count[a].total_cmp(&count[b])).unwrap();
        let sum: f64 = count.iter().sum();
        let mut best: Option<(f64, Code)> = None;
        for r in 0..=6u8 {
            let slip = 0.5f64.powi(r as i32);
            let mut left = count;
            left[most] *= slip;
            let (bits, len) = huffman(left);
            let mut cost = [NEVER; 6];
            for v in (0..6).filter(|&v| count[v] > 0.0) {
                cost[v] = if v == most { slip * len[v] as f64 } else { r as f64 + len[v] as f64 };
            }
            let total: f64 = (0..6).filter(|&v| count[v] > 0.0).map(|v| count[v] * cost[v]).sum();
            if best.as_ref().is_none_or(|(least, _)| total < *least) {
                best = Some((total, Code { r, d: most as u8, bits, len, cost }));
            }
            if count[most] == sum {
                break;
            }
        }
        let mut code = best.unwrap().1;
        code.d *= (code.r > 0) as u8;
        code
    }

    fn cost(&self, count: &[u16; 6]) -> f64 {
        (0..6).filter(|&v| count[v] > 0).map(|v| count[v] as f64 * self.cost[v]).sum()
    }
}

/// Codes of a tree in which a rarer value is never nearer to the root. The first bit that is read is the lowest.
fn huffman(count: [f64; 6]) -> ([u8; 6], [u8; 6]) {
    let mut nodes: Vec<(f64, Vec<usize>)> = (0..6).filter(|&v| count[v] > 0.0).map(|v| (count[v], vec![v])).collect();
    let (mut bits, mut len) = ([0; 6], [255; 6]);
    nodes.iter().for_each(|(_, v)| len[v[0]] = 0);
    while nodes.len() > 1 {
        nodes.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (one, other) = (nodes.pop().unwrap(), nodes.pop().unwrap());
        for (bit, side) in [(0, &one.1), (1, &other.1)] {
            for &v in side {
                bits[v] = bits[v] << 1 | bit;
                len[v] += 1;
            }
        }
        nodes.push((one.0 + other.0, [one.1, other.1].concat()));
    }
    (bits, len)
}

/// Codes that suit the groups of a class: one for each single value, one for everything, and some found by sorting groups again and again.
fn codes(groups: &[[u16; 6]], wanted: usize) -> Vec<Code> {
    let sum = |list: &mut dyn Iterator<Item = &[u16; 6]>| {
        list.fold([0.0; 6], |s: [f64; 6], g| std::array::from_fn(|v| s[v] + g[v] as f64))
    };
    let mut codes: Vec<Code> = (0..6).map(|v| Code::new(std::array::from_fn(|u| (u == v) as u8 as f64))).collect();
    codes.push(Code::new(sum(&mut groups.iter()).map(|n| n + 1.0)));
    let fixed = codes.len();
    let mixed: Vec<&[u16; 6]> = groups.iter().filter(|g| g.iter().filter(|&&n| n > 0).count() > 1).collect();
    if mixed.is_empty() {
        return codes;
    }
    let mut random = Random::new(1);
    let cheapest = |codes: &[Code], g: &[u16; 6]| {
        (0..codes.len()).map(|c| (codes[c].cost(g), c)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
    };
    while codes.len() < wanted {
        // New ones where the present ones waste most.
        let waste: Vec<f64> = mixed.iter().map(|g| cheapest(&codes, g).0 - Code::new(g.map(f64::from)).cost(g)).collect();
        let total: f64 = waste.iter().sum();
        if total <= 0.0 {
            break;
        }
        for _ in 0..8.min(wanted - codes.len()) {
            let mut at = random.below(1 << 52) as f64 / (1u64 << 52) as f64 * total;
            let chosen = waste
                .iter()
                .position(|w| {
                    at -= w;
                    at < 0.0
                })
                .unwrap_or(0);
            codes.push(Code::new(mixed[chosen].map(f64::from)));
        }
        for _ in 0..3 {
            let mut members: Vec<Vec<&[u16; 6]>> = vec![Vec::new(); codes.len()];
            mixed.iter().for_each(|g| members[cheapest(&codes, g).1].push(g));
            for c in (fixed..codes.len()).rev() {
                if members[c].is_empty() {
                    codes.swap_remove(c);
                } else {
                    codes[c] = Code::new(sum(&mut members[c].iter().copied()));
                }
            }
        }
    }
    codes
}

#[inline(always)]
fn mix(mut x: u64) -> u64 {
    x = (x ^ x >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x = (x ^ x >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x ^ x >> 32
}

/// What the bits of a position depend on, given the seed of its table.
#[inline(always)]
fn hash(number: u64, seed: u8) -> u64 {
    mix(number.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (seed as u64) << 56 ^ seed as u64)
}

#[inline(always)]
fn start(h: u64, m: u32) -> u32 {
    (((h >> 32) * (m as u64 - 127)) >> 32) as u32
}

/// Which of the 128 bits from the start on make bit `j`.
#[inline(always)]
fn mask(h: u64, j: u32) -> u128 {
    let alpha = mix(h.wrapping_add((2 * j as u64 + 1).wrapping_mul(0xA076_1D64_78BD_642F)));
    let beta = alpha.wrapping_mul(0xE703_7ED1_A0B4_28DB) ^ alpha >> 29;
    (beta as u128) << 64 | (alpha | 1) as u128
}

/// The six bits that the first table has for a position that is not the usual value.
#[inline(always)]
fn sign(h: u64) -> u8 {
    (h.wrapping_mul(0x8EBC_6AF0_9C88_C6E3) >> 58) as u8
}

/// A solved table of bits.
#[derive(Default)]
struct Solution {
    bits: u32,
    seed: u8,
    words: Vec<u64>,
}

impl Solution {
    fn bit(&self, h: u64, j: u32) -> u8 {
        let at = start(h, self.bits);
        let (word, shift) = ((at / 64) as usize, at % 64);
        let low = self.words[word] as u128 | (self.words[word + 1] as u128) << 64;
        let window = low >> shift | if shift > 0 { (self.words[word + 2] as u128) << (128 - shift) } else { 0 };
        (window & mask(h, j)).count_ones() as u8 & 1
    }
}

/// Room for solving, used again for every block.
#[derive(Default)]
struct Solver {
    /// Number of a position, how many bits it asks for, and which.
    asked: Vec<(u64, u8, u8)>,
    order: Vec<(u32, u64, u8, u8)>,
    counts: Vec<u32>,
    rows: Vec<u128>,
    right: Vec<u8>,
}

impl Solver {
    /// Solves for the bits that are `asked`; with `signs` those of the position's own sign in place of the given ones.
    fn solve(&mut self, signs: bool) -> Solution {
        let equations: usize = self.asked.iter().map(|a| a.1 as usize).sum();
        if equations == 0 {
            return Solution::default();
        }
        let mut words = (equations + equations / 24).div_ceil(64).max(2);
        for attempt in 0.. {
            let (bits, seed) = (64 * words as u32, attempt as u8);
            if self.attempt(bits, seed, signs) {
                let mut solution = Solution { bits, seed, words: vec![0; words + 1] };
                // From the last row back: each bit follows from the ones after it.
                let mut window = 0u128;
                for i in (0..bits as usize).rev() {
                    let row = self.rows[i];
                    window <<= 1;
                    let bit = (window & row).count_ones() as u8 & 1 ^ self.right[i];
                    // A row that nothing is known of leaves its bit 0.
                    window |= row & bit as u128;
                    solution.words[i / 64] |= ((window & 1) as u64) << (i % 64);
                }
                return solution;
            }
            if attempt % 2 == 1 {
                words += (words / 128).max(1);
            }
        }
        unreachable!("longer tables are easier")
    }

    fn attempt(&mut self, bits: u32, seed: u8, signs: bool) -> bool {
        // In the order of their starts the rows are short of work, and memory is read from one end to the other.
        self.counts.clear();
        self.counts.resize(bits as usize / 64 + 2, 0);
        for &(number, ..) in &self.asked {
            self.counts[start(hash(number, seed), bits) as usize / 64 + 1] += 1;
        }
        (1..self.counts.len()).for_each(|i| self.counts[i] += self.counts[i - 1]);
        self.order.resize(self.asked.len(), (0, 0, 0, 0));
        for &(number, length, value) in &self.asked {
            let h = hash(number, seed);
            let at = start(h, bits);
            let place = &mut self.counts[at as usize / 64];
            self.order[*place as usize] = (at, h, length, if signs { sign(h) } else { value });
            *place += 1;
        }
        self.rows.clear();
        self.rows.resize(bits as usize, 0);
        self.right.clear();
        self.right.resize(bits as usize, 0);
        for &(at, h, length, value) in &self.order {
            for j in 0..length as u32 {
                let (mut at, mut row, mut right) = (at as usize, mask(h, j), value >> j & 1);
                loop {
                    let there = self.rows[at];
                    if there == 0 {
                        self.rows[at] = row;
                        self.right[at] = right;
                        break;
                    }
                    row ^= there;
                    right ^= self.right[at];
                    if row == 0 {
                        if right != 0 {
                            return false;
                        }
                        break;
                    }
                    let shift = row.trailing_zeros();
                    row >>= shift;
                    at += shift as usize;
                }
            }
        }
        true
    }
}

/// A finished block: bits and seeds of its two tables, and the words of both.
struct Block {
    sizes: [u32; 2],
    seeds: [u8; 2],
    words: Vec<u64>,
    groups: Vec<u8>,
}

fn block(dense: &Dense<impl Numbering>, first: u64, codes: &[Code], solver: &mut Solver) -> Block {
    let end = (first + BLOCK).min(dense.numbers.count());
    let values: Vec<u8> = (first..end).map(|i| dense.get(i).wrapping_sub(1)).collect();
    let groups: Vec<u8> = values.chunks(GROUP as usize).map(|group| choose(codes, &histogram(group))).collect();
    let code = |i: usize| &codes[groups[i >> GROUP_BITS] as usize];
    let asking = || values.iter().enumerate().filter(|&(_, &v)| v != ANY).map(|(i, &v)| (first + i as u64, v, code(i)));
    solver.asked.clear();
    solver.asked.extend(asking().filter(|(_, v, c)| c.r > 0 && *v != c.d).map(|(i, _, c)| (i, c.r, 0)));
    let one = solver.solve(true);
    // The usual value passes the first table now and then, and everything else always does.
    let passes = |i: u64, c: &Code| {
        let h = hash(i, one.seed);
        c.r == 0 || one.bits > 0 && (0..c.r as u32).all(|j| one.bit(h, j) == sign(h) >> j & 1)
    };
    solver.asked.clear();
    solver.asked.extend(asking().filter(|(i, _, c)| passes(*i, c)).map(|(i, v, c)| (i, c.len[v as usize], c.bits[v as usize])));
    let two = solver.solve(false);
    Block { sizes: [one.bits, two.bits], seeds: [one.seed, two.seed], words: [one.words, two.words].concat(), groups }
}

fn histogram(values: &[u8]) -> [u16; 6] {
    let mut count = [0; 6];
    values.iter().filter(|&&v| v != ANY).for_each(|&v| count[v as usize] += 1);
    count
}

fn choose(codes: &[Code], count: &[u16; 6]) -> u8 {
    (0..codes.len()).min_by(|&a, &b| codes[a].cost(count).total_cmp(&codes[b].cost(count))).unwrap() as u8
}

/// Writes a class and returns the number of bytes.
pub fn write(path: &Path, dense: &Dense, threads: usize) -> io::Result<u64> {
    write_after(path, &[], dense, threads)
}

/// The same behind some bytes that say what the values are: the file of a part, see `stream::cells`.
pub fn write_after(path: &Path, before: &[u8], dense: &Dense<impl Numbering>, threads: usize) -> io::Result<u64> {
    let count = dense.numbers.count();
    let blocks = count.div_ceil(BLOCK);
    let step = (count / GROUP / 20_000).max(1);
    let sample: Vec<[u16; 6]> = (0..count / GROUP)
        .step_by(step as usize)
        .map(|g| histogram(&(g * GROUP..(g + 1) * GROUP).map(|i| dense.get(i).wrapping_sub(1)).collect::<Vec<u8>>()))
        .collect();
    let codes = codes(&sample, 64);
    let done: Vec<Mutex<Option<Block>>> = (0..blocks).map(|_| Mutex::new(None)).collect();
    let next = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut solver = Solver::default();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(place) = done.get(i as usize) else { break };
                    *place.lock().unwrap() = Some(block(dense, i * BLOCK, &codes, &mut solver));
                }
            });
        }
    });
    let done: Vec<Block> = done.into_iter().map(|b| b.into_inner().unwrap().unwrap()).collect();
    let class = dense.numbers.class();
    let mut head = b"EQB3".to_vec();
    head.extend([class.w, class.x, class.b, class.y].map(|n| n as u8));
    head.extend((codes.len() as u32).to_le_bytes());
    head.extend((blocks as u32).to_le_bytes());
    head.push(GROUP_BITS as u8);
    head.resize(32, 0);
    for code in &codes {
        head.extend([code.r, code.d]);
        head.extend(code.bits);
        head.extend(code.len);
    }
    head.resize(head.len().next_multiple_of(16), 0);
    let mut at = 0u32;
    for block in &done {
        head.extend([at, block.sizes[0], block.sizes[1]].map(u32::to_le_bytes).concat());
        head.extend([block.seeds[0], block.seeds[1], 0, 0]);
        at = at.checked_add(block.words.len() as u32).ok_or_else(|| io::Error::other("more than 32 GB in a class"))?;
    }
    done.iter().for_each(|block| head.extend(&block.groups));
    head.resize(head.len().next_multiple_of(8), 0);
    // Under another name until it is whole: a file that is there is good.
    let draft = path.with_extension("part");
    let mut out = io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&draft)?);
    out.write_all(before)?;
    out.write_all(&head)?;
    for word in done.iter().flat_map(|b| &b.words) {
        out.write_all(&word.to_le_bytes())?;
    }
    out.into_inner()?.sync_all()?;
    std::fs::rename(&draft, path)?;
    Ok((before.len() + head.len()) as u64 + 8 * at as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stream::Solved;

    #[test]
    fn a_written_file_is_read_again() {
        let folder = std::env::temp_dir().join(format!("men-pack-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (own, enemy, kind) in [(3, 2, 0), (2, 3, 1), (2, 2, 2), (3, 1, 3)] {
            let dense = Dense::new(own, enemy);
            let mut random = Random::new(kind);
            for i in 0..dense.numbers.count() {
                let value = match kind {
                    0 => random.below(7) as u8, // all alike
                    1 => {
                        if random.chance(0.03) {
                            1 + random.below(6) as u8
                        } else {
                            4
                        }
                    } // almost always the same
                    2 => 6,
                    _ => {
                        if i / 5000 % 2 == 0 {
                            0
                        } else {
                            1 + (i / 700 % 3) as u8
                        }
                    } // whole stretches
                };
                dense.set(i, value);
            }
            let path = folder.join(format!("{}.eq2", dense.numbers.class));
            let size = write(&path, &dense, 2).unwrap();
            assert_eq!(size, std::fs::metadata(&path).unwrap().len());
            let solved = Solved::open(&folder).unwrap();
            let table = solved.table(&dense.numbers.class).unwrap();
            table.check().unwrap();
            for i in (0..dense.numbers.count()).filter(|&i| dense.get(i) != 0) {
                assert_eq!(table.value(i), dense.get(i) - 1, "{own} against {enemy}, number {i}");
            }
            std::fs::remove_file(&path).unwrap();
        }
        std::fs::remove_dir(&folder).unwrap();
    }
}
