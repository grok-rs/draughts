//! Forced wins for White, exactly.
//!
//! White wins when Black, to move, has no move: every piece is captured or locked. The search tries all white moves
//! but follows only those that leave Black little choice; for Black it tries every reply. So a win it reports is a
//! win, and a win that needs a move which leaves Black free is not seen. `refute` covers those.

use shashki::board::{Black, White};
use shashki::movegen::{generate, has_move};
use shashki::moves::MoveList;
use shashki::{Board, Move};
use std::collections::HashMap;

/// The search has used up its budget.
#[derive(Debug)]
pub struct TooHard;

pub struct Solver {
    /// A quiet move by White is followed if it leaves Black at most this many replies without a capture.
    free_replies: usize,
    /// For each board with White to move: no win in this many moves; a win in this many (255: none known).
    known: HashMap<Board, (u8, u8)>,
    left: u64,
}

impl Default for Solver {
    fn default() -> Solver {
        Solver::new(2)
    }
}

pub fn moves_of_white(b: &Board) -> MoveList {
    let mut list = MoveList::new();
    generate::<White>(b, &mut list);
    list
}

pub fn moves_of_black(b: &Board) -> MoveList {
    let mut list = MoveList::new();
    generate::<Black>(b, &mut list);
    list
}

impl Solver {
    pub fn new(free_replies: usize) -> Solver {
        Solver { free_replies, known: HashMap::new(), left: 0 }
    }

    /// Starts a new problem with a budget of white decisions.
    pub fn budget(&mut self, decisions: u64) {
        self.left = decisions;
        if self.known.len() > 1 << 20 {
            self.known.clear();
        }
    }

    /// Whether White, to move, forces a win in at most `n` moves.
    pub fn wins(&mut self, b: &Board, n: u8) -> Result<bool, TooHard> {
        if n == 0 {
            return Ok(false);
        }
        let (no, yes) = self.known.get(b).copied().unwrap_or((0, 255));
        if n >= yes {
            return Ok(true);
        }
        if n <= no {
            return Ok(false);
        }
        self.left = self.left.checked_sub(1).ok_or(TooHard)?;
        let mut found = false;
        for &m in moves_of_white(b).iter() {
            if self.wins_after(&b.make::<White>(m), n)? {
                found = true;
                break;
            }
        }
        let entry = self.known.entry(*b).or_insert((0, 255));
        if found {
            entry.1 = entry.1.min(n)
        } else {
            entry.0 = entry.0.max(n)
        }
        Ok(found)
    }

