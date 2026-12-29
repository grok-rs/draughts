//! Forced wins for White, exactly.
//!
//! White wins when Black, to move, has no move: every piece is captured or locked. The search tries all white moves
//! but follows only those that leave Black little choice; for Black it tries every reply. So a win it reports is a
//! win, and a win that needs a move which leaves Black free is not seen. `refute` covers those.

use crate::position;
use shashki::board::{Black, White};
use shashki::movegen::generate;
use shashki::moves::MoveList;
use shashki::{Board, Color, Move};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// The search has used up its budget.
#[derive(Debug)]
pub struct TooHard;

/// A quick hash for boards. The tables of the solver are its bottleneck, and unlike the hash of the standard library
/// this one gives a set the same order in every run.
#[derive(Default)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_u32(b as u32));
    }
    fn write_u32(&mut self, x: u32) {
        self.0 = (self.0.rotate_left(23) ^ x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
}

pub type Boards = HashSet<Board, BuildHasherDefault<Quick>>;
pub type ByBoard<T> = HashMap<Board, T, BuildHasherDefault<Quick>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Wins,
    /// Not in this many moves.
    NotYet,
    /// Not in any number of moves: no line was cut off because the moves ran out.
    Never,
}

/// Stands in the memory for `Never`.
const NEVER: u8 = 254;

pub struct Solver {
    /// A quiet move by White is followed if it leaves Black at most this many replies without a capture.
    pub free_replies: usize,
    /// For each board with White to move: no win in this many moves; a win in this many (255: none known).
    known: ByBoard<(u8, u8)>,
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
        Solver { free_replies, known: HashMap::default(), left: 0 }
    }

    /// Starts a new problem with a budget of white decisions.
    pub fn budget(&mut self, decisions: u64) {
        self.left = decisions;
        if self.known.len() > 1 << 19 {
            self.known.clear();
        }
    }

    /// Whether White, to move, forces a win in at most `n` moves.
    pub fn wins(&mut self, b: &Board, n: u8) -> Result<bool, TooHard> {
        Ok(self.look(b, n)? == Answer::Wins)
    }

    /// The same after a white move, which counts as one of the `n`.
    pub fn wins_after(&mut self, b: &Board, n: u8) -> Result<bool, TooHard> {
        Ok(self.look_after(b, n)? == Answer::Wins)
    }

    /// What is known already.
    fn recall(&self, b: &Board, n: u8) -> Option<Answer> {
        match *self.known.get(b)? {
            (_, yes) if n >= yes => Some(Answer::Wins),
            (NEVER, _) => Some(Answer::Never),
            (no, _) if n <= no => Some(Answer::NotYet),
            _ => None,
        }
    }

    fn look(&mut self, b: &Board, n: u8) -> Result<Answer, TooHard> {
        if n == 0 {
            return Ok(Answer::NotYet);
        }
        if let Some(answer) = self.recall(b, n) {
            return Ok(answer);
        }
        self.left = self.left.checked_sub(1).ok_or(TooHard)?;
        let mut answer = Answer::Never;
        for &m in moves_of_white(b).iter() {
            match self.look_after(&b.make::<White>(m), n)? {
                Answer::Wins => {
                    answer = Answer::Wins;
                    break;
                }
                Answer::NotYet => answer = Answer::NotYet,
                Answer::Never => (),
            }
        }
        let entry = self.known.entry(*b).or_insert((0, 255));
        match answer {
            Answer::Wins => entry.1 = entry.1.min(n),
            Answer::NotYet => entry.0 = entry.0.max(n),
            Answer::Never => entry.0 = NEVER,
        }
        Ok(answer)
    }

    fn look_after(&mut self, b: &Board, n: u8) -> Result<Answer, TooHard> {
        let mut list = MoveList::new();
        let captures = generate::<Black>(b, &mut list);
        if list.is_empty() {
            return Ok(Answer::Wins);
        }
        if !captures && list.len() > self.free_replies {
            return Ok(Answer::Never);
        }
        if n <= 1 {
            return Ok(Answer::NotYet);
        }
        if let [only] = list[..] {
            return self.look(&b.make::<Black>(only), n - 1);
        }
        // One reply that holds is enough, so first those that are known, and then those that leave White few moves and
        // take much.
        let mut replies: Vec<(i32, Board)> = Vec::with_capacity(list.len());
        for &r in list.iter() {
            let next = b.make::<Black>(r);
            match self.recall(&next, n - 1) {
                Some(Answer::Wins) => continue,
                Some(holds) => return Ok(holds),
                None => (),
            }
            let mut white = MoveList::new();
            let forced = generate::<White>(&next, &mut white);
            let freedom = white.len() as i32 * if forced { 1 } else { 2 };
            replies.push((freedom - 2 * r.captured().count_ones() as i32, next));
        }
        replies.sort_by_key(|x| x.0);
        for (_, next) in replies {
            match self.look(&next, n - 1)? {
                Answer::Wins => (),
                holds => return Ok(holds),
            }
        }
        Ok(Answer::Wins)
    }

    /// The smallest number of moves, up to `limit`.
    pub fn shortest(&mut self, b: &Board, limit: u8) -> Result<Option<u8>, TooHard> {
        // Most boards have no win at all, and this says so at once.
        if !self.wins(b, limit)? {
            return Ok(None);
        }
        for n in 1..limit {
            if self.wins(b, n)? {
                return Ok(Some(n));
            }
        }
        Ok(Some(limit))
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub before: Board,
    pub white: Move,
    /// `None` after the last move.
    pub black: Option<Move>,
    /// How many answers Black can choose from.
    pub replies: usize,
}

