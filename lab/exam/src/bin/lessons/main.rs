//! Labels for the lessons on endings of `lab/lessons.py`, from endings solved to the end of the game.
//!
//! ```text
//! lessons lost TABLES TEACHER HELD OUT BOARDS PAIRS     how long lost endings last, for a network that plays everything
//! lessons ends PIECES OUT PER_MILLION FAMILIES          all endings, for the second network, see `ends.rs`
//! ```
//!
//! `lost` writes files of records as selfplay does, their score being what the network should say. `all.bin` and
//! `held.bin`: the boards of `selfplay teacher TABLES TEACHER HELD SEED PERCENT --distance` with new labels. `lost.bin`:
//! BOARDS random boards of the endings in `SHARES`. `pairs.bin`: PAIRS times two records, the boards after two moves of one
//! won or lost position. `lost-held.bin` and `pairs-held.bin`: a few more of both to judge by.
mod ends;
mod solver;
use shashki::bitboard::{RANK_1, RANK_8};
use shashki::board::White;
use shashki::egdb::Outcome;
use shashki::movegen::{has_capture, has_quiet};
use shashki::{Board, Color, Position, Tables};
use solver::{Book, Material, Value};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// Percent of the boards by material: where the defence was weak.
const SHARES: [(&str, usize); 7] =
    [("KKM-KM", 30), ("KMM-KM", 25), ("KKK-KM", 15), ("KKM-K", 10), ("KMM-K", 10), ("KKM-KK", 5), ("KMM-KK", 5)];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        (((mix(self.0) >> 32) * n as u64) >> 32) as usize
    }
    /// One of `items`, by their weights.
    fn pick<T: Copy>(&mut self, items: &[(T, f64)]) -> T {
        let mut x = self.below(1 << 32) as f64 / (1u64 << 32) as f64 * items.iter().map(|i| i.1).sum::<f64>();
        let found = items.iter().find(|i| {
            x -= i.1;
            x < 0.0
        });
        found.or(items.last()).expect("no items").0
    }
    /// A board of one of these endings, either side to move.
    fn start(&mut self, shares: &[(Material, f64)]) -> Board {
        let (m, turned) = (self.pick(shares), self.below(2) == 0);
        self.board(&if turned { m.turned() } else { m })
    }
    fn board(&mut self, m: &Material) -> Board {
        let mut b = Board { white: 0, black: 0, kings: 0 };
        for (count, white, king) in [(m.wm, true, false), (m.wk, true, true), (m.bm, false, false), (m.bk, false, true)] {
            for _ in 0..count {
                let taken = b.occupied()
                    | if king {
                        0
                    } else if white {
                        RANK_8
                    } else {
                        RANK_1
                    };
                let bit = std::iter::repeat_with(|| 1 << self.below(32)).find(|bit| taken & bit == 0).expect("endless");
                *(if white { &mut b.white } else { &mut b.black }) |= bit;
                b.kings |= if king { bit } else { 0 };
            }
        }
        b
    }
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The board as the side to move sees it, who is White in every record.
fn seen(p: &Position) -> Board {
    if p.side == Color::White { p.board } else { p.board.flipped() }
}

/// White, to move, has no capture, and a move: what a network is asked about.
fn quiet(b: &Board) -> bool {
    !has_capture::<White>(b) && has_quiet::<White>(b)
}

/// The boards after the moves of White, as Black sees them.
fn children(b: &Board) -> impl Iterator<Item = Board> {
    let p = Position { board: *b, side: Color::White, quiet_plies: 0 };
    p.legal_moves().into_iter().map(move |m| seen(&p.make(m)))
}

