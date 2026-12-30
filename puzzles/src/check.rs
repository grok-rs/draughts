//! The last word on a solution, from its board and its moves alone: every answer of Black loses, no other white move wins,
//! and what is said about the end is true. Both composers ask before they give a puzzle away, and `join` asks again, with
//! nothing remembered, before a puzzle enters the collection.

use crate::compose::{End, LONGEST, Puzzle};
use crate::proof::Prover;
use crate::refute::{ATTEMPTS, Attempt, Judge, others};
use crate::solve::{Solver, Step, moves_of_black, moves_of_white, replay};
use crate::types::{Type, Types};
use crate::{position, texts, without};
use shashki::bitboard::Bits;
use shashki::board::White;
use shashki::{Board, Color, Move, Position, Tables};
use std::sync::Arc;

/// White decisions for a win by force, before a proof with the tables is tried.
const FORCED: u64 = 3_000;
/// A look before a proof that mostly fails: with so many positions, and White so far ahead (in hundredths of a man), there
/// will be none that he does not win.
const LOOK: u64 = 1_500;
const AHEAD: i32 = 200;

pub struct Checker {
    /// It proves that White wins, and the judge that he does not.
    wins: Prover,
    pub judge: Judge,
    solver: Solver,
    /// Boards for one proof, and attempts of another kind after it.
    boards: u64,
    attempts: usize,
}

impl Checker {
    /// `ways` are for moves that `boards` boards are not enough to refute.
    pub fn new(tables: Option<Arc<Tables>>, boards: u64, ways: &'static [Attempt]) -> Checker {
        let mut judge = Judge::new(tables.clone());
        (judge.first, judge.ways) = (boards, ways);
        // More answers than a composer of strikes leaves to Black.
        Checker { wins: Prover::new(tables, true), judge, solver: Solver::new(3), boards, attempts: ways.len() }
    }

    /// Boards for one proof from now on. With more of them it tries again what it gave up.
    pub fn set_boards(&mut self, boards: u64) {
        self.judge.set_first(boards);
        self.boards = boards;
    }

    /// For what others have written: with much more time than it took to find the proof.
    pub fn patient(tables: Option<Arc<Tables>>) -> Checker {
        Checker::new(tables, 400_000, &ATTEMPTS)
    }

    /// The number of boards in a proof that White, to move, wins.
    pub fn wins(&mut self, p: &Position) -> Option<usize> {
        self.solver.budget(FORCED);
        if matches!(self.solver.wins(&p.board, LONGEST), Ok(true)) {
            return Some(1);
        }
        self.wins.prove(p, self.boards)
    }

    /// Proves a line from its end, as far to the front as it goes: every answer of Black loses, and no other white move
    /// wins. Gives the boards in the proofs of each step, the last step first.
    pub fn steps(&mut self, line: &[Step]) -> Vec<usize> {
        let mut places = Vec::new();
        let mut p = position(&line[0].before, Color::White);
        for s in line {
            let middle = p.make(s.white);
            places.push((middle, s));
            p = s.black.map_or(middle, |b| middle.make(b));
        }
        places.into_iter().rev().map_while(|(middle, s)| self.stands(&middle, s)).collect()
    }

    /// Proves one step, as far as it does not rest on those after it. Gives the boards in the proofs.
    pub fn step(&mut self, s: &Step) -> Option<usize> {
        self.stands(&position(&s.before, Color::White).make(s.white), s)
    }

    /// The same, with the board after White's move, which knows how long nothing has been taken.
    fn stands(&mut self, middle: &Position, s: &Step) -> Option<usize> {
        let answers: Vec<Move> = middle.legal_moves().iter().copied().filter(|b| Some(*b) != s.black).collect();
        let wins = answers.iter().map(|&b| self.wins(&middle.make(b))).sum::<Option<usize>>()?;
        Some(wins + self.judge.is_only_way(s, self.attempts)?)
    }

    /// The number of boards in the proofs that it is zugzwang: Black need not capture, whatever he does loses, and White,
    /// had he to move, would not win.
    pub fn zugzwang(&mut self, b: &Board) -> Option<usize> {
        let moves = moves_of_black(b);
        if moves.is_empty() || moves[0].is_capture() {
            return None;
        }
        let black = position(b, Color::Black);
        let holds = self.judge.holds(&position(b, Color::White), self.attempts)?;
        Some(holds + moves.iter().map(|&m| self.wins(&black.make(m))).sum::<Option<usize>>()?)
    }

