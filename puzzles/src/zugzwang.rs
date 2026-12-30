//! Zugzwang: Black has to move and loses whatever he does, although White, had he to move instead, would not win.
//!
//! `Look` asks the tables and the engine, which is quick and can be wrong on boards that the tables do not have. What it
//! says steers the composer; `check` has the last word. `Garden` finds zugzwangs: small ones in the tables, and bigger
//! ones that grow from them.

use crate::proof::table_win;
use crate::random::Random;
use crate::solve::{ByBoard, moves_of_black, moves_of_white};
use crate::{neighbour, position, without};
use shashki::bitboard::{Bits, RANK_1, RANK_8, RANK_OF};
use shashki::board::{Black, White};
use shashki::score::WIN;
use shashki::{Board, Color, Engine, Limits, Options, Position, Tables};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

/// Whether White wins, as far as a look can tell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Say {
    Win,
    No,
    Unsure,
}

/// How long to look: while composing, and once more at what is chosen. Positions, and the scores from which White wins
/// and up to which he does not.
const QUICK: [(u64, i32, i32); 2] = [(200, 600, -250), (1_500, 180, 50)];
const LONG: [(u64, i32, i32); 2] = [(1_500, 700, -400), (8_000, 180, 50)];

/// How far Black has to be ahead on a board with more than nine pieces, or it could hardly be proved that White does not
/// win.
pub const CLEAR: i32 = 50;

pub struct Look {
    engine: Engine,
    tables: Arc<Tables>,
    /// What was said before, with Black to move and with White, and whether after a long look.
    said: [ByBoard<(bool, Say)>; 2],
    /// `CLEAR`, or less.
    clear: i32,
    /// So many times the positions. A composer has many boards to look at, `solution` has one.
    pub effort: u64,
}

impl Look {
    /// The engine has no network: with one the same time gives less than half as many puzzles.
    pub fn new(tables: Arc<Tables>) -> Look {
        let options = Options { hash_kb: 8 << 10, tables: Some(tables.clone()), ..Default::default() };
        Look {
            engine: Engine::new(&options).expect("memory for the search"),
            tables,
            said: Default::default(),
            clear: CLEAR,
            effort: 1,
        }
    }

    /// Asks for another lead of Black on full boards. What was said before does not count then.
    pub fn set_clear(&mut self, clear: i32) {
        if clear != self.clear {
            self.said = Default::default();
            self.clear = clear;
        }
    }

    /// Forgets what was said and searched. What the engine remembers of other boards can hide a zugzwang from it, however long
    /// it looks.
    pub fn forget(&mut self) {
        self.said = Default::default();
        self.engine.new_game();
    }

    pub fn say(&mut self, b: &Board, side: Color, long: bool) -> Say {
        let of = |win| if win { Say::Win } else { Say::No };
        // The engine does not search where there is only one move.
        let mut p = position(b, side);
        loop {
            if let Some(win) = table_win(Some(&self.tables), &p) {
                return of(win);
            }
            let moves = p.legal_moves();
            if moves.is_empty() {
                return of(p.side == Color::Black);
            }
            if moves.len() > 1 {
                break;
            }
            p = Position { quiet_plies: 0, ..p.make(moves[0]) };
        }
        let white = p.side == Color::White;
        if let Some(&(was_long, said)) = self.said[white as usize].get(&p.board)
            && (was_long || !long)
        {
            return said;
        }
        let (mut said, crowded) = (Say::Unsure, p.board.piece_count() > 9);
        for (nodes, high, low) in if long { LONG } else { QUICK } {
            self.engine.set_position(p, &[]);
            let info = self.engine.go(&Limits::nodes(self.effort * nodes), |_| ());
            let score = if white { info.score } else { -info.score };
            if score >= high {
                said = Say::Win;
                break;
            }
            if score <= if crowded { low.min(-self.clear) } else { low } {
                said = Say::No;
                break;
            }
        }
        if self.said[white as usize].len() > 1 << 20 {
            self.said[white as usize].clear();
        }
        self.said[white as usize].insert(p.board, (long, said));
        said
    }

    /// Whether it is zugzwang: Black need not capture, every move of his loses, and passing would save him.
    pub fn is_zugzwang(&mut self, b: &Board, long: bool) -> bool {
        if !b.is_valid() || b.white == 0 {
            return false;
        }
        let moves = moves_of_black(b);
        !moves.is_empty()
            && !moves[0].is_capture()
            && self.say(b, Color::Black, long) == Say::Win
            && self.say(b, Color::White, long) == Say::No
    }

