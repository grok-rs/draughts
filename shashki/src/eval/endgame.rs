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

use crate::bitboard::{Bits, MAIN_ROAD, square};
use crate::board::{Board, Side};
use crate::eval::Evaluator;
use crate::movegen::{captures, has_capture, king_reach, quiets};
use crate::moves::MoveList;
use crate::score::EVAL_LIMIT;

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
/// The only squares off the five roads.
pub const CORNERS: u32 = set(&[b"a5", b"d8", b"e1", b"h4"]);
/// Where a double road crosses a triple road.
pub const KEY: u32 = set(&[b"c5", b"d6", b"e3", b"f4"]);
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
const _: () = assert!(CAUGHT < EVAL_LIMIT && WON + 6 * STEP + ROOM * MOST_ROOM < CAUGHT);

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
        self.eval.evaluate::<S>(b, ply)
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
    fn careful<S: Side>(&self, b: &Board) -> bool {
        self.on && known(b)
    }
}

/// Whether a principle knows the material: only kings, two or more of them
/// against a lone king. A few bit operations, as it is asked at every node.
#[inline(always)]
fn known(b: &Board) -> bool {
    let (white, black) = (b.white.count_ones(), b.black.count_ones());
    (b.white | b.black) & !b.kings == 0 && white.min(black) == 1 && white.max(black) >= 2
}

/// The score by principle for the side to move `S`, `None` for any other
/// material.
#[inline(always)]
pub fn principle<S: Side>(b: &Board) -> Option<i32> {
    if known(b) { recognise::<S>(b) } else { None }
}

#[inline(never)]
fn recognise<S: Side>(b: &Board) -> Option<i32> {
    let (own, enemy) = (b.own::<S>(), b.enemy::<S>());
    let lone_king = |p: u32| p.count_ones() == 1 && p & b.kings == p;
    let kings = |p: u32, n: u32| p & !b.kings == 0 && p.count_ones() >= n;
    if lone_king(enemy) && kings(own, 3) {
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
    let road = ours && lone & MAIN_ROAD == 0;
    let held = |line: u32| (kings & line != 0 && lone & line == 0) as i32;
    let mut stage = 0;
    if road {
        let doubles = held(DOUBLE_A7G1) + held(DOUBLE_B8H2);
        stage = 1 + doubles;
        if doubles == 2 {
            stage += held(TRIPLE_A3F8) + held(TRIPLE_C1H6);
            if stage == 5 && kings & APEX != 0 && HOOKS.iter().any(|&h| kings & h == h) {
                stage = 6;
            }
        }
    }
    Some(WON + STEP * stage + ROOM * (MOST_ROOM - room).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Black, Position, White};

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
}