    /// The boards in the proofs of a whole solution. If Black still has moves at the end, that has to be zugzwang.
    pub fn whole(&mut self, line: &[Step]) -> Option<usize> {
        let steps = self.steps(line);
        let last = line[line.len() - 1];
        let end = if last.replies == 0 { 0 } else { self.zugzwang(&last.middle())? };
        (steps.len() == line.len()).then(|| end + steps.iter().sum::<usize>())
    }

    /// Whether a solution is zugzwang at its end, or after a quiet move that leaves Black a choice.
    fn has_zugzwang(&mut self, line: &[Step]) -> bool {
        let last = line.len() - 1;
        let places = line.iter().enumerate().filter(|(i, s)| *i == last || s.is_quiet()).map(|(_, s)| s.middle());
        places.collect::<Vec<Board>>().iter().any(|b| {
            let passed: Vec<Board> = moves_of_white(b).iter().map(|&m| b.make::<White>(m)).collect();
            !self.is_won(passed) && self.zugzwang(b).is_some()
        })
    }

    /// Whether White seems to win on one of these boards, with Black to move.
    fn is_won(&mut self, boards: impl IntoIterator<Item = Board>) -> bool {
        boards.into_iter().any(|b| self.judge.suspicious(&b, LOOK, -AHEAD))
    }

    /// A proved puzzle without the pieces that its solution does not need, and with men for kings: every move stays, each
    /// is still the only one that wins, and the end is the same. Then it says whether there is a zugzwang.
    pub fn stripped(&mut self, line: Vec<Step>, proof: usize) -> Puzzle {
        let mut p = Puzzle { proof, ..Puzzle::new(line) };
        while let Some(q) = self.with_less(&p) {
            p = q;
        }
        if self.has_zugzwang(&p.line) {
            p.story.types.0 |= Types::of(&[Type::Mutual]).0;
        }
        p
    }

    fn with_less(&mut self, p: &Puzzle) -> Option<Puzzle> {
        let moves = texts(p);
        let less = Bits(p.board.occupied() & !p.story.busy).map(|s| without(&p.board, s));
        let men = Bits(p.board.kings).map(|s| Board { kings: p.board.kings & !(1 << s), ..p.board });
        less.chain(men).filter(Board::is_valid).find_map(|b| {
            let line = replay(&b, moves.iter().map(String::as_str))?;
            let q = Puzzle::new(line);
            let same = q.end == p.end && q.line.iter().zip(&p.line).all(|(x, y)| x.white.captured() == y.white.captured());
            if !same || q.line.iter().any(|s| self.is_won(others(s))) {
                return None;
            }
            Some(Puzzle { proof: self.whole(&q.line)?, ..q })
        })
    }

    /// Whether all is true that a puzzle says and that needs a proof. Gives the boards in the proofs.
    pub fn is_true(&mut self, p: &Puzzle) -> Option<usize> {
        let proof = self.whole(&p.line)?;
        let end = position(&p.line[p.line.len() - 1].middle(), Color::Black);
        // `whole` has seen that every move of Black loses, but not that these are the answers.
        let answers = p.answers.iter().all(|&(black, white)| self.loses(&end.make(black).make(white)));
        let has = p.story.types.has(Type::Mutual);
        let zugzwang = !has || p.end == End::Zugzwang || self.has_zugzwang(&p.line);
        (answers && zugzwang).then_some(proof)
    }

