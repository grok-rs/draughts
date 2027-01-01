//! Forms of positions outside: FEN (`W:Wa1,Kc3:Bh8`) and the boards of our collection.

use crate::rules::Pos;

/// Square of the paper (White to move) from file and row, both from 0.
const fn paper_square(file: u32, row: u32) -> u32 {
    4 * row + file / 2
}

/// Square of our engine, see `main/shashki/src/bitboard.rs`.
const fn engine_square(file: u32, row: u32) -> u32 {
    (28 + (file + row) / 2 + 7 * ((row + 8 - file) / 2) + 4) & 31
}

/// `FROM_ENGINE[i][b]`: the squares of byte `i` of a board of the engine, in our numbering.
static FROM_ENGINE: [[u32; 256]; 4] = {
    let mut to = [0; 32];
    let mut row = 0;
    while row < 8 {
        let mut file = row & 1;
        while file < 8 {
            to[engine_square(file, row) as usize] = paper_square(file, row);
            file += 2;
        }
        row += 1;
    }
    let mut t = [[0; 256]; 4];
    let mut i = 0;
    while i < 32 {
        let mut b = 0;
        while b < 256 {
            if b >> (i % 8) & 1 != 0 {
                t[i / 8][b] |= 1 << to[i];
            }
            b += 1;
        }
        i += 1;
    }
    t
};

/// A set of squares of our engine in the numbering of the paper, both from White's side.
#[inline(always)]
pub fn from_engine(b: u32) -> u32 {
    let [a, b, c, d] = b.to_le_bytes();
    FROM_ENGINE[0][a as usize] | FROM_ENGINE[1][b as usize] | FROM_ENGINE[2][c as usize] | FROM_ENGINE[3][d as usize]
}

/// `TO_ENGINE[i][b]`: the squares of byte `i` of a board of ours in the numbering of the engine.
static TO_ENGINE: [[u32; 256]; 4] = {
    let mut t = [[0; 256]; 4];
    let mut i = 0;
    while i < 32 {
        let to = FROM_ENGINE[i / 8][1 << (i % 8)];
        let ours = to.trailing_zeros() as usize;
        let mut b = 0;
        while b < 256 {
            if b >> (ours % 8) & 1 != 0 {
                t[ours / 8][b] |= 1 << i;
            }
            b += 1;
        }
        i += 1;
    }
    t
};

/// The way back from `from_engine`.
#[inline(always)]
pub fn to_engine(b: u32) -> u32 {
    let [a, b, c, d] = b.to_le_bytes();
    TO_ENGINE[0][a as usize] | TO_ENGINE[1][b as usize] | TO_ENGINE[2][c as usize] | TO_ENGINE[3][d as usize]
}

/// The position of a record of the collection: `white`, `black`, `kings`, the side to move being White.
#[inline(always)]
pub fn from_record(r: &[u8]) -> Pos {
    let word = |i: usize| u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]]);
    Pos { own: from_engine(word(0)), enemy: from_engine(word(4)), kings: from_engine(word(8)) }
}

/// `W:Wa1,Kc3:Bh8`, with an optional draw counter at the end that is ignored.
pub fn parse(text: &str) -> Result<Pos, String> {
    let mut fields = text.trim().trim_end_matches('.').split(':');
    let white_moves = match fields.next().map(str::trim) {
        Some("W" | "w") => true,
        Some("B" | "b") => false,
        other => return Err(format!("bad side to move: {other:?}")),
    };
    let (mut sides, mut kings) = ([0u32; 2], 0);
    for field in fields.map(str::trim).filter(|f| !f.is_empty()) {
        let side = match field.as_bytes()[0] {
            b'W' | b'w' => 0,
            b'B' | b'b' => 1,
            c if c.is_ascii_digit() => continue,
            _ => return Err(format!("bad field: {field}")),
        };
        for item in field[1..].split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let name = item.strip_prefix(['K', 'k']);
            let king = name.is_some();
            let bit = match name.unwrap_or(item).as_bytes() {
                &[f, r] => {
                    let (f, r) = (f.to_ascii_lowercase().wrapping_sub(b'a') as u32, r.wrapping_sub(b'1') as u32);
                    if f > 7 || r > 7 || (f + r) % 2 != 0 {
                        return Err(format!("bad square: {item}"));
                    }
                    1 << paper_square(f, r)
                }
                _ => return Err(format!("bad square: {item}")),
            };
            if (sides[0] | sides[1]) & bit != 0 {
                return Err(format!("square used twice: {item}"));
            }
            sides[side] |= bit;
            if king {
                kings |= bit;
            }
        }
    }
    let p = if white_moves {
        Pos { own: sides[0], enemy: sides[1], kings }
    } else {
        Pos { own: sides[1].reverse_bits(), enemy: sides[0].reverse_bits(), kings: kings.reverse_bits() }
    };
    if p.is_valid() { Ok(p) } else { Err("a man on its last row, or more than 12 pieces a side".into()) }
}

/// The text of a position, White to move.
pub fn show(p: &Pos) -> String {
    let list = |set: u32| {
        let name = |s: u32| {
            let king = if p.kings >> s & 1 != 0 { "K" } else { "" };
            format!("{king}{}{}", (b'a' + (2 * (s % 4) + (s / 4) % 2) as u8) as char, s / 4 + 1)
        };
        (0..32).filter(|s| set >> s & 1 != 0).map(name).collect::<Vec<_>>().join(",")
    };
    format!("W:W{}:B{}", list(p.own), list(p.enemy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_of_the_engine_and_back() {
        let mut seen = 0;
        for i in 0..32 {
            assert_eq!(to_engine(from_engine(1 << i)), 1 << i);
            seen |= from_engine(1 << i);
            // The engine turns the board by reversing its bits, as the paper does.
            assert_eq!(from_engine((1u32 << i).reverse_bits()), from_engine(1 << i).reverse_bits());
        }
        assert_eq!(seen, u32::MAX);
        let mut random = crate::random::Random::new(6);
        (0..1000)
            .map(|_| random.bits() as u32)
            .for_each(|b| assert_eq!((to_engine(from_engine(b)), from_engine(to_engine(b))), (b, b)));
    }

    #[test]
    fn texts_and_records() {
        let p = parse("W:Wa1,Kc3:Bh8").unwrap();
        assert_eq!(p, Pos { own: 1 | 1 << 9, enemy: 1 << 31, kings: 1 << 9 });
        assert_eq!(show(&p), "W:Wa1,Kc3:Bh8");
        // The same, turned: Black moves.
        assert_eq!(parse("B:Wa1:Bh8,Kf6").unwrap(), p);
        // a1 is 28, c3 is 30 and h8 is 3 in our engine.
        let mut r = [0u8; 16];
        r[0..4].copy_from_slice(&(1u32 << 28 | 1 << 30).to_le_bytes());
        r[4..8].copy_from_slice(&(1u32 << 3).to_le_bytes());
        r[8..12].copy_from_slice(&(1u32 << 30).to_le_bytes());
        assert_eq!(from_record(&r), p);
        assert!(parse("W:Wa8:Bh8").is_err() && parse("W:Wa2:Bh8").is_err() && parse("W:Wh8:Ba7").is_err());
    }
}
