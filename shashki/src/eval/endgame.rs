//! Endgame principles: hand-written knowledge of endings, by method, not by
//! tables.
//!
//! A principle recognises a material, and for it *replaces* the evaluation with a
//! score that follows a staged plan, so that the search steps from one stage
//! to the next. Only the board and the side to move are seen, never the
//! clock or the ply: `Cached` and the transposition table keep values by
//! board and side alone.
//!
//! Three or more kings against a lone king, Petrov's triangle:
//!
//! 1. the main road a1-h8 is ours, the lone king is off it; if it holds the
//!    road against three pieces the game is a draw (five-move rule);
//! 2. both double roads a7-g1 and b8-h2 hold a king of ours, the lone king
//!    on neither;
//! 3. the triple roads a3-f8 and c1-h6 as well: a hook c5+f4 or d6+e3 with
//!    the main road does it, and leaves the lone king the corners of the
//!    kosyak, a5 d8 e1 h4;
//! 4. the triangle: the road king on c3 or f6 with a hook; the search sees
//!    the catch from here.
//!
//! Three pieces or more against a lone king, with men and a king: a run to the
//! crown until three kings stand, then Petrov's triangle. Won by method, below
//! his first stage, while the lone king cannot stop it:
//!
//! 1. a king of ours keeps the main road and nothing hangs, now and a move
//!    later, whatever the lone king does;
//! 2. a king and two men only: the king does not stand on the main road ahead
//!    of its own man, which shuts it in, and the men are not both on one of
//!    three low lines or under it, where the lone king holds them both.
//!
//! With three pieces the way to the end is then 16 plies and 3 for each row the
//! men have to go, give or take 4, and it hardly matters where the kings stand
//! (shortest wins computed offline, without those of 9 plies or less). So the
//! rows are the score.
//!
//! Two or more kings against a lone man: won while the man is far from the
//! crown. Every quiet position of two to four kings against a man is won by
//! the tables when the man has 3 rows to go (2 if the kings move), and with
//! three kings or more 2 rows (1 if the kings move); nearer, it may crown
//! and draw. This is what the catch of a king leaves against a king and a man.
//!
//! Three or more kings against a king and one or two men: not always won, so
//! the network judges it, and two principles guide the kings:
//!
//! 1. push the king off its lines: every diagonal it can still go to safely
//!    counts for it, and every safe square on them;
//! 2. the shot: give a king so that they must take, and take the king or the
//!    men so that what is left is won by a principle above.

use crate::bitboard::{Bits, MAIN_ROAD, RANK_OF, square};
use crate::board::{Black, Board, Side, White};
use crate::eval::Evaluator;
use crate::movegen::{captures, has_capture, king_reach, quiets};
use crate::moves::{Move, MoveList};
use crate::score::{EVAL_LIMIT, METHOD, per_ply};

/// One square, from its name.
const fn at(name: &[u8; 2]) -> u32 {
    1 << square((name[0] - b'a') as u32, (name[1] - b'1') as u32)
}

const fn set(names: &[&[u8; 2]]) -> u32 {
    let (mut m, mut i) = (0, 0);
    while i < names.len() {
        m |= at(names[i]);
        i += 1;
    }
    m
}

