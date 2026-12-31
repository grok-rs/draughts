//! The composer of quiet play. It begins with a zugzwang and goes back by pairs of moves: quiet ones, captures and
//! crownings of Black, quiet moves and captures of White. A step back over a white move stands if no other move wins,
//! one over a black move if all other answers lose too. A look tells first, and what looks right is proved before the
//! composer goes on from it. In the end `check` proves the whole puzzle, without the pieces it does not need.

use crate::check::Checker;
use crate::compose::Puzzle;
use crate::random::Random;
use crate::rating::{self, Rater};
use crate::solve::{Step, moves_of_black, moves_of_white};
use crate::types::{Type, Types};
use crate::zugzwang::{CLEAR, Garden, Look, SLOW, Say, differ};
use crate::{position, undo, without};
use shashki::bitboard::{Bits, RANK_1, RANK_OF};
use shashki::board::{Black, White};
use shashki::moves::MoveList;
use shashki::{Board, Color, Move, Network, Tables};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::sync::Arc;

/// Boards for the garden of a composer: random ones to try, and children. With four times as many children the zugzwangs
/// are richer, but the time is better spent on the way back.
const SOWN: u32 = 200_000;
const GROWN: u32 = 6_000;
/// The most pieces in a zugzwang to begin with, and on a board.
const FINALE: u32 = 14;
const CROWDED: u32 = 20;
/// Lines with a lower rating are left alone.
const EASY: f64 = 1_800.0;
/// Zugzwangs from a garden that a composer goes back from, and so many also if they were used before: to grow a garden takes
/// as long as two or three visits, and a second visit gives about half as much as the first.
const ROOTS: usize = 40;
const FEW: usize = 5;
/// Puzzles from one of them.
const VARIATIONS: usize = 3;
/// So many pieces make a puzzle worth having also if the last move is its only quiet one.
const FULL: u32 = 12;
/// The longest way back, in white moves.
const LONGEST: usize = 10;
/// Proved lines that may come from one that is a pair of moves shorter.
const CHILDREN: usize = 5;
/// Lines to prove on the way back from one zugzwang. Good ones add to the first number.
const TRIES: usize = 30;
const MOST_TRIES: usize = 400;
/// Captures to try for a board, of each side.
const CAPTURES: usize = 6;
/// White's are the best of so many.
const SAMPLE: usize = 24;
/// The same of Black's before which White can have made a quiet move.
const GIFTS: usize = 100;
/// Only moves to look for beyond the zugzwang.
const TAIL: u32 = 5;
/// Boards for one proof.
const PROOF: u64 = 800;
/// The same for a line that is worth it.
const PATIENT: u64 = 30_000;

/// White moves in a solution that is looked for, and answers of Black that are tried for it. Of 172 puzzles none took more
/// than 1,300.
const FAR: usize = 16;
const ANSWERS: u32 = 3_000;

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
/// besides the last or many pieces, and does not drag on with a few.
fn is_worthy(line: &[Step]) -> bool {
    let first = &line[0];
    line.len() >= 3
        && first.before.piece_count() >= 8
        && !first.white.is_capture()
        && moves_of_white(&first.before).len() > 1
        && (first.before.piece_count() >= FULL || quiet_moves(&line[..line.len() - 1]) >= 1)
        && line.iter().filter(|s| s.before.piece_count() <= 5).count() <= 3
}

/// Which steps back are tried besides quiet moves.
#[derive(Clone, Copy)]
pub(crate) enum Back {
    Quiet,
    /// Some captures, by chance. Hard strikes have a way of their own to a quiet first move.
    Any,
    /// Those captures first before which White can have made a quiet move that gives something away.
    Gifts,
}

pub struct Composer {
    pub(crate) look: Look,
    pub(crate) random: Random,
    checker: Checker,
    /// The move of each side that spoiled the last step back. More often than not it spoils the next one, too.
    spoiler: [usize; 2],
    rater: Rater,
    /// Zugzwangs to go back from, the best last.
    pub(crate) roots: Vec<Board>,
}