    /// About how many moves White needs until Black has no more, when both play as the engine does.
    pub fn moves_to_end(&mut self, b: &Board, side: Color) -> u32 {
        let mut p = position(b, side);
        for ply in 0..80 {
            if p.legal_moves().is_empty() {
                return ply / 2;
            }
            self.engine.set_position(p, &[]);
            let info = self.engine.go(&Limits::nodes(1_000), |_| ());
            // It sees the end: from here the score counts the plies.
            if info.score.abs() > WIN - 100 {
                return (ply + (WIN - info.score.abs()) as u32).div_ceil(2);
            }
            let Some(best) = info.best() else { break };
            p = p.make(best);
        }
        40
    }
}

/// A zugzwang to end a puzzle with.
#[derive(Clone, Debug)]
pub struct Finale {
    pub board: Board,
    pub value: f64,
}

/// White moves after which the win is no longer the end of a combination but patient work.
pub const SLOW: u32 = 16;

/// What a zugzwang is worth, if it is one. Black should have many moves, each with its own answer, best a gift, and more
/// pieces than White.
pub fn finale(look: &mut Look, b: &Board) -> Option<Finale> {
    if !look.is_zugzwang(b, false) {
        return None;
    }
    let (mut only, mut gifts, mut slow, mut answers) = (0.0, 0.0, 0, BTreeSet::new());
    let moves = moves_of_black(b);
    for &m in moves.iter() {
        let next = b.make::<Black>(m);
        let good: Vec<_> = (moves_of_white(&next).iter().copied())
            .filter(|&w| look.say(&next.make::<White>(w), Color::Black, false) != Say::No)
            .collect();
        let length = look.moves_to_end(&next, Color::White);
        if length > SLOW {
            return None;
        }
        slow += length;
        if let [w] = good[..] {
            only += 1.0;
            answers.insert(w.from_to());
            let replies = moves_of_black(&next.make::<White>(w));
            gifts += (!w.is_capture() && replies.first().is_some_and(|r| r.is_capture())) as u32 as f64;
        }
    }
    let n = moves.len() as f64;
    let (white, black) = (b.white.count_ones() as f64, b.black.count_ones() as f64);
    // A man about to crown, or a king that can move, and still nothing helps.
    let proud = Bits(b.black & !b.kings).any(|s| RANK_OF[s as usize] <= 2) || moves.iter().any(|m| b.kings & m.from_bit() != 0);
    let value = 0.4 * n.min(6.0)
        + 1.5 * (n >= 2.0) as u32 as f64
        + 1.5 * only / n
        + 1.5 * (answers.len() as f64).min(3.0)
        + 1.5 * gifts.min(3.0)
        + 2.0 * (black - white).clamp(-2.0, 1.0)
        + 1.0 * proud as u32 as f64
        + 0.6 * (white + black)
        - 0.4 * (slow as f64 / n - 5.0).max(0.0)
        - 1.0 * (b.white & b.kings).count_ones() as f64;
    Some(Finale { board: *b, value })
}

/// Zugzwangs that have children. The best of each kind stay: a kind is how many pieces each side has, and how many
/// moves Black.
#[derive(Default)]
pub struct Garden {
    kinds: BTreeMap<(u32, u32, usize), Vec<Finale>>,
    seen: HashSet<Board>,
}

/// Finales of one kind.
const PLACES: usize = 8;

impl Garden {
    /// Small ones, by trying random boards in the tables.
    pub fn sow(&mut self, look: &mut Look, r: &mut Random, boards: u32) {
        for _ in 0..boards {
            let (white, black) = (1 + r.below(3), 2 + r.below(3));
            if white + black <= look.tables.max_pieces() && white <= black {
                let b = scattered(r, white, black);
                self.plant(look, b);
            }
        }
    }

    /// One child, of at most so many pieces.
    pub fn grow(&mut self, look: &mut Look, r: &mut Random, most: u32) {
        let Some(row) = self.kinds.values().nth(r.below(self.kinds.len() as u32) as usize) else { return };
        let mut b = row[r.below(row.len() as u32) as usize].board;
        for _ in 0..1 + r.below(2) {
            b = changed(r, &b);
        }
        let (white, black) = (b.white.count_ones(), b.black.count_ones());
        if white + black <= most && white <= black + 1 && black <= white + 3 {
            self.plant(look, b);
        }
    }

    fn plant(&mut self, look: &mut Look, b: Board) {
        if !self.seen.insert(b) {
            return;
        }
        let Some(mut f) = finale(look, &b) else { return };
        let kind = (b.white.count_ones(), b.black.count_ones(), moves_of_black(&b).len().min(6));
        let row = self.kinds.get(&kind).map_or(&[][..], |row| row);
        if row.len() == PLACES && row[PLACES - 1].value >= f.value || !look.is_zugzwang(&b, true) {
            return;
        }
        // Pieces without which it is zugzwang all the same.
        f.value -= 1.5 * Bits(b.occupied()).filter(|&s| look.is_zugzwang(&without(&b, s), false)).count() as f64;
        // Of two that differ in one step of one piece the better.
        let twin = row.iter().position(|o| differ(&o.board, &b) <= 2);
        if twin.is_some_and(|i| row[i].value >= f.value) {
            return;
        }
        let row = self.kinds.entry(kind).or_default();
        twin.map(|i| row.remove(i));
        row.insert(row.partition_point(|o| o.value >= f.value), f);
        row.truncate(PLACES);
    }