/// A record of `lab/harness.py`.
fn record(b: &Board, score: i16, visited: u8) -> [u8; 16] {
    let mut r = [0; 16];
    for (i, word) in [b.white, b.black, b.kings].into_iter().enumerate() {
        r[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
    }
    r[12..14].copy_from_slice(&score.to_le_bytes());
    (r[14], r[15]) = (score.signum() as u8, visited);
    r
}

fn create(folder: &str, name: &str) -> std::io::Result<BufWriter<File>> {
    Ok(BufWriter::with_capacity(1 << 20, File::create(Path::new(folder).join(name))?))
}

/// What a won position is worth to the winner, in points of which 100 are 73%: 0.7 of its length, 97% one ply from the end
/// and 70% from 60 plies on, and 0.3 of the points that a person who slips would make.
fn worth(v: Value) -> i16 {
    let length = 0.97 - 0.27 * (v.win.clamp(1, 60) - 1) as f64 / 59.0;
    let p = 0.7 * length + 0.3 * (1.0 - v.chance as f64 / 2.0);
    (100.0 * (p / (1.0 - p)).ln()).round() as i16
}

/// The score of a board for White, to move, if it is drawn or among the solved ones.
fn score(book: &Book, b: &Board) -> Option<i16> {
    if let Some(v) = book.won(b, Color::White) {
        return Some(worth(v));
    }
    if let Some(v) = book.won(&b.flipped(), Color::Black) {
        return Some(-worth(v));
    }
    matches!(outcome(book, b), Outcome::Draw).then_some(0)
}

fn outcome(book: &Book, b: &Board) -> Outcome {
    let p = Position { board: *b, side: Color::White, quiet_plies: 0 };
    book.tables.as_ref().and_then(|t| t.outcome(&p)).expect("tables for as many pieces")
}

fn lost(args: &[String]) -> std::io::Result<()> {
    let [tables, teacher, held, out, boards, pairs] = args else { panic!("see the head of lessons/main.rs") };
    let (boards, pairs): (usize, usize) = (boards.parse().expect("BOARDS"), pairs.parse().expect("PAIRS"));
    let given = [(std::fs::read(teacher)?, "all.bin"), (std::fs::read(held)?, "held.bin")];
    let tables = Tables::open(tables)?;
    let mut shares: Vec<(Material, f64)> = SHARES.iter().map(|&(m, share)| (Material::parse(m), share as f64)).collect();
    shares.retain(|(m, _)| m.pieces() <= tables.max_pieces() as usize);
    let book = Book::solve(&shares.iter().map(|x| x.0).collect::<Vec<_>>(), Some(tables));

    for (data, name) in given {
        let (mut to, mut solved) = (create(out, name)?, 0);
        for r in data.as_chunks::<16>().0 {
            let word = |i: usize| u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]]);
            let b = Board { white: word(0), black: word(4), kings: word(8) };
            let found = score(&book, &b);
            solved += usize::from(found.is_some_and(|s| s != 0));
            // Not solved: 95% to 68% by the plies to the next capture or man move.
            let near = |t: u32| 75 + (30 - t.clamp(1, 30) as i16) * 225 / 29;
            let score = found.unwrap_or_else(|| match outcome(&book, &b) {
                Outcome::Win(t) => near(t),
                Outcome::Draw => 0,
                Outcome::Loss(t) => -near(t),
            });
            to.write_all(&record(&b, score, 0))?;
        }
        to.flush()?;
        println!("{name}: {} boards, the end of the game known for {solved} of them", data.len() / 16);
    }

    for (name, count, seed) in [("lost.bin", boards, 11), ("lost-held.bin", boards / 45, 12)] {
        let (mut to, mut rng, mut done) = (create(out, name)?, Rng(seed), 0);
        while done < count {
            let b = rng.start(&shares);
            if quiet(&b)
                && let Some(score) = score(&book, &b)
            {
                to.write_all(&record(&b, score, 0))?;
                done += 1;
            }
        }
        to.flush()?;
        println!("{name}: {count} boards");
    }

    for (name, count, seed) in [("pairs.bin", pairs, 13), ("pairs-held.bin", pairs / 30, 14)] {
        let (mut to, mut rng, mut done) = (create(out, name)?, Rng(seed), 0);
        while done < count {
            let b = rng.start(&shares);
            // Moves that give the win away are left out: the length says nothing about them.
            let Some(sign) = score(&book, &b).map(i16::signum).filter(|&s| s != 0 && quiet(&b)) else { continue };
            let next = children(&b).filter(quiet).filter_map(|c| Some((c, score(&book, &c).filter(|s| s.signum() == -sign)?)));
            let mut next: Vec<(Board, i16)> = next.collect();
            if next.len() < 2 {
                continue;
            }
            for _ in 0..2 {
                let (b, score) = next.swap_remove(rng.below(next.len()));
                to.write_all(&record(&b, score, 0))?;
            }
            done += 1;
        }
        to.flush()?;
        println!("{name}: {count} pairs");
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((command, rest)) if command == "lost" => lost(rest),
        Some((command, rest)) if command == "ends" => ends::write(rest),
        _ => panic!("see the head of lessons/main.rs"),
    }
}
