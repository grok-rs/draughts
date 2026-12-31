//! `lessons ends PIECES OUT PER_MILLION FAMILIES`: what the second network of champion 6 learns from, all endings of 2 to
//! PIECES pieces solved to the end of the game.
//!
//! The score of a record is a code: `a` if the side to move wins in `a` plies, `-(a + 1)` if it loses in `a`, 0 for a draw.
//!
//! * `boards.bin`: of all quiet boards so many in a million, one material after the other as `materials.txt` lists them, with
//!   the number of boards, of those held apart, and the weight that lessons should give the material;
//! * `families.bin`: positions whose moves differ in value, 40% won, 40% lost and 20% drawn. First the position, with
//!   `visited` 2, then the boards after its moves, with 1 where a network is not asked: a capture is due or the game is over;
//! * `held.bin`, `held-families.bin`: the same for the set-ups of men that are held apart to judge by, 2% of all.
//!
//! Half of the families are random, half come from walks: from a random board the game goes on with the best move, or in 30%
//! with any, so that set-ups to which play leads come more often.
use super::{Rng, children, create, mix, quiet, record};
use crate::solver::{Book, Material, parallel};
use shashki::bitboard::{Bits, FILE_OF, RANK_OF, square};
use shashki::{Board, Color};
use std::io::Write;

/// How often games of the engine had these materials, in percent of 243,238 positions of 2 to 5 pieces, whoever was to
/// move. The others: never.
const SHARES: &str = "MMM-MM 15.83 KMM-KM 14.42 MM-MM 8.44 KM-K 8.3 KM-KM 6.64 KMM-K 6.41 MMM-KM 5.11 KK-K 3.72 KMM-MM 3.66 \
    KM-MM 3.06 K-K 2.83 KKM-K 2.51 KKM-KM 2.48 KK-KM 2.34 MM-M 1.99 KKM-KK 1.82 KMM-KK 1.61 MMM-K 1.56 MM-K 1.34 KK-KK 1.14 \
    KM-M 0.98 MMM-M 0.79 KKK-KK 0.78 KKK-K 0.51 M-M 0.3 KMM-M 0.28 KKK-KM 0.25 K-M 0.23 KK-MM 0.13 MMM-KK 0.11 KKM-MM 0.11 \
    MMMM-K 0.11 KK-M 0.09 KMMM-K 0.06 MMMM-M 0.03 KKM-M 0.02 KKMM-K 0.01";
const HELD_PERMILLE: u64 = 20;
/// Percent of the families in which the side to move wins, loses and draws. By chance three of four would be drawn.
const KINDS: [usize; 3] = [40, 40, 20];
/// Families that one processor makes at a time.
const BATCH: usize = 2000;

fn code(book: &Book, b: &Board) -> i16 {
    if let Some(v) = book.won(b, Color::White) {
        return v.win.into();
    }
    book.won(&b.flipped(), Color::Black).map_or(0, |v| -i16::from(v.win) - 1)
}

fn kind(code: i16) -> usize {
    match code {
        0 => 2,
        1.. => 0,
        _ => 1,
    }
}

/// Whether a board is held apart: by its men, whoever is to move, and without men by its kings, mirrored ones being the same.
fn held(b: &Board) -> bool {
    let key = |white: u32, black: u32| (white as u64) << 32 | black as u64;
    let men = !b.kings;
    let least = if b.occupied() & men != 0 {
        let f = b.flipped();
        key(b.white & men, b.black & men).min(key(f.white & !f.kings, f.black & !f.kings))
    } else {
        // Mirrored at the diagonal a1-h8, or at h2-b8 and so on.
        let mirrored = |x: u32, other: bool| {
            let at = |s: u32| (FILE_OF[s as usize] as u32, RANK_OF[s as usize] as u32);
            Bits(x).map(at).fold(0, |to, (f, r)| to | 1 << if other { square(7 - r, 7 - f) } else { square(r, f) })
        };
        let of = |w: u32, b: u32| key(w, b).min(key(mirrored(w, false), mirrored(b, false)));
        of(b.white, b.black).min(of(mirrored(b.white, true), mirrored(b.black, true)))
    };
    mix(least.wrapping_add(0x9E37_79B9_7F4A_7C15)) % 1000 < HELD_PERMILLE
}

/// The records of a quiet board and its moves, if those that a network is asked about differ in value.
fn family(book: &Book, b: &Board) -> Option<Vec<[u8; 16]>> {
    let mut records = vec![record(b, code(book, b), 2)];
    let mut asked = Vec::new();
    for child in children(b) {
        let (value, is_quiet) = (code(book, &child), quiet(&child));
        asked.extend(is_quiet.then_some(value));
        records.push(record(&child, value, u8::from(!is_quiet)));
    }
    asked.windows(2).any(|w| w[0] != w[1]).then_some(records)
}