    /// The same after a white move, which counts as one of the `n`.
    pub fn wins_after(&mut self, b: &Board, n: u8) -> Result<bool, TooHard> {
        if !has_move::<Black>(b) {
            return Ok(true);
        }
        if n <= 1 {
            return Ok(false);
        }
        let mut list = MoveList::new();
        if !generate::<Black>(b, &mut list) && list.len() > self.free_replies {
            return Ok(false);
        }
        for &r in list.iter() {
            if !self.wins(&b.make::<Black>(r), n - 1)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The smallest number of moves, up to `limit`.
    pub fn shortest(&mut self, b: &Board, limit: u8) -> Result<Option<u8>, TooHard> {
        for n in 1..=limit {
            if self.wins(b, n)? {
                return Ok(Some(n));
            }
        }
        Ok(None)
    }

    /// The solution, if White has exactly one winning move at each step. Black answers with the reply that holds out
    /// longest, and of those the one that takes most.
    pub fn solution(&mut self, b: &Board, limit: u8) -> Result<Option<Vec<Step>>, TooHard> {
        let Some(mut n) = self.shortest(b, limit)? else { return Ok(None) };
        let (mut at, mut line) = (*b, Vec::new());
        loop {
            let mut only = None;
            for &m in moves_of_white(&at).iter() {
                // A slower win is a second solution too.
                if self.wins_after(&at.make::<White>(m), (n + 2).min(limit + 1))? && only.replace(m).is_some() {
                    return Ok(None);
                }
            }
            let Some(white) = only else { return Ok(None) };
            let middle = at.make::<White>(white);
            let mut best: Option<(u8, u32, Move)> = None;
            let replies = moves_of_black(&middle);
            for &r in replies.iter() {
                let next = middle.make::<Black>(r);
                let length = self.shortest(&next, n)?.unwrap_or(0);
                let key = (length, r.captured().count_ones(), r);
                if best.is_none_or(|x| (key.0, key.1, key.2.0) > (x.0, x.1, x.2.0)) {
                    best = Some(key);
                }
            }
            let black = best.map(|x| x.2);
            line.push(Step { before: at, white, black, replies: replies.len() });
            let (Some(reply), Some((length, ..))) = (black, best) else { return Ok(Some(line)) };
            at = middle.make::<Black>(reply);
            n = length;
        }
    }
}

/// A white move of the solution with the answer to it.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub before: Board,
    pub white: Move,
    /// `None` after the last move.
    pub black: Option<Move>,
    /// How many answers Black can choose from.
    pub replies: usize,
}

impl Step {
    /// The board after the white move.
    pub fn middle(&self) -> Board {
        self.before.make::<White>(self.white)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;
    use crate::refute::Judge;
    use shashki::egdb::Outcome;
    use shashki::{Color, Position, Tables};
    use std::sync::Arc;

    fn board(fen: &str) -> Board {
        fen.parse::<Position>().unwrap().board
    }

    #[test]
    fn finds_the_only_way() {
        // Three gifts, then a man takes seven pieces.
        let mut s = Solver::default();
        s.budget(1_000_000);
        let b = board("W:Wb4,g5,f6,h6:Bb2,d2,d4,e5,b6,d6,f8");
        let line = s.solution(&b, 14).unwrap().unwrap();
        assert_eq!(line.len(), 4);
        assert_eq!(line[3].white.captured().count_ones(), 7);
        assert_eq!(line[3].middle().black, 0);
        assert!(line[3].black.is_none());
    }

    #[test]
    fn two_ways_are_no_solution() {
        let mut s = Solver::default();
        s.budget(1_000_000);
        // Either man can take the last piece.
        assert!(s.wins(&board("W:Wc3,e3:Bd4"), 1).unwrap());
        assert!(s.solution(&board("W:Wc3,e3:Bd4"), 5).unwrap().is_none());
    }

    /// Both the wins found here and the proofs that there is none, made without tables, against the tables.
    #[test]
    fn agrees_with_the_endgame_tables() {
        let Ok(tables) = Tables::open("../shashki/db") else {
            eprintln!("skipped: no endgame tables");
            return;
        };
        let tables = Arc::new(tables);
        let (mut r, mut s, mut judge) = (Random(7), Solver::default(), Judge::new(None));
        let (mut wins, mut holds) = (0, 0);
        while wins < 2_000 || holds < 300 {
            let mut b = Board { white: 0, black: 0, kings: 0 };
            for i in 0..2 + r.below(tables.max_pieces() - 1) {
                let at = r.pick(!b.occupied()).unwrap();
                if i == 0 || i > 1 && r.chance(0.5) {
                    b.white |= 1 << at
                } else {
                    b.black |= 1 << at
                }
                b.kings |= (r.chance(0.15) as u32) << at;
            }
            if !b.is_valid() {
                continue;
            }
            let outcome = |side| tables.outcome(&Position { board: b, side, quiet_plies: 0 }).unwrap();
            s.budget(20_000);
            if matches!(s.wins(&b, 5), Ok(true)) {
                assert!(matches!(outcome(Color::White), Outcome::Win(_)), "{b:?}");
                wins += 1;
            }
            if holds < 300 && judge.holds(&b, 4).is_some() {
                assert!(!matches!(outcome(Color::Black), Outcome::Loss(_)), "{b:?}");
                holds += 1;
            }
        }
    }
}
