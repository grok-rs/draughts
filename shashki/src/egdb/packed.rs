//! Packed table file: the values of a raw file in less space, read in place.
//!
//! The positions are cut into blocks of 256. Neighbours differ only in king
//! moves, so most blocks hold few distinct values. A block lists them, and
//! stores for each position only a code: the place of its value in the list.
//!
//! ```text
//! header   64 bytes: magic with version, then the number of pieces
//! groups   for every 4096 blocks, where the first of them starts: u64
//! offsets  for every block, where it starts after the first of its group: u32
//! blocks   the number of distinct values, the values, 256 codes
//! ```
//!
//! A code has 0, 1, 2, 4 or 8 bits, the least that fits; the first position
//! has the lowest bits of a byte. Numbers are little-endian. A probe is the
//! index computation of the raw file and five loads, four when a block has
//! one value.

use super::map::Map;
use super::{HEADER, header};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

const MAGIC: [u8; 8] = *b"SHTP0001";
const BLOCK: usize = 256;
const GROUP: usize = 4096;

fn packed_header(pieces: usize) -> [u8; HEADER] {
    let mut h = header(pieces);
    h[..8].copy_from_slice(&MAGIC);
    h
}

#[inline(always)]
fn code_bits(distinct: usize) -> usize {
    match distinct {
        0..=1 => 0,
        2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    }
}

pub struct Packed {
    map: Map,
    /// Where the offsets and the blocks start in the file.
    offsets: usize,
    blocks: usize,
}

impl Packed {
    /// Opens the file of a table with this many positions.
    pub fn open(path: &Path, pieces: usize, positions: usize) -> io::Result<Packed> {
        let count = positions.div_ceil(BLOCK);
        let offsets = HEADER + 8 * count.div_ceil(GROUP);
        let packed = Packed { map: Map::open(path)?, offsets, blocks: offsets + 4 * count };
        let bytes = packed.map.bytes();
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "not a valid table file");
        if bytes.len() <= packed.blocks || bytes[..HEADER] != packed_header(pieces) {
            return Err(invalid());
        }
        // A file that was cut short does not end with its last block.
        let last = packed.block(count - 1);
        let distinct = *bytes.get(last).ok_or_else(invalid)? as usize;
        if last + 1 + distinct + BLOCK * code_bits(distinct) / 8 != bytes.len() {
            return Err(invalid());
        }
        Ok(packed)
    }

    /// Checks that every block starts where the one before it ends. [`Packed::open`] does not, because this reads
    /// a byte of every block, so nearly all pages of a large file.
    pub fn check(&self) -> io::Result<()> {
        let bytes = self.map.bytes();
        let mut end = self.blocks;
        for number in 0..(self.blocks - self.offsets) / 4 {
            let start = self.block(number);
            let Some(&distinct) = bytes.get(start).filter(|_| start == end) else {
                let error = format!("damaged: block {number} starts at byte {start}, not at byte {end}");
                return Err(io::Error::new(io::ErrorKind::InvalidData, error));
            };
            let distinct = distinct as usize;
            end = start + 1 + distinct + BLOCK * code_bits(distinct) / 8;
        }
        Ok(())
    }

    #[inline(always)]
    fn block(&self, number: usize) -> usize {
        let bytes = self.map.bytes();
        let (group, offset) = (HEADER + 8 * (number / GROUP), self.offsets + 4 * number);
        let group = u64::from_le_bytes(bytes[group..group + 8].try_into().unwrap());
        let offset = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        // Damage can make the sum too large. What is read there is checked, so it only has to be the same in every build.
        self.blocks.wrapping_add(group as usize).wrapping_add(offset as usize)
    }

    /// The value of a position by its number in the raw file.
    #[inline(always)]
    pub fn get(&self, position: usize) -> u8 {
        let bytes = self.map.bytes();
        let block = self.block(position / BLOCK);
        let distinct = bytes[block] as usize;
        let bits = code_bits(distinct);
        if bits == 0 {
            return bytes[block + 1];
        }
        let at = position % BLOCK * bits;
        let code = (bytes[block + 1 + distinct + at / 8] >> (at % 8)) as usize & ((1 << bits) - 1);
        bytes[block + 1 + code]
    }
}