impl Composer {
    /// It looks for what is hard to find, and a network tells that better.
    pub fn new(tables: Arc<Tables>, network: Option<Arc<Network>>) -> Composer {
        Composer {
            look: Look::new(tables.clone()),
            random: Random(0),
            checker: Checker::new(Some(tables), PROOF, &[]),
            spoiler: [0; 2],
            rater: Rater::new(network),
            roots: Vec::new(),
        }
    }

    /// Begins with other zugzwangs, new ones as long as the garden has some: `visits` says how often a composer has gone back
    /// from one. The same seed and the same visits give the same ones, on any machine.
    pub fn begin(&mut self, seed: u64, visits: &dyn Fn(&Board) -> u32, late: &dyn Fn() -> bool) {
        self.random = Random(seed);
        self.look.set_clear(CLEAR);
        self.roots.clear();
        let mut garden = Garden::default();
        garden.sow(&mut self.look, &mut self.random, SOWN);
        for _ in 0..GROWN {
            garden.grow(&mut self.look, &mut self.random, FINALE);
            if late() {
                return;
            }
        }
        let mut all: Vec<(u32, Board)> = garden.harvest().into_iter().map(|f| (visits(&f.board), f.board)).collect();
        // Of those with as many visits the best stays first.
        all.sort_by_key(|x| x.0);
        for (n, b) in all {
            let most = if n == 0 { ROOTS } else { FEW };
            if self.roots.len() < most && self.roots.iter().all(|r| differ(r, &b) > 4) {
                self.roots.push(b);
            }
        }
        self.roots.reverse();
    }