pub const DOUBLE_A7G1: u32 = set(&[b"a7", b"b6", b"c5", b"d4", b"e3", b"f2", b"g1"]);
pub const DOUBLE_B8H2: u32 = set(&[b"b8", b"c7", b"d6", b"e5", b"f4", b"g3", b"h2"]);
pub const TRIPLE_A3F8: u32 = set(&[b"a3", b"b4", b"c5", b"d6", b"e7", b"f8"]);
pub const TRIPLE_C1H6: u32 = set(&[b"c1", b"d2", b"e3", b"f4", b"g5", b"h6"]);
pub const KOSYAK: u32 = set(&[
    b"a5", b"b6", b"c7", b"d8", b"e1", b"f2", b"g3", b"h4", b"b4", b"c3", b"d2", b"e7", b"f6", b"g5",
]);
/// All diagonals of two squares or more: the five roads, the four sides of the
/// kosyak, the short sides of the triple roads and the two at the corners.
const LINES: [u32; 13] = [
    MAIN_ROAD,
    DOUBLE_A7G1,
    DOUBLE_B8H2,
    TRIPLE_A3F8,
    TRIPLE_C1H6,
    set(&[b"a5", b"b6", b"c7", b"d8"]),
    set(&[b"e1", b"f2", b"g3", b"h4"]),
    set(&[b"a5", b"b4", b"c3", b"d2", b"e1"]),
    set(&[b"d8", b"e7", b"f6", b"g5", b"h4"]),
    set(&[b"a3", b"b2", b"c1"]),
    set(&[b"f8", b"g7", b"h6"]),
    set(&[b"a7", b"b8"]),
    set(&[b"g1", b"h2"]),
];
/// The only squares off the five roads.
pub const CORNERS: u32 = set(&[b"a5", b"d8", b"e1", b"h4"]);
/// Where a double road crosses a triple road.
pub const KEY: u32 = set(&[b"c5", b"d6", b"e3", b"f4"]);
/// For every king on a key square: they lead from the double roads to the
/// triple roads, and a stage alone does not say that a king went there.
const KEY_SQUARE: i32 = 30;
const HOOKS: [u32; 2] = [set(&[b"c5", b"f4"]), set(&[b"d6", b"e3"])];
/// Where the road king of the triangle stands.
const APEX: u32 = set(&[b"c3", b"f6"]);

/// Won by method, before the road is ours. Each stage adds `STEP`.
pub const WON: i32 = 5000;
const STEP: i32 = 150;
/// For every square the lone king can go to without being taken at once, of
/// at most `MOST_ROOM`, counted so that every won score is at least `WON`.
const ROOM: i32 = 8;
const MOST_ROOM: i32 = 13;
/// The lone king is to move and every move of it is taken.
const CAUGHT: i32 = 6400;
/// A draw by principle: what `search::drawn_score` gives three kings against one.
pub const DRAWN: i32 = 18;
/// The same for two kings against one.
const PAIR_DRAWN: i32 = 9;
/// For every row to go until three kings stand.
const ROW: i32 = 100;
/// The low lines, each with what lies under it: a5-e1, e1-h4, and d2-f4.
const LOW: [u32; 3] = [
    set(&[b"a5", b"b4", b"c3", b"d2", b"e1", b"a3", b"b2", b"c1", b"a1"]),
    set(&[b"e1", b"f2", b"g3", b"h4", b"g1", b"h2"]),
    set(&[b"d2", b"e3", b"f4", b"f2", b"g3"]),
];
/// Kings against a man far from the crown: as sure as a caught king, and the
/// man must move, so the search finds its capture.
const RUN_DOWN: i32 = CAUGHT;
/// The shot is there: three plies from such an ending, and less than having it.
const SHOT: i32 = CAUGHT - 200;
// Two men have at most 14 rows to go.
const _: () = assert!(WON - 14 * ROW > METHOD + 60 * per_ply(WON));
const _: () = assert!(CAUGHT < EVAL_LIMIT && WON + 6 * STEP + 3 * KEY_SQUARE + ROOM * MOST_ROOM < CAUGHT);

/// An evaluator that plays some endings by method.
#[derive(Debug)]
pub struct Endgame<E> {
    eval: E,
    on: bool,
}

impl<E> Endgame<E> {
    pub fn new(eval: E, on: bool) -> Endgame<E> {
        Endgame { eval, on }
    }
}

impl<E: Evaluator> Evaluator for Endgame<E> {
    #[inline(always)]
    fn evaluate<S: Side>(&mut self, b: &Board, ply: usize) -> i32 {
        if self.on
            && let Some(score) = principle::<S>(b)
        {
            return score;
        }
        let score = self.eval.evaluate::<S>(b, ply);
        if self.on && hunted(b) { score + guide::<S>(b) } else { score }
    }

    #[inline(always)]
    fn note<S: Side>(&mut self, b: &Board) {
        self.eval.note::<S>(b);
    }

    #[inline(always)]
    fn prepare<S: Side>(&self, b: &Board) {
        self.eval.prepare::<S>(b);
    }

    #[inline(always)]
    fn fades(&self) -> bool {
        self.on
    }

    #[inline(always)]
    fn careful<S: Side>(&self, b: &Board) -> bool {
        self.on && (known(b) || escorted(b))
    }
}