    /// All of them, the best first.
    pub fn harvest(self) -> Vec<Finale> {
        let mut all: Vec<Finale> = self.kinds.into_values().flatten().collect();
        all.sort_by(|x, y| y.value.total_cmp(&x.value));
        all
    }
}

/// On how many squares two boards are not the same.
pub fn differ(a: &Board, b: &Board) -> u32 {
    (a.white ^ b.white).count_ones() + (a.black ^ b.black).count_ones()
}

fn put(b: &mut Board, s: u32, white: bool, king: bool) {
    *(if white { &mut b.white } else { &mut b.black }) |= 1 << s;
    b.kings |= (king as u32) << s;
}

/// A random board, mostly men.
fn scattered(r: &mut Random, white: u32, black: u32) -> Board {
    let mut b = Board { white: 0, black: 0, kings: 0 };
    for i in 0..white + black {
        let (is_white, king) = (i < white, r.chance(0.1));
        let last = if is_white { RANK_8 } else { RANK_1 };
        if let Some(s) = r.pick(!b.occupied() & !if king { 0 } else { last }) {
            put(&mut b, s, is_white, king);
        }
    }
    b
}

/// The same board with a piece or two more, one less, or one elsewhere.
fn changed(r: &mut Random, b: &Board) -> Board {
    let mut b = *b;
    let man = |b: &mut Board, r: &mut Random, white: bool| {
        if let Some(s) = r.pick(!b.occupied() & !if white { RANK_8 } else { RANK_1 }) {
            put(b, s, white, false);
        }
    };
    let what = r.below(8);
    match what {
        0 => man(&mut b, r, false),
        1 => man(&mut b, r, true),
        2 => {
            man(&mut b, r, false);
            man(&mut b, r, true);
        }
        3 | 4 => {
            // Two that block each other: a white man right below a black one.
            let free = !b.occupied();
            if let Some(s) = r.pick(free & !RANK_1) {
                let t = neighbour(s, 2 + r.below(2));
                if t < 32 && free >> t & 1 != 0 {
                    put(&mut b, s, false, false);
                    put(&mut b, t, true, false);
                }
            }
        }
        _ => {
            if let Some(s) = r.pick(b.occupied()) {
                let (white, king) = (b.white >> s & 1 != 0, b.kings >> s & 1 != 0);
                b = without(&b, s);
                let t = neighbour(s, r.below(4));
                if what == 5 {
                    man(&mut b, r, white);
                } else if what == 6 && t < 32 && b.occupied() >> t & 1 == 0 {
                    put(&mut b, t, white, king);
                }
            }
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Checker;
    use crate::proof::tests::tables;

    #[test]
    fn a_lost_position_is_not_always_zugzwang() {
        let Some(tables) = tables(4) else { return };
        let (mut checker, mut look) = (Checker::new(Some(tables.clone()), 10_000, &[]), Look::new(tables));
        // The last is one. Before it: White wins whoever is to move; Black has to capture; Black holds.
        for (is_one, fen) in [
            (false, "B:WKa1,Kc1,Ke1:Bh8"),
            (false, "B:Wa1,d4:Be5,h8"),
            (false, "B:Wa1,c1:Bf8,h8"),
            (true, "B:Wc1,g3,d4:Ba3,g5,d6"),
        ] {
            let b = fen.parse::<Position>().unwrap().board;
            assert_eq!((look.is_zugzwang(&b, true), checker.zugzwang(&b).is_some()), (is_one, is_one), "{fen}");
        }
    }

    /// The garden finds small zugzwangs in the tables and bigger ones from them, and most of these can be proved.
    #[test]
    fn a_garden_grows() {
        let Some(tables) = tables(4) else { return };
        let (mut look, mut r, mut garden) = (Look::new(tables.clone()), Random(1), Garden::default());
        garden.sow(&mut look, &mut r, 50_000);
        for _ in 0..2_000 {
            garden.grow(&mut look, &mut r, 9);
        }
        let all = garden.harvest();
        let mut checker = Checker::new(Some(tables), 20_000, &[]);
        let good = all.iter().filter(|f| checker.zugzwang(&f.board).is_some()).count();
        println!("{} zugzwangs, {good} proved", all.len());
        assert!(all.iter().any(|f| f.board.piece_count() > 6) && 10 * good >= 9 * all.len());
    }
}