    /// Composes a few puzzles that lead to the next zugzwang. Returns `false` when all have had their turn. `offer` sees a
    /// puzzle twice: without a proof, to say whether it is wanted, because the proofs take most of the time, and proved.
    pub fn next(&mut self, late: &dyn Fn() -> bool, offer: &mut dyn FnMut(&Puzzle) -> bool) -> bool {
        let Some(root) = self.roots.pop() else { return false };
        self.look.set_clear(CLEAR);
        let mut found: Vec<Board> = Vec::new();
        let mut lines = self.lines_to(&root, late);
        lines.retain(|l| is_worthy(l) && self.difficulty(l) >= EASY);
        self.checker.set_boards(PATIENT);
        for line in lines.into_iter().take(3 * VARIATIONS) {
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
        self.seems_to_stand(s, true)
    }

    /// The same, after a quick look if it is not a long one.
    pub(crate) fn seems_to_stand(&mut self, s: &Step, long: bool) -> bool {
        self.others_fail(&s.before, Color::White, s.white, long)
            && s.black.is_none_or(|b| self.others_fail(&s.middle(), Color::Black, b, long))
    }

    /// Some of the captures back.
    fn some_captures(&mut self, b: &Board, side: Color, most: usize) -> Vec<(Board, Move)> {
        // A black piece that White takes may just have been crowned, so often it is a king.
        let (enemies, kings) = if side == Color::White { (b.black, 0.5) } else { (b.white, 0.03) };
        if enemies.count_ones() >= 12 {
            return Vec::new();
        }
        let mut all = undo::all_captures(b, side, 3, kings, &mut self.random);
        all.retain(|x| x.0.piece_count() <= CROWDED);
        (0..most.min(all.len())).map(|_| all.swap_remove(self.random.below(all.len() as u32) as usize)).collect()
    }

    /// Boards from which White came here by a quiet move and Black then took something. Only the rules are asked, so this
    /// is quick. A solution that begins with a capture needs such a board before it to become a puzzle.
    fn calm_gifts(&mut self, b: &Board) -> usize {
        let before = self.some_captures(b, Color::Black, usize::MAX);
        before.iter().filter(|x| !undo::all_quiet(&x.0, Color::White).is_empty()).count()
    }

    /// The captures back that are worth a look.
    fn captures(&mut self, b: &Board, side: Color, back: Back) -> Vec<(Board, Move)> {
        match (back, side) {
            (Back::Quiet, _) => Vec::new(),
            (Back::Any, _) => self.some_captures(b, side, 2 * CAPTURES),
            (Back::Gifts, Color::White) => {
                let some = self.some_captures(b, side, SAMPLE);
                let mut some: Vec<_> = some.into_iter().map(|x| (self.calm_gifts(&x.0), x)).collect();
                some.sort_by_key(|x| Reverse(x.0));
                some.into_iter().take(CAPTURES).map(|x| x.1).collect()
            }
            (Back::Gifts, Color::Black) => {
                // On most of these boards White has something to take, so he did not come there by a quiet move. That is
                // quickly seen, and only a few of them get a look.
                let (mut calm, mut other) = (GIFTS, CAPTURES);
                let mut some = self.some_captures(b, side, usize::MAX);
                some.retain(|x| {
                    let left = if undo::all_quiet(&x.0, Color::White).is_empty() { &mut other } else { &mut calm };
                    let is_in = *left > 0;
                    *left -= is_in as usize;
                    is_in
                });
                some
            }
        }
    }

    /// The steps back over a move of one side that stand after a quick look.
    fn back(&mut self, b: &Board, side: Color, back: Back) -> Vec<(Board, Move)> {
        let mut all = undo::all_quiet(b, side);
        all.extend(self.captures(b, side, back));
        all.retain(|(b, m)| self.others_fail(b, side, *m, false));
        all
    }

    /// The lines that are one pair of moves longer.
    pub(crate) fn longer(&mut self, line: &[Step], back: Back) -> Vec<Vec<Step>> {
        let mut out = Vec::new();
        for (middle, black) in self.back(&line[0].before, Color::Black, back) {
            let replies = moves_of_black(&middle).len();
            for (before, white) in self.back(&middle, Color::White, back) {
                out.push([&[Step { before, white, black: Some(black), replies }], line].concat());
            }
        }
        out
    }

    /// Lines of all lengths that end in a zugzwang, the best first. The most promising one goes back next, and each step
    /// is proved before the steps that come before it are tried: on a full board nearly half of what looks right has no
    /// proof, and all that is built on it would be lost.
    fn lines_to(&mut self, zugzwang: &Board, late: &dyn Fn() -> bool) -> Vec<Vec<Step>> {
        let replies = moves_of_black(zugzwang).len();
        let mut lines: Vec<Vec<Step>> = (self.back(zugzwang, Color::White, Back::Gifts).into_iter())
            .map(|(before, white)| vec![Step { before, white, black: None, replies }])
            .collect();
        let (mut seen, mut quieter, mut all) = (HashSet::new(), HashSet::new(), Vec::new());
        // Lines that nobody has looked at closely, and their order. They come from a line, by its board, that may have
        // only so many.
        let (mut waiting, mut order) = (Vec::new(), BinaryHeap::new());
        let mut children: HashMap<Board, usize> = HashMap::new();
        let (mut tries, mut most) = (TRIES, MOST_TRIES);
        while tries > 0 && most > 0 && !late() {
            // Few quiet steps stand on a full board, but they are quick to try, so every line has its chance.
            let mut i = 0;
            while i < lines.len() && !late() {
                let b = lines[i][0].before;
                if b.piece_count() >= 10 && lines[i].len() > 1 && strange(&b) <= 8.0 && quieter.insert(b) {
                    let more = self.longer(&lines[i], Back::Quiet);
                    lines.extend(more);
                }
                i += 1;
            }
            for line in lines.drain(..).filter(|l| l.len() <= LONGEST) {
                if !seen.contains(&line[0].before) {
                    let score = self.score(&line);
                    order.push(((1_000.0 * score) as i64 + self.random.below(6_000) as i64, waiting.len()));
                    waiting.push((score, line));
                }
            }
            let Some((_, i)) = order.pop() else { break };
            let (score, line) = std::mem::take(&mut waiting[i]);
            let parent = line.get(1).map(|s| s.before);
            if parent.is_some_and(|b| children.get(&b).is_some_and(|n| *n >= CHILDREN)) || !seen.insert(line[0].before) {
                continue;
            }
            (tries, most) = (tries - 1, most - 1);
            if !self.stands(&line[0]) || !self.is_proved(&line) {
                continue;
            }
            if let Some(b) = parent {
                *children.entry(b).or_default() += 1;
            }
            // A zugzwang from which something good has come has more to give.
            let crowd = line[0].before.piece_count();
            if crowd >= FULL && !line[0].white.is_capture() {
                tries += 25;
            } else if crowd >= 10 && self.difficulty(&line) >= 1_900.0 {
                tries += 4;
            }
            lines = self.longer(&line, Back::Gifts);
            all.push((score, line));
        }
        all.sort_by(|x, y| y.0.total_cmp(&x.0));
        all.into_iter().map(|x| x.1).collect()
    }

    /// Proves the first step of a line. One on a full board that could be a puzzle gets much more time: with few boards
    /// one in four of these has a proof, and three in four of the others with many.
    fn is_proved(&mut self, line: &[Step]) -> bool {
        self.checker.set_boards(PROOF);
        if self.checker.step(&line[0]).is_some() {
            return true;
        }
        if line[0].before.piece_count() < FULL || !is_worthy(line) {
            return false;
        }
        self.checker.set_boards(PATIENT);
        self.checker.step(&line[0]).is_some()
    }

    /// About how strong a player has to be to find a line. See `rating`.
    fn difficulty(&mut self, line: &[Step]) -> f64 {
        let given: u32 = line.iter().filter_map(|s| s.black).map(|b| b.captured().count_ones()).sum();
        let answers: usize = line.iter().map(|s| s.replies.saturating_sub(1)).sum();
        rating::formula(self.rater.surprises(line), given, answers as u32)
    }

    /// What a line is worth. Quiet moves count for more on a full board; gifts, crownings and choices count too.
    fn score(&mut self, line: &[Step]) -> f64 {
        let difficulty = self.difficulty(line);
        let promise = if line[0].white.is_capture() { self.calm_gifts(&line[0].before) } else { 0 };
        let board = line[0].before;
        let (white, black) = (board.white.count_ones() as f64, board.black.count_ones() as f64);
        let (mut quiet, mut zugzwangs, mut crowned, mut hunted) = (0.0f64, 0, 0, 0);
        let (mut choices, mut forced, mut captures) = (0, 0, 0);
        // How many different pieces White moves, and where those stand that have moved.
        let (mut actors, mut movers) = (0, 0u32);
        for s in line {
            let middle = s.middle();
            let options = moves_of_white(&s.before).len();
            choices += options - 1;
            forced += (options == 1) as u32;
            captures += s.white.is_capture() as u32;
            hunted += (s.white.captured() & s.before.kings).count_ones();
            actors += (movers & s.white.from_bit() == 0) as u32;
            movers = movers & !s.white.from_bit() | s.white.to_bit();
            let Some(b) = s.black else { continue };
            movers &= !b.captured();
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
            + 1.5 * (white + black).min(16.0)
            + difficulty / 25.0
            + 1.5 * promise.min(4) as f64
            + 0.12 * choices.min(40) as f64
            + 0.8 * actors as f64
            - 1.2 * forced as f64
            - 2.0 * captures as f64
            // Whoever gives pieces away was behind before he did, or he would win in other ways, too.
            - 1.5 * ((black - white - 1.5).abs() - 1.0).max(0.0)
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

    /// Takes pieces away that the solution does not need, and makes men of kings. The end stays what it was: Black has no
    /// move, or it is a zugzwang, and then the quiet moves stay quiet, too.
    pub(crate) fn polished(&mut self, mut line: Vec<Step>) -> Vec<Step> {
        let is_strike = line[line.len() - 1].replies == 0;
        loop {
            let (board, quiet) = (line[0].before, quiet_moves(&line));
            let less = Bits(board.occupied()).map(|s| without(&board, s));
            let men = Bits(board.kings).map(|s| Board { kings: board.kings & !(1 << s), ..board });
            let better = less.chain(men).filter(Board::is_valid).find_map(|b| {
                let line = self.same_on(&b, &line)?;
                let end = &line[line.len() - 1];
                let is_same = if is_strike {
                    end.replies == 0
                } else {
                    quiet_moves(&line) == quiet && self.look.is_zugzwang(&end.middle(), true)
                };
                let stands = is_same && line.iter().rev().all(|s| self.stands(s));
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
        // Against one piece it is technique.
        if middle.black.count_ones() < 2 {
            return best;
        }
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

/// The solution of a board as far as looks can tell: only one move wins at each step, and at the end Black has no move or is
/// in zugzwang. `check` has the last word, and where it says no, a line that does not go to that board may have a proof:
/// `avoid`.
pub fn solution(board: &Board, look: &mut Look, avoid: Option<Board>) -> Option<Vec<Step>> {
    let steps: Vec<Step> = moves_of_white(board).iter().map(|&w| Step::new(*board, w)).collect();
    let mut first: Vec<(Say, Step)> = steps.iter().map(|s| (look.say(&s.middle(), Color::Black, true), *s)).collect();
    first.retain(|x| x.0 != Say::No);
    // A move that wins comes before those that may, but of two that win neither is a solution.
    first.sort_by_key(|x| x.0 != Say::Win);
    if first.get(1).is_some_and(|x| x.0 == Say::Win) {
        return None;
    }
    let from = |look: &mut Look, step| Some(line_from(look, step, avoid, FAR, &mut { ANSWERS })?.1);
    if first.is_empty() {
        return steps.into_iter().find_map(|s| comes_back(look, &s).then(|| from(look, s))?);
    }
    first.into_iter().find_map(|(_, s)| from(look, s))
}

/// Whether White gives something and may win after every capture. When it comes back late, a look at the gift alone says that
/// Black is too far ahead.
fn comes_back(look: &mut Look, step: &Step) -> bool {
    let middle = step.middle();
    moves_of_black(&middle).iter().all(|&black| {
        let before = middle.make::<Black>(black);
        black.is_capture()
            && moves_of_white(&before).iter().any(|&w| {
                look.forget();
                look.say(&before.make::<White>(w), Color::Black, true) != Say::No
            })
    })
}

/// The line that goes on from a white move and asks the most of White, with the number of his moves that are not forced.
fn line_from(look: &mut Look, step: Step, avoid: Option<Board>, far: usize, left: &mut u32) -> Option<(usize, Vec<Step>)> {
    let middle = step.middle();
    let mut best = (step.replies == 0 || look.is_zugzwang(&middle, true)).then(|| (0, vec![step]));
    for &black in moves_of_black(&middle).iter() {
        if far <= 1 || *left == 0 {
            break;
        }
        *left -= 1;
        let before = middle.make::<Black>(black);
        if avoid == Some(before) {
            continue;
        }
        let list = moves_of_white(&before);
        let mut wins = list.iter().filter(|&&w| look.say(&before.make::<White>(w), Color::Black, true) != Say::No);
        let (Some(&white), None) = (wins.next(), wins.next()) else { continue };
        let next = Step::new(before, white);
        let Some((count, mut line)) = line_from(look, next, avoid, far - 1, left) else { continue };
        let count = count + (list.len() > 1) as usize;
        if best.as_ref().is_none_or(|b| count > b.0) {
            line.insert(0, Step { black: Some(black), ..step });
            best = Some((count, line));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::climb::BEHIND;
    use crate::compose::End;
    use crate::proof::tests::tables;
    use crate::solve::replay;
    use shashki::Position;

    /// The solution goes on after the first zugzwang, with the answer that asks the most of White, up to the last one.
    #[test]
    fn the_main_line_asks_the_most() {
        let Some(tables) = tables(4) else { return };
        let mut c = Composer::new(tables, None);
        let moves = "f4-g5 c5:a3 g5-f6 g7-h6 f6:d4 h6-g5 h2-g3";
        let board = "W:Wc1,h2,b4,f4:Bc5,e5,d6,g7".parse::<Position>().unwrap().board;
        let line = replay(&board, moves.split(' ')).unwrap();
        let whole = c.main_line(line[..2].to_vec()).unwrap();
        assert!(whole.len() > 2 && whole[..2].iter().zip(&line).all(|(x, y)| x.white == y.white));
        assert!(c.look.is_zugzwang(&end_of(&whole), true) && c.checker.whole(&whole).is_some());
    }

    /// The same garden gives others when it is asked again, and a few of the old ones when nothing is new.
    #[test]
    fn a_garden_gives_what_is_new() {
        let Some(tables) = tables(4) else { return };
        let roots = |visits: &dyn Fn(&Board) -> u32| {
            let mut c = Composer::new(tables.clone(), None);
            c.begin(1, visits, &|| false);
            c.roots
        };
        let first = roots(&|_| 0);
        let once = |b: &Board| first.contains(b) as u32;
        let second = roots(&once);
        assert!(first.len() > FEW && second.len() > FEW && !second.iter().any(|b| first.contains(b)));
        let third = roots(&|b| 2 - once(b));
        assert!(third.len() == FEW && third.iter().all(|b| first.contains(b)));
        assert_eq!(roots(&|_| 0), first);
    }

    /// Goes back from a few zugzwangs and proves what comes out once more, with nothing remembered.
    #[test]
    fn puzzles_keep_what_they_promise() {
        let Some(tables) = tables(4) else { return };
        let mut c = Composer::new(tables.clone(), None);
        let ends = ["B:Wa1,c3,f4:Ba3,c5,f6", "B:Wg1,h2:Bh4,f6", "B:Wg1,a7:Bh2,b8", "B:We3,a7:Be5,b8"];
        c.roots = ends.map(|end| end.parse::<Position>().unwrap().board).into();
        let mut puzzles = Vec::new();
        let mut offer = |p: &Puzzle| {
            puzzles.extend((p.proof > 0).then(|| p.clone()));
            true
        };
        // Not every zugzwang has a puzzle before it.
        assert!(ends.iter().all(|_| c.next(&|| false, &mut offer)) && !c.next(&|| false, &mut |_| true));
        println!("{} puzzles", puzzles.len());
        assert!(!puzzles.is_empty());
        for p in puzzles {
            assert!(is_worthy(&p.line) && p.answers.len() == moves_of_black(&end_of(&p.line)).len());
            assert!(Checker::new(Some(tables.clone()), PATIENT, &[]).is_true(&p).is_some());
            assert!(p.end == End::Zugzwang && p.story.types.has(Type::Mutual));
        }
    }

    /// The solution begins with a gift after which a look says that White does not win, as after all other moves.
    #[test]
    fn a_gift_may_come_back_late() {
        let Some(tables) = tables(4) else { return };
        let board = "W:WKb2,d2,g3,b4:Bh4,a5,b8,d8".parse::<Position>().unwrap().board;
        let mut look = Look::new(tables);
        look.set_clear(-BEHIND);
        for &m in moves_of_white(&board).iter() {
            assert_eq!(look.say(&board.make::<White>(m), Color::Black, true), Say::No);
        }
        let line = solution(&board, &mut look, None).unwrap();
        assert_eq!(position(&board, Color::White).move_text(line[0].white), "b4-c5");
        // Black has to take, so no line goes around the board after it.
        assert!(solution(&board, &mut look, Some(line[1].before)).is_none());
    }
}