/// Whether a principle knows the material: two kings or more against a lone
/// king or a lone man. A few bit operations, as it is asked at every node.
#[inline(always)]
fn known(b: &Board) -> bool {
    let (white, black) = (b.white.count_ones(), b.black.count_ones());
    let kings = |p: u32| p & !b.kings == 0;
    white.min(black) == 1 && white.max(black) >= 2 && if white == 1 { kings(b.black) } else { kings(b.white) }
}

/// Men and a king, three pieces or more, against a lone king.
#[inline(always)]
fn escorted(b: &Board) -> bool {
    let (white, black) = (b.white.count_ones(), b.black.count_ones());
    let (many, lone) = if white == 1 { (b.black, b.white) } else { (b.white, b.black) };
    white.min(black) == 1 && white.max(black) >= 3 && lone & b.kings != 0 && many & b.kings != 0 && many & !b.kings != 0
}

/// Three kings or more against a king and one or two men: not always won, as
/// a man can run to the crown or shield its king, so the network judges it,
/// and the guide shows the way to the catch.
#[inline(always)]
fn hunted(b: &Board) -> bool {
    let kings = |p: u32| p & !b.kings == 0 && p.count_ones() >= 3;
    let king_and_men = |p: u32| (p & b.kings).count_ones() == 1 && (2..=3).contains(&p.count_ones());
    (kings(b.white) && king_and_men(b.black)) || (kings(b.black) && king_and_men(b.white))
}

/// The guide for the side to move `S` in a `hunted` ending.
#[inline(never)]
fn guide<S: Side>(b: &Board) -> i32 {
    if b.own::<S>() & !b.kings == 0 { guidance::<S>(b) } else { -guidance::<S::Opp>(b) }
}

/// For the side `T` with the kings: how far the enemy king is pushed off its
/// lines, the men left where they stand.
fn guidance<T: Side>(b: &Board) -> i32 {
    let (kings, enemy) = (b.own::<T>(), b.enemy::<T>());
    let lone = enemy & b.kings;
    let safe = |to: u32| {
        let here = 1 << to;
        let after = if T::WHITE {
            Board { white: kings, black: here | (enemy & !lone), kings: kings | here }
        } else {
            Board { white: here | (enemy & !lone), black: kings, kings: kings | here }
        };
        !has_capture::<T>(&after)
    };
    let free = Bits(king_reach(lone.trailing_zeros(), b.occupied())).filter(|&to| safe(to)).fold(0, |m, to| m | 1u32 << to);
    let lines = LINES.iter().filter(|&&line| line & free != 0).count() as i32;
    let room = free.count_ones() as i32;
    GUIDE - GUIDE_LINE * lines + GUIDE_ROOM * (MOST_ROOM - room).max(0)
}

/// A line the enemy king has lost, and a square of room. In the men exam (three
/// kings against king and man, hard starts, 25k nodes) no guide won 60%,
/// Petrov's roads and the room 65%, the lines and the room 75%, and with the
/// shot 87%; roads on top of that did worse.
const GUIDE_LINE: i32 = 32;
const GUIDE_ROOM: i32 = 4;
/// Keeps a won ending above a drawn one however many lines are left.
const GUIDE: i32 = 120;

/// The shot in a `hunted` ending, for the side to move `S`: it has one, or it
/// has the lone king and every move of it loses at once.
#[inline(never)]
fn shooting<S: Side>(b: &Board) -> Option<i32> {
    let mut list = MoveList::new();
    quiets::<S>(b, &mut list);
    if b.own::<S>() & !b.kings == 0 && b.own::<S>().count_ones() >= 3 {
        let hit = |&m: &Move| {
            let after = b.make::<S>(m);
            if !has_capture::<S::Opp>(&after) {
                return false;
            }
            let mut replies = MoveList::new();
            captures::<S::Opp>(&after, &mut replies);
            replies.iter().all(|&r| takes_and_wins::<S>(&after.make::<S::Opp>(r)))
        };
        list.iter().any(hit).then_some(SHOT)
    } else {
        list.iter().all(|&m| takes_and_wins::<S::Opp>(&b.make::<S>(m))).then_some(-SHOT)
    }
}