impl Step {
    /// A step that Black has not answered.
    pub fn new(before: Board, white: Move) -> Step {
        Step { before, white, black: None, replies: moves_of_black(&before.make::<White>(white)).len() }
    }

    /// Whether White captures nothing, and Black need not capture and has a choice.
    pub fn is_quiet(&self) -> bool {
        self.replies > 1 && !self.white.is_capture() && !moves_of_black(&self.middle())[0].is_capture()
    }

    /// The board after the white move.
    pub fn middle(&self) -> Board {
        self.before.make::<White>(self.white)
    }
}

/// A solution from its text, White and Black in turn. `None` if a move is not legal.
pub fn replay<'a>(first: &Board, moves: impl IntoIterator<Item = &'a str>) -> Option<Vec<Step>> {
    let mut at = position(first, Color::White);
    let mut line: Vec<Step> = Vec::new();
    for text in moves {
        let m = at.parse_move(text).ok()?;
        if at.side == Color::White {
            line.push(Step::new(at.board, m));
        } else {
            line.last_mut()?.black = Some(m);
        }
        at = at.make(m);
    }
    (!line.is_empty()).then_some(line)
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

    fn some_board(r: &mut Random, pieces: u32) -> Board {
        let mut b = Board { white: 0, black: 0, kings: 0 };
        for i in 0..pieces {
            let at = r.pick(!b.occupied()).unwrap();
            if i == 0 || i > 1 && r.chance(0.5) {
                b.white |= 1 << at
            } else {
                b.black |= 1 << at
            }
            b.kings |= (r.chance(0.15) as u32) << at;
        }
        b
    }

    /// What `wins` means, word for word: no memory, no order, no early end.
    fn plainly(b: &Board, n: u8) -> bool {
        n > 0
            && moves_of_white(b).iter().any(|&m| {
                let middle = b.make::<White>(m);
                let replies = moves_of_black(&middle);
                let free = replies.first().is_some_and(|r| !r.is_capture()) && replies.len() > 2;
                replies.is_empty() || n > 1 && !free && replies.iter().all(|&r| plainly(&middle.make::<Black>(r), n - 1))
            })
    }

    #[test]
    fn all_short_cuts_give_the_plain_answer() {
        let (mut r, mut s, mut wins) = (Random(3), Solver::default(), 0);
        for i in 0..20_000 {
            let b = some_board(&mut r, 3 + i % 12);
            if b.is_valid() {
                s.budget(u64::MAX);
                let n = 1 + r.below(5) as u8;
                let answer = s.wins(&b, n).unwrap();
                assert_eq!(answer, plainly(&b, n), "{b:?} in {n}");
                wins += answer as u32;
            }
        }
        assert!(wins > 500, "{wins}");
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
        // Most boards are won, and no effort proves the contrary.
        judge.first = 1_000;
        let (mut wins, mut holds) = (0, 0);
        while wins < 2_000 || holds < 100 {
            let pieces = 2 + r.below(tables.max_pieces() - 1);
            let b = some_board(&mut r, pieces);
            if !b.is_valid() {
                continue;
            }
            let outcome = |side| tables.outcome(&position(&b, side)).unwrap();
            s.budget(20_000);
            if matches!(s.wins(&b, 5), Ok(true)) {
                assert!(matches!(outcome(Color::White), Outcome::Win(_)), "{b:?}");
                wins += 1;
            }
            if holds < 100 && judge.holds(&position(&b, Color::Black), 1).is_some() {
                assert!(!matches!(outcome(Color::Black), Outcome::Loss(_)), "{b:?}");
                holds += 1;
            }
        }
    }
}
