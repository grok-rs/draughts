//! Makes hard strikes of simple ones.
//!
//! `compose` asks that White wins by force against every answer. In most hard puzzles only the main line is a strike, and
//! after the other answers White simply has a won game. So this goes on from the best strikes of `compose` as `quiet`
//! does from a zugzwang: by steps back that stand if no other white move wins and every other answer of Black loses, as
//! far as a look can tell. `check` has the last word.

use crate::compose::{Composer, OPENING, Puzzle, opens};
use crate::quiet::Back;
use crate::random::Random;
use crate::solve::{Boards, Step, moves_of_black};
use crate::{quiet, undo};
use shashki::{Board, Color};

/// Parents that are chosen from one look at the puzzles so far.
const ROUND: usize = 30;
/// How far Black may be behind after a wrong move on a full board. Quiet play asks for more, to lose fewer proofs. Here
/// that left fewer hard strikes in a few short runs.
pub(crate) const BEHIND: i32 = 50;
/// A piece moved somewhere else gives other steps back. With so many pieces and this rating a board is worth a try even if
/// there is a better one of its kind.
const NEARLY_FULL: u32 = 10;
const NEARLY_HARD: u32 = 1_950;

fn has_places(b: &Board) -> bool {
    b.white.count_ones() <= 12 && b.black.count_ones() <= 12
}

/// Goes on from the puzzles that the composer holds, and leaves there what it finds. `tries` counts the parents.
pub fn climb(back: &mut quiet::Composer, c: &mut Composer, tries: usize, late: &dyn Fn() -> bool) {
    back.look.set_clear(-BEHIND);
    let mut seen = Boards::from_iter(c.kinds.values().map(|p| p.board));
    let mut grown = Boards::default();
    let mut done = 0;
    while done < tries && !late() {
        let mut pool = c.best();
        if pool.is_empty() {
            return;
        }
        if c.random.chance(0.6) {
            // Without what the first move is worth: one step back it may be a better one.
            let plain = |p: &Puzzle| p.score - if opens(p) { OPENING } else { 0.0 };
            pool.sort_by(|x, y| plain(y).total_cmp(&plain(x)));
        }
        for _ in 0..ROUND {
            done += 1;
            let x = c.random.below(1 << 20) as f64 / (1 << 20) as f64;
            let p = &pool[(x * x * pool.len() as f64) as usize];
            let mut longer = Vec::new();
            if grown.insert(p.board) {
                longer = back.longer(&p.line, Back::Any);
                if !opens(p) {
                    longer.extend(openings(back, &p.line, &mut c.random));
                }
            } else if let Some(q) = changed(back, c, p, &mut seen) {
                if c.held(&q) {
                    longer = openings(back, &q.line, &mut c.random);
                } else {
                    c.keep(q);
                }
            }
            for line in longer {
                if !has_places(&line[0].before) || !seen.insert(line[0].before) {
                    continue;
                }
                let mut q = Puzzle::new(line);
                q.score = c.steepness(&q);
                // The new step has had its quick look on the way back.
                if !c.held(&q) {
                    c.keep(q);
                }
            }
        }
    }
}

/// The same solution on a board with a small change, if it stands and is of use.
fn changed(back: &mut quiet::Composer, c: &mut Composer, p: &Puzzle, seen: &mut Boards) -> Option<Puzzle> {
    let b = c.changed(&p.board);
    if !b.is_valid() || !seen.insert(b) {
        return None;
    }
    let line = back.same_on(&b, &p.line).filter(|l| l[l.len() - 1].replies == 0)?;
    let mut q = Puzzle::new(line);
    q.score = c.steepness(&q);
    let is_near = !opens(&q) && b.piece_count() >= NEARLY_FULL && c.rater.rating(&q.line, &q.story) >= NEARLY_HARD;
    ((is_near || !c.held(&q)) && q.line.iter().all(|s| back.seems_to_stand(s, false))).then_some(q)
}

/// The lines that begin one quiet move earlier, before any capture of Black. There are few, and a hard strike that begins
/// with a capture is no puzzle without one of them.
fn openings(back: &mut quiet::Composer, line: &[Step], r: &mut Random) -> Vec<Vec<Step>> {
    let mut out = Vec::new();
    for (middle, black) in undo::all_captures(&line[0].before, Color::Black, 4, 0.0, r) {
        if !has_places(&middle) || !back.others_fail(&middle, Color::Black, black, false) {
            continue;
        }
        let replies = moves_of_black(&middle).len();
        for (before, white) in undo::all_quiet(&middle, Color::White) {
            if back.others_fail(&before, Color::White, white, false) {
                out.push([&[Step { before, white, black: Some(black), replies }], line].concat());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Checker;
    use crate::compose::Order;
    use crate::proof::tests::tables;
    use crate::refute::Judge;

    /// From short strikes it makes longer ones, some of which begin without a capture, and at least half of these are proved.
    #[test]
    fn a_strike_grows() {
        let Some(tables) = tables(4) else { return };
        let order = Order { steep: true, pieces: 16, ..Order::default() };
        let mut c = Composer::new(5, Judge::new(Some(tables.clone())), order);
        c.search(3_000, || false);
        let longest = c.best().iter().map(|p| p.line.len()).max().unwrap();
        let mut back = quiet::Composer::new(tables.clone(), None);
        climb(&mut back, &mut c, 600, &|| false);
        let best = c.best();
        assert!(best.iter().map(|p| p.line.len()).max().unwrap() > longest);
        let mut checker = Checker::new(Some(tables), 200_000, &[]);
        let some: Vec<_> = best.into_iter().filter(|p| opens(p) && p.board.piece_count() >= 8).collect();
        let proved = some.iter().filter(|p| checker.whole(&p.line).is_some()).count();
        assert!(some.len() >= 3 && 2 * proved >= some.len(), "{proved} of {}", some.len());
    }
}
