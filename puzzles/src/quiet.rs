//! The composer of quiet play. It begins with a zugzwang and goes back by pairs of moves: quiet ones, captures and
//! crownings of Black, quiet moves and captures of White. A step back over a white move stands if no other move wins,
//! one over a black move if all other answers lose too. A look tells while composing; in the end `check` proves all of
//! it, and what it cannot prove is dropped.

use crate::check::Checker;
use crate::compose::Puzzle;
use crate::random::Random;
use crate::solve::{Step, moves_of_black, moves_of_white};
use crate::types::{Type, Types};
use crate::zugzwang::{Garden, Look, SLOW, Say, differ};
use crate::{position, undo, without};
use shashki::bitboard::{Bits, RANK_1, RANK_OF};
use shashki::board::{Black, White};
use shashki::moves::MoveList;
use shashki::{Board, Color, Move, Tables};
use std::collections::HashSet;
use std::sync::Arc;

/// Boards for the garden of a composer: random ones to try, and children.
const SOWN: u32 = 200_000;
const GROWN: u32 = 25_000;
/// The most pieces in a zugzwang to begin with, and on a board.
const FINALE: u32 = 14;
const CROWDED: u32 = 20;
/// Zugzwangs that a composer goes back from.
const ROOTS: usize = 40;
/// Puzzles from one of them.
const VARIATIONS: usize = 3;
/// The longest way back, in white moves, and how many lines of each length have children.
const LONGEST: usize = 10;
const WIDTH: usize = 20;
/// Captures to try for a board, of each side.
const CAPTURES: usize = 12;
/// Only moves to look for beyond the zugzwang.
const TAIL: u32 = 5;
/// Boards for one proof.
const PROOF: u64 = 100_000;

/// The board after the last move of a line.
fn end_of(line: &[Step]) -> Board {
    line[line.len() - 1].middle()
}

/// How many quiet moves a solution has.
fn quiet_moves(line: &[Step]) -> usize {
    line.iter().filter(|s| s.is_quiet()).count()
}

/// How far men stand in the camp of the other side: nobody meets such a board in a game.
pub(crate) fn strange(b: &Board) -> f64 {
    let far = |men: u32, camp: fn(i32) -> i32| -> i32 {
        Bits(men & !b.kings).map(|s| camp(RANK_OF[s as usize] as i32).max(0).pow(2)).sum()
    };
    (far(b.white, |rank| rank - 4) + far(b.black, |rank| 3 - rank)) as f64
}

/// Whether a line is a puzzle of the kind wanted here: it begins with a choice and without a capture, has a quiet move
/// besides the last, and does not drag on with a few pieces.
fn is_worthy(line: &[Step]) -> bool {
    let first = &line[0];
    line.len() >= 3
        && first.before.piece_count() >= 8
        && !first.white.is_capture()
        && moves_of_white(&first.before).len() > 1
        && quiet_moves(&line[..line.len() - 1]) >= 1
        && line.iter().filter(|s| s.before.piece_count() <= 5).count() <= 3
}

pub struct Composer {
    look: Look,
    pub(crate) random: Random,
    checker: Checker,
    /// The move of each side that spoiled the last step back. More often than not it spoils the next one, too.
    spoiler: [usize; 2],
    /// Zugzwangs to go back from, the best last.
    roots: Vec<Board>,
}

impl Composer {
    pub fn new(tables: Arc<Tables>) -> Composer {
        Composer {
            look: Look::new(tables.clone()),
            random: Random(0),
            checker: Checker::new(Some(tables), PROOF, &[]),
            spoiler: [0; 2],
            roots: Vec::new(),
        }
    }

    /// Begins with other zugzwangs. The same seed gives the same ones, on any machine.
    pub fn begin(&mut self, seed: u64, late: &dyn Fn() -> bool) {
        self.random = Random(seed);
        self.roots.clear();
        let mut garden = Garden::default();
        garden.sow(&mut self.look, &mut self.random, SOWN);
        for _ in 0..GROWN {
            garden.grow(&mut self.look, &mut self.random, FINALE);
            if late() {
                return;
            }
        }
        for f in garden.harvest() {
            if self.roots.len() < ROOTS && self.roots.iter().all(|r| differ(r, &f.board) > 4) {
                self.roots.push(f.board);
            }
        }
        self.roots.reverse();
    }