/// Whether `T` can take so that nothing is left, or an ending won by principle
/// in which nothing of ours hangs.
fn takes_and_wins<T: Side>(b: &Board) -> bool {
    if !has_capture::<T>(b) {
        return false;
    }
    let mut list = MoveList::new();
    captures::<T>(b, &mut list);
    list.iter().any(|&m| {
        let left = b.make::<T>(m);
        left.enemy::<T>() == 0
            || known(&left) && !has_capture::<T::Opp>(&left) && recognise::<T::Opp>(&left).is_some_and(|score| score <= -WON)
    })
}

/// The stage on Petrov's roads, and the bonus for key squares: the main road
/// ours and not the lone king's, then the double roads, the triple roads, the
/// triangle.
fn progress(kings: u32, lone: u32) -> (i32, i32) {
    let road = kings & MAIN_ROAD != 0 && lone & MAIN_ROAD == 0;
    if !road {
        return (0, 0);
    }
    let held = |line: u32| (kings & line != 0 && lone & line == 0) as i32;
    let doubles = held(DOUBLE_A7G1) + held(DOUBLE_B8H2);
    let mut stage = 1 + doubles;
    if doubles == 2 {
        stage += held(TRIPLE_A3F8) + held(TRIPLE_C1H6);
        if stage == 5 && kings & APEX != 0 && HOOKS.iter().any(|&h| kings & h == h) {
            stage = 6;
        }
    }
    (stage, KEY_SQUARE * (kings & KEY).count_ones() as i32)
}

/// The score by principle for the side to move `S`, `None` for any other
/// material.
#[inline(always)]
pub fn principle<S: Side>(b: &Board) -> Option<i32> {
    if known(b) {
        recognise::<S>(b)
    } else if hunted(b) {
        shooting::<S>(b)
    } else if escorted(b) {
        let strong = b.enemy::<S>().count_ones() == 1;
        // White is the side with the men.
        let score = if strong == S::WHITE { run(b, strong) } else { run(&b.flipped(), strong) };
        if strong { score } else { score.map(|s| -s) }
    } else {
        None
    }
}

#[inline(never)]
fn recognise<S: Side>(b: &Board) -> Option<i32> {
    let (own, enemy) = (b.own::<S>(), b.enemy::<S>());
    let lone_king = |p: u32| p.count_ones() == 1 && p & b.kings == p;
    let lone_man = |p: u32| p.count_ones() == 1 && p & b.kings == 0;
    let kings = |p: u32, n: u32| p & !b.kings == 0 && p.count_ones() >= n;
    if lone_man(enemy) && kings(own, 2) {
        far::<S>(b, true).then_some(RUN_DOWN)
    } else if lone_man(own) && kings(enemy, 2) {
        far::<S::Opp>(b, false).then_some(-RUN_DOWN)
    } else if lone_king(enemy) && kings(own, 3) {
        petrov::<S>(b, true)
    } else if lone_king(own) && kings(enemy, 3) {
        petrov::<S::Opp>(b, false).map(|s| -s)
    } else if lone_king(enemy) && kings(own, 2) {
        Some(pair::<S>(b, true))
    } else if lone_king(own) && kings(enemy, 2) {
        Some(-pair::<S::Opp>(b, false))
    } else {
        None
    }
}

/// Whether the lone man of the side against `T` is too far from the crown to
/// save the game (see the module's note: tables, offline, no exception).
fn far<T: Side>(b: &Board, kings_to_move: bool) -> bool {
    let rank = RANK_OF[b.enemy::<T>().trailing_zeros() as usize] as u32;
    // Black men crown on the first row, White men on the eighth.
    let rows = if T::WHITE { rank } else { 7 - rank };
    let many = b.own::<T>().count_ones() >= 3;
    rows >= 3 - many as u32 - kings_to_move as u32
}

/// The catch: a quiet move of `T` after which the lone king must take, and is
/// taken wherever it lands.
fn shot<T: Side>(b: &Board) -> bool {
    let mut list = MoveList::new();
    quiets::<T>(b, &mut list);
    list.iter().any(|&m| {
        let after = b.make::<T>(m);
        let mut replies = MoveList::new();
        captures::<T::Opp>(&after, &mut replies) && replies.iter().all(|&r| has_capture::<T>(&after.make::<T::Opp>(r)))
    })
}