/// Writes the values of a raw table as a packed file.
pub fn write(values: &[u8], pieces: usize, path: &Path) -> io::Result<()> {
    let count = values.len().div_ceil(BLOCK);
    let mut groups = Vec::with_capacity(8 * count.div_ceil(GROUP));
    let mut offsets = Vec::with_capacity(4 * count);
    let mut file = BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
    // The blocks go first, because only they tell where each one starts.
    file.seek(SeekFrom::Start((HEADER + groups.capacity() + offsets.capacity()) as u64))?;
    let (mut at, mut group) = (0u64, 0u64);
    for (number, block) in values.chunks(BLOCK).enumerate() {
        if number % GROUP == 0 {
            group = at;
            groups.extend(at.to_le_bytes());
        }
        offsets.extend(((at - group) as u32).to_le_bytes());
        let (mut list, mut distinct, mut code_of) = ([0u8; BLOCK], 0, [None; 256]);
        for &value in block {
            if code_of[value as usize].is_none() {
                code_of[value as usize] = Some(distinct as u8);
                list[distinct] = value;
                distinct += 1;
            }
        }
        assert!(distinct < 256, "a table has fewer values than a byte can count");
        let bits = code_bits(distinct);
        let mut codes = [0u8; BLOCK];
        for (i, &value) in block.iter().enumerate() {
            codes[i * bits / 8] |= code_of[value as usize].unwrap() << (i * bits % 8);
        }
        file.write_all(&[distinct as u8])?;
        file.write_all(&list[..distinct])?;
        file.write_all(&codes[..BLOCK * bits / 8])?;
        at += (1 + distinct + BLOCK * bits / 8) as u64;
    }
    file.seek(SeekFrom::Start(0))?;
    file.write_all(&packed_header(pieces))?;
    file.write_all(&groups)?;
    file.write_all(&offsets)?;
    file.into_inner()?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::super::build::run;
    use super::super::index::Balance;
    use super::super::{file_name, packed_name};
    use super::*;

    #[test]
    fn every_position_reads_back_and_damage_is_noticed() {
        // Blocks of every code width, more than one group, and a short last block.
        let mut values = Vec::new();
        for block in 0..GROUP + 9 {
            let distinct = [1, 2, 3, 4, 5, 16, 17, 63, 255][block % 9];
            values.extend((0..BLOCK).map(|i| ((i * 7 + block) % distinct + block % 2) as u8));
        }
        values.truncate(values.len() - 100);
        let path = std::env::temp_dir().join(format!("shashki-packed-{}", std::process::id()));
        write(&values, 4, &path).unwrap();
        let packed = Packed::open(&path, 4, values.len()).unwrap();
        assert!((0..values.len()).all(|i| packed.get(i) == values[i]));
        drop(packed);

        assert!(Packed::open(&path, 5, values.len()).is_err());
        assert!(Packed::open(&path, 4, values.len() + BLOCK).is_err());
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        assert!(Packed::open(&path, 4, values.len()).is_err());
        std::fs::write(&path, &bytes[..HEADER]).unwrap();
        assert!(Packed::open(&path, 4, values.len()).is_err());
        std::fs::write(&path, [&bytes[..], &[0]].concat()).unwrap();
        assert!(Packed::open(&path, 4, values.len()).is_err());
        let magic_of_a_raw_file = header(4);
        std::fs::write(&path, [&magic_of_a_raw_file, &bytes[HEADER..]].concat()).unwrap();
        assert!(Packed::open(&path, 4, values.len()).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn verify_names_the_file_and_the_block_where_the_index_is_damaged() {
        let dir = std::env::temp_dir().join(format!("shashki-damaged-tables-{}", std::process::id()));
        let tables = |words: &str| {
            let words = words.split(' ').chain(["--tables", dir.to_str().unwrap()]);
            run(&words.map(String::from).collect::<Vec<_>>())
        };
        tables("build --pieces 4").unwrap();
        tables("pack --pieces 4").unwrap();
        tables("verify --samples 1000").unwrap();

        let path = packed_name(&dir, 4);
        let mut bytes = std::fs::read(&path).unwrap();
        let count = Balance::all(4).iter().map(Balance::size).sum::<usize>().div_ceil(BLOCK);
        let offsets = HEADER + 8 * count.div_ceil(GROUP);
        let blocks = offsets + 4 * count;
        // With the raw file beside it, and alone.
        for raw in [true, false] {
            if !raw {
                std::fs::remove_file(file_name(&dir, 4)).unwrap();
            }
            // Both ends of a group start and of an offset, and the length of the first block.
            for (at, block) in [(HEADER + 8, GROUP), (HEADER + 15, GROUP), (offsets + 28, 7), (offsets + 31, 7), (blocks, 1)] {
                bytes[at] ^= 1;
                std::fs::write(&path, &bytes).unwrap();
                let said = tables("verify --samples 0").map_or_else(|e| e.to_string(), |()| "no damage".into());
                let named = said.contains("4.pak: damaged: ") && said.contains(&format!(" block {block} "));
                assert!(named, "byte {at}, raw file {raw}: {said}");
                bytes[at] ^= 1;
            }
            // A group start that is too large to be added to.
            let group = bytes[HEADER + 8..HEADER + 16].to_vec();
            bytes[HEADER + 8..HEADER + 16].fill(0xFF);
            std::fs::write(&path, &bytes).unwrap();
            let said = tables("verify --samples 0").unwrap_err().to_string();
            assert!(said.contains("4.pak: damaged: ") && said.contains(&format!(" block {GROUP} ")), "{said}");
            bytes[HEADER + 8..HEADER + 16].copy_from_slice(&group);
            std::fs::write(&path, &bytes).unwrap();
        }
        tables("verify --samples 1000").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