    /// Composes a few puzzles that lead to the next zugzwang. Returns `false` when all have had their turn. `offer` sees a
    /// puzzle twice: without a proof, to say whether it is wanted, because the proofs take most of the time, and proved.
    pub fn next(&mut self, late: &dyn Fn() -> bool, offer: &mut dyn FnMut(&Puzzle) -> bool) -> bool {
        let Some(root) = self.roots.pop() else { return false };
        let mut found: Vec<Board> = Vec::new();
        for line in self.lines_to(&root, late).into_iter().filter(|l| is_worthy(l)).take(3 * VARIATIONS) {
            let is_new = |b: &Board| found.len() < VARIATIONS && found.iter().all(|f| differ(f, b) > 6);
            if late() || !is_new(&line[0].before) {
                continue;
            }
            if let Some(p) = self.finished(line, offer).filter(|p| is_new(&p.board) && offer(p)) {
                found.push(p.board);
            }
        }
        true
    }

    /// Whether all moves of a side but one do not do what they should not: White's do not win, Black's do not hold.
    pub(crate) fn others_fail(&mut self, b: &Board, side: Color, but: Move, long: bool) -> bool {
        let wanted = if side == Color::White { Say::No } else { Say::Win };
        let p = position(b, side);
        let mut others: Vec<Move> = p.legal_moves().iter().copied().filter(|&m| m != but).collect();
        others.sort_by_key(|m| m.from_to() != self.spoiler[side as usize]);
        for m in others {
            if self.look.say(&p.make(m).board, side.flip(), long) != wanted {
                self.spoiler[side as usize] = m.from_to();
                return false;
            }
        }
        true
    }

    /// Whether a step stands: White's move is the only one that wins, and no answer is better than Black's.
    pub(crate) fn stands(&mut self, s: &Step) -> bool {
        self.others_fail(&s.before, Color::White, s.white, true)
            && s.black.is_none_or(|b| self.others_fail(&s.middle(), Color::Black, b, true))
    }

    /// The steps back over a move of one side that stand after a quick look.
    fn back(&mut self, b: &Board, side: Color, captures: bool) -> Vec<(Board, Move)> {
        let mut all = undo::all_quiet(b, side);
        // A black piece that White takes may just have been crowned, so often it is a king.
        let (enemies, kings) = if side == Color::White { (b.black, 0.5) } else { (b.white, 0.03) };
        if captures && enemies.count_ones() < 12 {
            let mut some = undo::all_captures(b, side, 3, kings, &mut self.random);
            for _ in 0..CAPTURES.min(some.len()) {
                all.push(some.swap_remove(self.random.below(some.len() as u32) as usize));
            }
        }
        all.retain(|(b, m)| b.piece_count() <= CROWDED && self.others_fail(b, side, *m, false));
        all
    }

    /// The lines that are one pair of moves longer.
    pub(crate) fn longer(&mut self, line: &[Step], captures: bool) -> Vec<Vec<Step>> {
        let mut out = Vec::new();
        for (middle, black) in self.back(&line[0].before, Color::Black, captures) {
            let replies = moves_of_black(&middle).len();
            for (before, white) in self.back(&middle, Color::White, captures) {
                out.push([&[Step { before, white, black: Some(black), replies }], line].concat());
            }
        }
        out
    }

