//! Random positions of the tables, every position of a class with the same chance.

use crate::cells::Split;
use crate::chunk::{Chunk, Source};
use crate::class::{Class, Drawer};
use crate::random::{Random, Weighted};
use crate::rules::{Boards, Pos};
use crate::table::{Table, values};
use crate::{OPEN, Solved};

/// How many positions there shall be with each number of pieces.
#[derive(Clone, Debug)]
pub struct Pieces {
    /// Relative, 0 for none at all.
    pub weights: [f64; 25],
    /// Whether `weights` are shares, or only say which numbers are allowed.
    pub shares: bool,
}

impl Pieces {
    /// `7-9`: only these, as they come. `7:40,8:34,9:26`: in these shares.
    pub fn parse(text: &str) -> Result<Pieces, String> {
        let mut found = Pieces { weights: [0.0; 25], shares: text.contains(':') };
        let number = |t: &str| {
            t.trim().parse::<usize>().ok().filter(|n| (2..=24).contains(n)).ok_or_else(|| format!("not a number of pieces: {t}"))
        };
        for part in text.split(',') {
            if let Some((n, share)) = part.split_once(':') {
                found.weights[number(n)?] = share
                    .trim()
                    .parse()
                    .ok()
                    .filter(|s: &f64| *s >= 0.0 && s.is_finite())
                    .ok_or(format!("not a share: {share}"))?;
            } else {
                let (from, to) = part.split_once('-').unwrap_or((part, part));
                found.weights[number(from)?..=number(to)?].fill(1.0);
            }
        }
        Ok(found)
    }
}

/// Candidates that are drawn and looked up together.
const TRIES: usize = 256;

struct Kind<'a> {
    class: Class,
    /// A file with the whole class, whose numbers the drawer knows, or any part of it.
    table: &'a Table,
    /// For a class in parts.
    split: Option<&'a Split>,
    drawer: Drawer,
    /// Share of all positions that can be used: with a move, without a capture and with a value that is not open.
    good: f64,
}

pub struct Classes<'a> {
    kinds: Vec<Kind<'a>>,
    which: Weighted,
    seed: u64,
}

impl<'a> Classes<'a> {
    /// `weight`: how many positions of a class there shall be, given how many can be used.
    pub fn new(
        solved: &'a Solved,
        pieces: &Pieces,
        seed: u64,
        weight: impl Fn(&Class, f64) -> f64,
    ) -> Result<Classes<'a>, String> {
        let (mut kinds, mut weights) = (Vec::new(), Vec::new());
        let mut random = Random::new(1);
        for class in solved.classes() {
            if pieces.weights[class.pieces() as usize] == 0.0 {
                continue;
            }
            let split = solved.split(&class);
            let Some(table) = split.map_or(solved.table(&class), |s| s.parts().next()) else { continue };
            let mut kind = Kind { class, table, split, drawer: Drawer::new(&class), good: 1.0 };
            let (mut found, mut tried) = (0, 0);
            while tried < 8192 || tried < 1 << 20 && found == 0 {
                kind.some(TRIES, &mut random, |_, _| found += 1);
                tried += TRIES;
            }
            kind.good = found as f64 / tried as f64;
            let w = if found == 0 { 0.0 } else { weight(&class, class.parts()[25] as f64 * kind.good) };
            if w > 0.0 {
                weights.push(w);
                kinds.push(kind);
            }
        }
        if pieces.shares {
            for n in 2..25 {
                let of_n: Vec<usize> = (0..kinds.len()).filter(|&i| kinds[i].class.pieces() == n).collect();
                let sum: f64 = of_n.iter().map(|&i| weights[i]).sum();
                of_n.iter().for_each(|&i| weights[i] *= pieces.weights[n as usize] / sum);
            }
        }
        if kinds.is_empty() {
            return Err("no table holds a position of the wanted kind".into());
        }
        Ok(Classes { which: Weighted::new(&weights), kinds, seed })
    }
}

impl Kind<'_> {
    /// Draws `tries` candidates, 256 at most, and gives the good ones to `f`.
    #[inline(always)]
    fn some(&self, tries: usize, random: &mut Random, mut f: impl FnMut(&Pos, u8)) {
        let (mut boards, mut number) = (Boards::<{ TRIES / 8 }>::new(), [0; TRIES]);
        for (i, number) in number[..tries].iter_mut().enumerate() {
            let (p, n) = self.drawer.draw(random);
            *number = n;
            boards.set(i, &p);
        }
        let mut found = [0; TRIES];
        let mut asked = [(self.table, 0); TRIES];
        let mut n = 0;
        for i in 0..tries.div_ceil(8) {
            let (captures, quiets) = boards.moves(i, self.class.x > 0);
            // A place without a candidate is an empty board and has no move.
            let mut good = quiets & !captures;
            while good != 0 {
                let at = 8 * i + good.trailing_zeros() as usize;
                good &= good - 1;
                found[n] = at;
                asked[n] = self.split.map_or((self.table, number[at]), |s| s.place(&boards.get(at)));
                n += 1;
            }
        }
        let mut value = [0; TRIES];
        values(&asked[..n], &mut value[..n]);
        for (&at, &value) in found[..n].iter().zip(&value) {
            if value != OPEN {
                f(&boards.get(at), value);
            }
        }
    }
}

impl Source for Classes<'_> {
    fn fill(&self, number: u64, chunk: &mut Chunk) {
        let mut random = Random::new(self.seed ^ number << 32);
        let mut wanted = vec![0; self.kinds.len()];
        (0..chunk.room()).for_each(|_| wanted[self.which.draw(&mut random)] += 1);
        for (kind, mut wanted) in self.kinds.iter().zip(wanted) {
            while wanted > 0 {
                let tries = (wanted as f64 / kind.good * 1.05) as usize + 4;
                kind.some(tries.min(TRIES), &mut random, |p, value| {
                    if wanted > 0 && chunk.push(p, value) {
                        wanted -= 1;
                    }
                });
            }
        }
    }
}

/// The weights of classes from a text: own men, own kings, enemy men, enemy kings, weight in every line; `#` begins a comment.
pub fn weights(text: &str) -> Result<Vec<(Class, f64)>, String> {
    let lines = text.lines().map(|l| l.split('#').next().unwrap().trim()).filter(|l| !l.is_empty());
    lines
        .map(|line| {
            let mut words = line.split_whitespace();
            let mut count = || words.next().and_then(|w| w.parse::<u32>().ok()).ok_or(format!("strange line: {line}"));
            let class = Class { w: count()?, x: count()?, b: count()?, y: count()? };
            let weight =
                words.next().and_then(|w| w.parse().ok()).filter(|w: &f64| *w >= 0.0).ok_or(format!("strange weight: {line}"))?;
            Ok((class, weight))
        })
        .collect()
}