/// Whether every move of the lone king lands where it is taken.
fn cornered<T: Side>(b: &Board) -> bool {
    let (kings, lone) = (b.own::<T>(), b.enemy::<T>());
    Bits(king_reach(lone.trailing_zeros(), b.occupied())).all(|to| {
        let here = 1 << to;
        let after = if T::WHITE {
            Board { white: kings, black: here, kings: kings | here }
        } else {
            Board { white: here, black: kings, kings: kings | here }
        };
        has_capture::<T>(&after)
    })
}

/// Two kings against one: a draw (five-move rule) unless it is caught now.
fn pair<T: Side>(b: &Board, strong_to_move: bool) -> i32 {
    let caught = if strong_to_move { shot::<T>(b) } else { cornered::<T>(b) };
    if caught { CAUGHT } else { PAIR_DRAWN }
}

/// The run of White's men to the crown against a lone king, from White's point
/// of view: a win by method, or `None` if the lone king may stop it.
#[inline(never)]
fn run(b: &Board, strong_to_move: bool) -> Option<i32> {
    let (kings, men) = (b.white & b.kings, b.white & !b.kings);
    let reach = king_reach(b.black.trailing_zeros(), b.occupied());
    let room = Bits(reach).filter(|&to| !has_capture::<White>(&with_king(b, to))).count() as i32;
    if if strong_to_move { shot::<White>(b) } else { room == 0 } {
        return Some(CAUGHT);
    }
    if kings.count_ones() == 1 && men.count_ones() == 2 {
        let ahead = |man: u32| Bits(kings & MAIN_ROAD).any(|king| RANK_OF[king as usize] > RANK_OF[man as usize]);
        if Bits(men & MAIN_ROAD).any(ahead) || LOW.iter().any(|&low| men & !low == 0) {
            return None;
        }
    }
    if !if strong_to_move { keeps(b, true) } else { lasts(b, true) } {
        return None;
    }
    // The rows of the two men that lead.
    let (first, second) = Bits(men).map(|man| 7 - RANK_OF[man as usize] as i32).fold((7, 7), |(first, second), rows| {
        if rows < first { (rows, first) } else { (first, second.min(rows)) }
    });
    let (stage, key) = progress(kings, b.black);
    let plan = match kings.count_ones() {
        1 => -ROW * (first + second),
        2 => -ROW * first,
        _ => STEP * stage + key,
    };
    Some(WON + plan + ROOM * (MOST_ROOM - room).max(0))
}

/// The board with Black's lone king on another square.
fn with_king(b: &Board, to: u32) -> Board {
    Board { white: b.white, black: 1 << to, kings: b.white & b.kings | 1 << to }
}

/// Whether White, to move, has a quiet move that leaves a king of it on the
/// main road and nothing hanging, and if `again`, for one round more.
fn keeps(b: &Board, again: bool) -> bool {
    let firm = |b: &Board| b.white & b.kings & MAIN_ROAD != 0 && !has_capture::<Black>(b);
    // It hardly ever has no such move then.
    if !again && firm(b) {
        return true;
    }
    let mut list = MoveList::new();
    quiets::<White>(b, &mut list);
    list.iter().any(|&m| {
        let after = b.make::<White>(m);
        firm(&after) && (!again || lasts(&after, false))
    })
}

/// The same with the lone king to move.
fn lasts(b: &Board, again: bool) -> bool {
    Bits(king_reach(b.black.trailing_zeros(), b.occupied())).all(|to| {
        let after = with_king(b, to);
        has_capture::<White>(&after) || keeps(&after, again)
    })
}