/// Some families, all of set-ups that are held apart or all of others.
fn families(book: &Book, weights: &[(Material, f64)], mut rng: Rng, apart: bool, count: usize) -> Vec<u8> {
    let (mut found, mut done) = (Vec::new(), 0);
    let mut room = KINDS.map(|percent| count * percent / 100);
    room[2] = count - room[0] - room[1];
    while done < count {
        let m = rng.pick(weights);
        let mut b = rng.board(&m);
        // Walks from other set-ups seldom come to those held apart.
        if apart && !held(&b) {
            continue;
        }
        let walk = rng.below(2) == 0;
        for step in 0..if walk { 40 } else { 1 } {
            // Every third position of a walk, as neighbours are much alike. Few set-ups are held apart: all of these.
            let wanted = !walk || apart || step > 0 && rng.below(3) == 0;
            if wanted && done < count && quiet(&b) && held(&b) == apart {
                let kind = kind(code(book, &b));
                if room[kind] > 0
                    && let Some(records) = family(book, &b)
                {
                    room[kind] -= 1;
                    done += 1;
                    found.extend(records.into_iter().flatten());
                }
            }
            let mut next: Vec<Board> = children(&b).collect();
            if rng.below(100) >= 30 {
                // Seen by the other side: a quick loss is the best, then a slow one, a draw, and a slow win before a quick one.
                let worth = |b: &Board| match code(book, b) {
                    0 => 0,
                    a @ 1.. => 1000 - a,
                    a => -1000 - a,
                };
                let best = next.iter().map(worth).min();
                next.retain(|b| Some(worth(b)) == best);
            }
            if next.is_empty() {
                break;
            }
            b = next[rng.below(next.len())];
            if b.white == 0 || b.black == 0 {
                break;
            }
        }
    }
    found
}

pub fn write(args: &[String]) -> std::io::Result<()> {
    let [pieces, out, per_million, count] = args else { panic!("see the head of lessons/ends.rs") };
    let (per_million, count): (u64, usize) = (per_million.parse().expect("PER_MILLION"), count.parse().expect("FAMILIES"));
    let all = Material::all(pieces.parse().expect("PIECES"));
    let book = Book::solve(&all, None);

    let (mut boards, mut apart, mut sizes) = (create(out, "boards.bin")?, create(out, "held.bin")?, Vec::new());
    for m in &all {
        let men = m.men();
        let parts = parallel(men.len(), |i| {
            let mut found = [Vec::new(), Vec::new()];
            for b in m.boards(men[i]) {
                let number = mix((((b.white as u64) << 32 | b.black as u64) ^ (b.kings as u64) << 16) + 1);
                if number % 1_000_000 < per_million && quiet(&b) {
                    found[usize::from(held(&b))].extend(record(&b, code(&book, &b), 0));
                }
            }
            found
        });
        let mut size = [0, 0];
        for part in parts {
            for ((to, bytes), size) in [&mut boards, &mut apart].into_iter().zip(part).zip(&mut size) {
                to.write_all(&bytes)?;
                *size += bytes.len() / 16;
            }
        }
        sizes.push(size);
    }
    boards.flush()?;
    apart.flush()?;

    // Between the share of a material in the boards and in games.
    let words: Vec<&str> = SHARES.split_whitespace().collect();
    let shares: Vec<(Material, f64)> =
        words.as_chunks::<2>().0.iter().map(|[m, percent]| (Material::parse(m), percent.parse().expect("a number"))).collect();
    let share = |m: Material| shares.iter().find(|x| x.0 == m || x.0 == m.turned()).map_or(0.0, |x| x.1 / 100.0);
    let total = sizes.iter().flatten().sum::<usize>() as f64;
    let mut weights: Vec<(Material, f64)> =
        (all.iter().zip(&sizes)).map(|(&m, [n, held])| (m, ((n + held) as f64 / total * (share(m) + 0.005)).sqrt())).collect();
    let mut list = create(out, "materials.txt")?;
    for ((m, weight), [n, held]) in weights.iter().zip(&sizes) {
        writeln!(list, "{m} {n} {held} {weight:.6}")?;
    }
    list.flush()?;
    println!("{total} boards of {} materials", all.len());

    weights.retain(|(m, _)| m.pieces() > 2);
    for (name, count, apart) in [("families.bin", count, false), ("held-families.bin", count / 80, true)] {
        let mut to = create(out, name)?;
        let size = |i: usize| BATCH.min(count - i * BATCH);
        let seed = |i: usize| Rng(mix(1 << 32 | u64::from(apart) << 31 | i as u64));
        for part in parallel(count.div_ceil(BATCH), |i| families(&book, &weights, seed(i), apart, size(i))) {
            to.write_all(&part)?;
        }
        to.flush()?;
        println!("{name}: {count} positions and their moves");
    }
    Ok(())
}