    /// Lines of all lengths that end in a zugzwang, the best first.
    fn lines_to(&mut self, zugzwang: &Board, late: &dyn Fn() -> bool) -> Vec<Vec<Step>> {
        let replies = moves_of_black(zugzwang).len();
        let mut lines: Vec<Vec<Step>> = (self.back(zugzwang, Color::White, true).into_iter())
            .map(|(before, white)| vec![Step { before, white, black: None, replies }])
            .collect();
        let (mut seen, mut quieter, mut all) = (HashSet::new(), HashSet::new(), Vec::new());
        for _ in 0..LONGEST {
            // Few quiet steps stand on a full board, but they are quick to try, so every line has its chance.
            let mut i = 0;
            while i < lines.len() && !late() {
                let b = lines[i][0].before;
                if b.piece_count() >= 10 && lines[i].len() > 1 && strange(&b) <= 8.0 && quieter.insert(b) {
                    let more = self.longer(&lines[i], false);
                    lines.extend(more);
                }
                i += 1;
            }
            let mut rated: Vec<(f64, f64, Vec<Step>)> = Vec::new();
            for line in std::mem::take(&mut lines) {
                let score = self.score(&line);
                rated.push((score + 4.0 * self.random.below(1_000) as f64 / 1_000.0, score, line));
            }
            rated.sort_by(|x, y| y.0.total_cmp(&x.0));
            // A solution should not begin with a capture, so half of the places are for others.
            let (mut places, mut captures) = (WIDTH, WIDTH / 2);
            for (_, score, line) in rated {
                if places == 0 || late() {
                    break;
                }
                let is_capture = line[0].white.is_capture();
                if !(is_capture && captures == 0) && seen.insert(line[0].before) && self.stands(&line[0]) {
                    places -= 1;
                    captures -= is_capture as usize;
                    lines.extend(self.longer(&line, true));
                    all.push((score, line));
                }
            }
        }
        all.sort_by(|x, y| y.0.total_cmp(&x.0));
        all.into_iter().map(|x| x.1).collect()
    }

    /// What a line is worth. Quiet moves count for more on a full board; gifts, crownings and choices count too.
    fn score(&mut self, line: &[Step]) -> f64 {
        let board = line[0].before;
        let (white, black) = (board.white.count_ones() as f64, board.black.count_ones() as f64);
        let (mut quiet, mut zugzwangs, mut crowned, mut hunted, mut given) = (0.0f64, 0, 0, 0, 0);
        let (mut choices, mut forced, mut answers, mut captures) = (0, 0, 0, 0);
        // How many different pieces White moves, and where those stand that have moved.
        let (mut actors, mut movers) = (0, 0u32);
        for s in line {
            let middle = s.middle();
            let options = moves_of_white(&s.before).len();
            choices += options - 1;
            forced += (options == 1) as u32;
            answers += s.replies.saturating_sub(1);
            captures += s.white.is_capture() as u32;
            hunted += (s.white.captured() & s.before.kings).count_ones();
            actors += (movers & s.white.from_bit() == 0) as u32;
            movers = movers & !s.white.from_bit() | s.white.to_bit();
            let Some(b) = s.black else { continue };
            movers &= !b.captured();
            given += b.captured().count_ones();
            crowned += (middle.kings & b.from_bit() == 0 && b.king_after() != 0) as u32;
            if !s.white.is_capture() && !b.is_capture() {
                let crowd = (middle.piece_count() as f64 / 10.0).clamp(0.6, 1.6);
                quiet += crowd * if s.replies > 1 { 1.0 } else { 0.4 };
                zugzwangs += (s.replies > 1 && self.look.say(&middle, Color::White, false) == Say::No) as u32;
            }
        }
        let kings = |set: u32| (set & board.kings).count_ones() as f64;
        6.0 * quiet.min(6.0)
            + 2.0 * zugzwangs.min(3) as f64
            + 8.0 * crowned.min(2) as f64
            + 3.0 * hunted.min(2) as f64
            + 3.0 * (white + black).min(16.0)
            + 0.6 * given.min(8) as f64
            + 0.4 * answers.min(8) as f64
            + 0.12 * choices.min(40) as f64
            + 0.8 * actors as f64
            - 1.2 * forced as f64
            - 2.0 * captures as f64
            - 1.2 * ((white - black).abs() - 1.0).max(0.0)
            - 1.5 * kings(board.white)
            - 1.0 * kings(board.black)
            // A black king there may have come as a man, one step earlier.
            + 6.0 * (kings(board.black & RANK_1) > 0.0) as u32 as f64
            - 1.2 * strange(&board)
            + 8.0 * (!line[0].white.is_capture()) as u32 as f64
            + 4.0 * line[0].is_quiet() as u32 as f64
    }