/// Petrov's triangle for the side `T` with the kings, from its point of view.
fn petrov<T: Side>(b: &Board, strong_to_move: bool) -> Option<i32> {
    let (kings, lone) = (b.own::<T>(), b.enemy::<T>());
    let three = kings.count_ones() == 3;
    let occ = b.occupied();
    let from = lone.trailing_zeros();
    // Whether the lone king could stand on `to` without being taken at once.
    let safe = |to: u32| {
        let here = 1 << to;
        let after = if T::WHITE {
            Board { white: kings, black: here, kings: kings | here }
        } else {
            Board { white: here, black: kings, kings: kings | here }
        };
        !has_capture::<T>(&after)
    };
    let reach = king_reach(from, occ);
    // The catch comes before every other principle.
    let room = Bits(reach).filter(|&to| safe(to)).count() as i32;
    if if strong_to_move { shot::<T>(b) } else { room == 0 } {
        return Some(CAUGHT);
    }
    // A lone king holds the main road against three pieces (five-move rule)
    // while no king of ours stands on it and it can go to a safe square of
    // it; when we are to move, it must already stand there. One that must
    // leave the road is lost. Four kings take it off the road in at most
    // nine plies (tables, offline).
    let ours = kings & MAIN_ROAD != 0;
    let holds = !ours && (!strong_to_move || lone & MAIN_ROAD != 0) && Bits(reach & MAIN_ROAD).any(safe);
    if three && holds {
        return Some(DRAWN);
    }
    let (stage, key) = progress(kings, lone);
    Some(WON + STEP * stage + key + ROOM * (MOST_ROOM - room).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Position;

    #[test]
    fn masks() {
        assert_eq!(DOUBLE_A7G1, 0x8112_2440);
        assert_eq!(DOUBLE_B8H2, 0x0224_4881);
        assert_eq!(TRIPLE_A3F8, 0x0000_03F0);
        assert_eq!(TRIPLE_C1H6, 0x0FC0_0000);
        assert_eq!(KOSYAK, 0x448F_F122);
        assert_eq!(CORNERS, 0x0009_9000);
        assert_eq!(KEY, 0x0300_00C0);
        assert_eq!(!(MAIN_ROAD | DOUBLE_A7G1 | DOUBLE_B8H2 | TRIPLE_A3F8 | TRIPLE_C1H6), CORNERS);
    }

    /// Won by method whenever a king of ours stands on the main road, also
    /// before it does; found wrong by the tables, offline.
    #[test]
    fn the_road_is_ours_or_held() {
        let score = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            if p.side == crate::Color::White { principle::<White>(&p.board) } else { principle::<Black>(&p.board) }.unwrap()
        };
        for fen in ["W:WKf6,Kg7,Kd4:BKe5", "W:WKe5,Kf6,Kg7:BKh8", "W:WKc5,Kf4,Kd2:BKa5", "W:WKh8,Ka1,Kd2:BKd8"] {
            assert!(score(fen) >= WON, "{fen}");
        }
        for fen in ["B:WKe5,Ka1,Kc3:BKa3", "B:WKf6,Kg7,Kh8:BKe5"] {
            assert!(score(fen) <= -WON, "{fen}");
        }
        // Nothing of ours on the road, and the lone king on it or going there.
        assert_eq!(score("W:WKc5,Kf4,Kd2:BKd4"), DRAWN);
        assert_eq!(score("B:WKc5,Kf4,Kd2:BKd4"), -DRAWN);
    }

    #[test]
    fn colours_are_symmetric() {
        for fen in ["W:WKh8,Ka1,Kd2:BKd8", "B:WKc3,Kc5,Kf4:BKh4", "W:WKb2,Kc5,Kf4:BKg7"] {
            let p: Position = fen.parse().unwrap();
            let f = p.board.flipped();
            assert_eq!(principle::<White>(&p.board), principle::<Black>(&f), "{fen}");
            assert_eq!(principle::<Black>(&p.board), principle::<White>(&f), "{fen}");
        }
    }

    #[test]
    fn kings_run_a_far_man_down() {
        let score = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            if p.side == crate::Color::White { principle::<White>(&p.board) } else { principle::<Black>(&p.board) }
        };
        // Two kings: 2 rows to go are enough if they move, 3 if the man moves.
        assert_eq!(score("W:WKa1,Kh8:Bd4"), Some(RUN_DOWN)); // d4: 3 rows from the crown
        assert_eq!(score("B:WKa1,Kh8:Bd4"), Some(-RUN_DOWN));
        assert_eq!(score("W:WKa1,Kh8:Bc3"), Some(RUN_DOWN));
        assert_eq!(score("B:WKa1,Kh8:Bc3"), None);
        assert_eq!(score("W:WKa1,Kh8:Bd2"), None);
        // Three kings: 1 row if they move, 2 if the man moves.
        assert_eq!(score("W:WKa1,Kh8,Ka7:Bd2"), Some(RUN_DOWN));
        assert_eq!(score("B:WKa1,Kh8,Ka7:Bd2"), None);
        assert_eq!(score("B:WKa1,Kh8,Ka7:Bc3"), Some(-RUN_DOWN));
        // White's man runs the other way.
        assert_eq!(score("B:We5:BKa1,Kh8"), Some(RUN_DOWN)); // e5: 3 rows from White's crown
        assert_eq!(score("B:We7:BKa1,Kh8"), None);
        // With a king beside the men, no principle: the network judges, guided.
        assert_eq!(score("W:WKa1,Kh8,Kc7:BKa5,a7"), None);
    }

    #[test]
    fn every_line_is_a_diagonal() {
        // Every square is on two lines, but a1 and h8 on one.
        for (sq, rank) in RANK_OF.iter().enumerate() {
            let lines = LINES.iter().filter(|&&l| l & 1 << sq != 0).count();
            assert_eq!(lines, if MAIN_ROAD & 1 << sq != 0 && [0, 7].contains(rank) { 1 } else { 2 }, "{sq}");
        }
    }

    #[test]
    fn the_guide_pushes_the_king_off_its_lines() {
        let guided = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            assert!(hunted(&p.board), "{fen}");
            assert_eq!(guide::<Black>(&p.board), -guide::<White>(&p.board), "{fen}");
            assert_eq!(guide::<Black>(&p.board.flipped()), guide::<White>(&p.board), "{fen}");
            guide::<White>(&p.board)
        };
        // From W:WKa3,Kd6,Ke3:BKa5,a7: the black king is kept in the corner d8, or it is let out to e1.
        let held = guided("B:WKb2,Ka5,Kd6:BKd8,a7");
        let loose = guided("B:WKe3,Ke5,Ke7:BKe1,a7");
        assert!(held > loose, "{held} {loose}");
    }

    #[test]
    fn the_shot_is_seen() {
        let score = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            let f = p.board.flipped();
            let (ours, theirs) = if p.side == crate::Color::White {
                (principle::<White>(&p.board), principle::<Black>(&f))
            } else {
                (principle::<Black>(&p.board), principle::<White>(&f))
            };
            assert_eq!(ours, theirs, "{fen}");
            ours
        };
        // 1. d6-c7! d8:b6 2. a5:c7, and the man alone is run down.
        assert_eq!(score("W:WKb2,Ka5,Kd6:BKd8,a7"), Some(SHOT));
        // The man b4 can be taken, but then the king takes b2.
        assert_eq!(score("B:WKb2,Kc3,Kd4:BKa1,a5"), None);
        // The same as the first without the king on a5.
        assert_eq!(score("W:WKb2,Kd2,Kd6:BKa5,a7"), None);
    }

    #[test]
    fn the_men_run_while_the_road_is_ours() {
        let score = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            let f = p.board.flipped();
            let (ours, theirs) = if p.side == crate::Color::White {
                (principle::<White>(&p.board), principle::<Black>(&f))
            } else {
                (principle::<Black>(&p.board).map(|s| -s), principle::<White>(&f).map(|s| -s))
            };
            assert_eq!(ours, theirs, "{fen}");
            ours
        };
        // A won ending in which the score did not move for 15 moves: every row
        // gone is a step up, and so is each crown.
        let way = [
            "B:Wh2,Ka1,a3:BKf8", "B:Wg3,Ka1,a3:BKf8", "B:Wg3,Ka1,a5:BKf8", "B:Wg3,Ka1,b6:BKf8", "B:Wg3,Ka1,a7:BKf8",
            "B:Wg3,Ka1,Kb8:BKf8", "B:Wh4,Ka1,Kb8:BKf8", "B:Wh6,Ka1,Kb8:BKc1", "B:Wg7,Ka1,Kb8:BKc1", "B:WKh8,Ka1,Kb8:BKc1",
        ];
        for (fen, next) in way.iter().zip(&way[1..]) {
            let (before, after) = (score(fen).unwrap(), score(next).unwrap());
            assert!(METHOD < before && before < after && after < CAUGHT, "{fen} {before}, {next} {after}");
        }
        assert!(score(way[8]).unwrap() < WON && WON <= score(way[9]).unwrap());
        // Drawn by the tables: both men held on e1-h4, the king shut in by its
        // man, the road lost, a man lost.
        for fen in ["B:WKa1,g1,h2:BKd8", "B:Wf6,Kh8,d2:BKf8", "B:WKb8,a3,f4:BKa1", "B:WKg7,c5,d4:BKc1"] {
            assert_eq!(score(fen), None, "{fen}");
        }
    }
}