    /// Whether it is proved that Black, to move, loses.
    pub fn loses(&mut self, p: &Position) -> bool {
        p.legal_moves().iter().all(|&m| self.wins(&p.make(m)).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proof::tests::tables;

    fn puzzle(fen: &str, moves: &str) -> Puzzle {
        Puzzle::new(replay(&fen.parse::<Position>().unwrap().board, moves.split(' ')).unwrap())
    }

    fn checker(tables: &Arc<Tables>) -> Checker {
        Checker::new(Some(tables.clone()), 100_000, &[])
    }

    /// The composer had left them on the board: a piece, two that can only go together with nothing else, and a king.
    #[test]
    fn nothing_spare_stays() {
        let Some(tables) = tables(4) else { return };
        for (fen, moves, spare) in [
            ("W:Wc1,g1,h2,c3,e5:BKa1,h4,g5", "c1-b2 g5-f4 e5:g3 h4:f2 g1:e3", "h2"),
            (
                "W:Wa1,c1,e1,g1,c3,b4,a5,c5,b6:Bb2,d2,f2,h2,a3,e3,g3,h4,e5,a7,d8",
                "c3-d4 e5:c3 b6-c7 d8:b6:d4 b4-c5 d4:b6 a5:c7 a7-b6 c7:a5",
                "h4",
            ),
            (
                "W:Wb2,g3,b4,c5,a7:Ba3,e3,h4,e5,Kg5,b6,f6,c7",
                "b2-c3 b6:d4:b2 a7-b8 h4:f2 b8:d6:f4:h6 a3:c5 h6:c1:a3:e7:h4:e1",
                "Kg5",
            ),
        ] {
            let (mut c, p) = (checker(&tables), puzzle(fen, moves));
            let proof = c.whole(&p.line).unwrap();
            let q = c.stripped(p.line.clone(), proof);
            assert_ne!(q.board, p.board, "{spare} is still there");
            assert_eq!(texts(&q), texts(&p));
            assert!(checker(&tables).whole(&q.line).is_some() && c.with_less(&q).is_none());
        }
    }

    /// Also if the last white move captures, and if the solution goes on after it.
    #[test]
    fn every_zugzwang_is_seen() {
        let Some(tables) = tables(4) else { return };
        for (is_there, fen, moves) in [
            (true, "W:Wb2,b4,g5,b6,e7:Ba3,e5,f6,g7", "b2-c3 f6:h4 e7-d8 a3:c5:a7 d8-c7 e5-d4 c3:e5"),
            (true, "W:Wa3,g3:Be5", "a3-b4 e5-d4 g3-f4 d4-c3 b4:d2"),
            (false, "W:Wa3,c5,b6:Bc3,a5", "a3-b4 a5:c7 b4:d2 c7-b6 c5:a7"),
        ] {
            let mut c = checker(&tables);
            assert_eq!(c.stripped(puzzle(fen, moves).line, 1).story.types.has(Type::Mutual), is_there, "{fen}");
        }
    }

    #[test]
    fn what_is_wrong_does_not_pass() {
        let Some(tables) = tables(4) else { return };
        let mut c = checker(&tables);
        let mutual = Types::of(&[Type::Mutual]).0;
        // One solution, but no zugzwang.
        let mut p = puzzle("W:Wa3,c5,b6:Bc3,a5", "a3-b4 a5:c7 b4:d2 c7-b6 c5:a7");
        assert!(c.is_true(&p).is_some());
        p.story.types.0 |= mutual;
        assert!(c.is_true(&p).is_none());
        // Either man can take.
        assert!(c.is_true(&puzzle("W:Wc3,e3:Bd4", "c3:e5")).is_none());
        // Black can hold after the last move.
        assert!(c.is_true(&puzzle("W:Wa1,c1:Bf8,h8", "a1-b2")).is_none());
        // Zugzwang, but one answer to a move of Black does not win.
        let mut p = puzzle("W:Wc1,h2,b4,f4:Bc5,e5,d6,g7", "f4-g5 c5:a3 g5-f6 g7-h6 f6:d4 h6-g5 h2-g3");
        let end = position(&p.line[3].middle(), Color::Black);
        let four = [("d6-c5", "d4:b6"), ("g5-f4", "g3:e5:c7"), ("d6-e5", "d4:f6:h4"), ("a3-b2", "c1:a3")];
        for (last, good) in [("g3-f4", true), ("d4-c5", false)] {
            p.answers = Vec::from_iter(four.into_iter().chain([("g5-h4", last)]).map(|(black, white)| {
                let black = end.parse_move(black).unwrap();
                (black, end.make(black).parse_move(white).unwrap())
            }));
            assert_eq!(c.is_true(&p).is_some(), good, "{last}");
        }
    }
}