    /// Makes a puzzle of a line, or of its end as far as that is proved.
    fn finished(&mut self, line: Vec<Step>, offer: &mut dyn FnMut(&Puzzle) -> bool) -> Option<Puzzle> {
        let line = self.polished(line);
        let mut line = self.main_line(line).filter(|l| is_worthy(l))?;
        // Before the proof it is taken for what it looks like.
        let mut p = Puzzle::new(line.clone());
        p.story.types.0 |= Types::of(&[Type::Mutual]).0;
        if !offer(&p) {
            return None;
        }
        loop {
            let proofs = self.checker.steps(&line);
            // Every end of what is proved is proved, too.
            let mut best: Option<(f64, usize)> = None;
            for start in (line.len() - proofs.len()..line.len()).filter(|&i| is_worthy(&line[i..])) {
                let score = self.score(&line[start..]);
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, start));
                }
            }
            let (score, start) = best?;
            if start == 0 {
                return self.puzzle(line, score);
            }
            // What the moves before needed may be spare now.
            line = self.polished(line.split_off(start));
        }
    }

    /// The same moves on another board, where pieces may be missing that they took.
    pub(crate) fn same_on(&self, board: &Board, line: &[Step]) -> Option<Vec<Step>> {
        let same = |list: &MoveList, m: Move, enemy: u32| {
            let is_same = |x: &&Move| {
                x.from_to() == m.from_to() && x.is_capture() == m.is_capture() && x.captured() == m.captured() & enemy
            };
            list.iter().find(is_same).copied()
        };
        let (mut at, mut out) = (*board, Vec::new());
        for s in line {
            let white = same(&moves_of_white(&at), s.white, at.black)?;
            let mut step = Step::new(at, white);
            if let Some(b) = s.black {
                let middle = step.middle();
                let black = same(&moves_of_black(&middle), b, middle.white)?;
                step.black = Some(black);
                at = middle.make::<Black>(black);
            }
            out.push(step);
        }
        Some(out)
    }

    /// Takes pieces away that the solution does not need, and makes men of kings.
    fn polished(&mut self, mut line: Vec<Step>) -> Vec<Step> {
        loop {
            let (board, quiet) = (line[0].before, quiet_moves(&line));
            let less = Bits(board.occupied()).map(|s| without(&board, s));
            let men = Bits(board.kings).map(|s| Board { kings: board.kings & !(1 << s), ..board });
            let better = less.chain(men).filter(Board::is_valid).find_map(|b| {
                let line = self.same_on(&b, &line)?;
                let stands = quiet_moves(&line) == quiet
                    && self.look.is_zugzwang(&end_of(&line), true)
                    && line.iter().rev().all(|s| self.stands(s));
                stands.then_some(line)
            });
            let Some(better) = better else { return line };
            line = better;
        }
    }

    /// The longest row of moves that White has to find after a board that is lost for Black: pairs of an answer and the
    /// only move against it, and how many of these are no forced moves. Looks for up to `most`, at `left` answers.
    fn resistance(&mut self, middle: &Board, most: u32, left: &mut u32) -> (u32, Vec<(Move, Move)>) {
        let mut best = (0, Vec::new());
        for &black in moves_of_black(middle).iter() {
            if best.0 >= most || *left == 0 {
                break;
            }
            *left -= 1;
            let next = middle.make::<Black>(black);
            let list = moves_of_white(&next);
            let mut wins = list.iter().filter(|&&w| self.look.say(&next.make::<White>(w), Color::Black, false) != Say::No);
            let (Some(&white), None) = (wins.next(), wins.next()) else { continue };
            let found = (list.len() > 1) as u32;
            let (count, mut row) = self.resistance(&next.make::<White>(white), most - found, left);
            if count + found > best.0 {
                row.insert(0, (black, white));
                best = (count + found, row);
            }
        }
        best
    }

    /// The main line: at each turn Black plays what keeps White on only moves the longest. It goes on after the first
    /// zugzwang and ends with the last one, or where Black has no move.
    fn main_line(&mut self, mut line: Vec<Step>) -> Option<Vec<Step>> {
        for i in (0..line.len()).rev() {
            let now = line[i + 1..].iter().filter(|s| moves_of_white(&s.before).len() > 1).count() as u32;
            let (count, row) = self.resistance(&line[i].middle(), now + TAIL, &mut 300);
            if count <= now {
                continue;
            }
            line.truncate(i + 1);
            for (black, white) in row {
                let before = end_of(&line).make::<Black>(black);
                line.last_mut()?.black = Some(black);
                line.push(Step::new(before, white));
            }
        }
        while let Some(last) = line.last_mut() {
            last.black = None;
            let end = last.middle();
            if last.replies == 0 || self.look.is_zugzwang(&end, true) {
                let mut next = moves_of_black(&end).iter().map(|&b| end.make::<Black>(b)).collect::<Vec<Board>>().into_iter();
                return next.all(|b| self.look.moves_to_end(&b, Color::White) <= SLOW).then_some(line);
            }
            line.pop();
        }
        None
    }

    /// Makes a puzzle of a proved line, if its end can be proved too, with what White answers there.
    fn puzzle(&mut self, line: Vec<Step>, score: f64) -> Option<Puzzle> {
        let proof = self.checker.whole(&line)?;
        let mut puzzle = Puzzle { score, ..self.checker.stripped(line, proof) };
        if !is_worthy(&puzzle.line) {
            return None;
        }
        let end = end_of(&puzzle.line);
        for &black in moves_of_black(&end).iter() {
            let next = position(&end, Color::Black).make(black);
            let mut wins: Vec<(u32, Move)> = Vec::new();
            for &white in next.legal_moves().iter() {
                let board = next.make(white).board;
                if self.look.say(&board, Color::Black, true) != Say::No {
                    wins.push((self.look.moves_to_end(&board, Color::Black), white));
                }
            }
            wins.sort_by_key(|w| w.0);
            let answer = wins.into_iter().find(|w| self.checker.loses(&next.make(w.1)))?;
            puzzle.answers.push((black, answer.1));
        }
        Some(puzzle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compose::End;
    use crate::proof::tests::tables;
    use crate::solve::replay;
    use shashki::Position;

    /// The solution goes on after the first zugzwang, with the answer that asks the most of White, up to the last one.
    #[test]
    fn the_main_line_asks_the_most() {
        let Some(tables) = tables(4) else { return };
        let mut c = Composer::new(tables);
        let moves = "f4-g5 c5:a3 g5-f6 g7-h6 f6:d4 h6-g5 h2-g3";
        let board = "W:Wc1,h2,b4,f4:Bc5,e5,d6,g7".parse::<Position>().unwrap().board;
        let line = replay(&board, moves.split(' ')).unwrap();
        let whole = c.main_line(line[..2].to_vec()).unwrap();
        assert!(whole.len() > 2 && whole[..2].iter().zip(&line).all(|(x, y)| x.white == y.white));
        assert!(c.look.is_zugzwang(&end_of(&whole), true) && c.checker.whole(&whole).is_some());
    }

    /// Goes back from one zugzwang and proves what comes out once more, with nothing remembered.
    #[test]
    fn puzzles_keep_what_they_promise() {
        let Some(tables) = tables(4) else { return };
        let mut c = Composer::new(tables.clone());
        c.roots = vec!["B:Wg1,c5,h6:Bh2,a5,a7,h8".parse::<Position>().unwrap().board];
        let mut puzzles = Vec::new();
        let mut offer = |p: &Puzzle| {
            puzzles.extend((p.proof > 0).then(|| p.clone()));
            true
        };
        assert!(c.next(&|| false, &mut offer));
        assert!(!puzzles.is_empty() && !c.next(&|| false, &mut |_| true));
        for p in puzzles {
            assert!(is_worthy(&p.line) && p.answers.len() == moves_of_black(&end_of(&p.line)).len());
            assert!(Checker::new(Some(tables.clone()), PROOF, &[]).is_true(&p).is_some());
            assert!(p.end == End::Zugzwang && p.story.types.has(Type::Mutual));
        }
    }
}
