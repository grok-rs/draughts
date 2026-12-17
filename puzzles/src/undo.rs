//! Moves backwards: positions from which a move leads to a given one. Each is checked with the move generator.

use crate::random::Random;
use crate::ideas::neighbour;
use shashki::bitboard::{Bits, RANK_1, RANK_8};
use shashki::board::{Black, White};
use shashki::{Board, Color, Position};

/// A board with the sides as seen by the one that moved.
#[derive(Clone, Copy)]
struct View {
    own: u32,
    enemy: u32,
    kings: u32,
}

fn board(v: View, side: Color) -> Board {
    match side {
        Color::White => Board { white: v.own, black: v.enemy, kings: v.kings },
        Color::Black => Board { white: v.enemy, black: v.own, kings: v.kings },
    }
}

fn view(b: &Board, side: Color) -> View {
    match side {
        Color::White => View { own: b.white, enemy: b.black, kings: b.kings },
        Color::Black => View { own: b.black, enemy: b.white, kings: b.kings },
    }
}

fn leads_to(from: &Board, side: Color, to: &Board) -> bool {
    from.is_valid()
        && Position { board: *from, side, quiet_plies: 0 }.legal_moves().iter().any(|&m| {
            let next = match side {
                Color::White => from.make::<White>(m),
                Color::Black => from.make::<Black>(m),
            };
            next == *to
        })
}

/// A random board from which `side` captures `wanted` pieces (or fewer, if there is no room) and gets to `b`.
pub fn capture(b: &Board, side: Color, wanted: u32, king_odds: f64, r: &mut Random) -> Option<Board> {
    let v = view(b, side);
    let to = r.pick(v.own)?;
    let last = if side == Color::White { RANK_8 } else { RANK_1 };
    let king = v.kings >> to & 1 != 0;
    let empty = !(v.own | v.enemy) | 1 << to;
    let (mut at, mut placed, mut crowned) = (to, 0u32, last >> to & 1 != 0);
    let mut route = 1u32 << to;
    for _ in 0..wanted {
        let free = |s: u32| s < 32 && empty >> s & 1 != 0 && placed >> s & 1 == 0;
        for _ in 0..6 {
            let d = r.below(4);
            let mut over = neighbour(at, d);
            if king {
                while free(over) && route >> over & 1 == 0 && r.chance(0.4) {
                    over = neighbour(over, d);
                }
            }
            if !free(over) || route >> over & 1 != 0 {
                continue;
            }
            let mut start = neighbour(over, d);
            if king {
                while free(start) && free(neighbour(start, d)) && r.chance(0.3) {
                    start = neighbour(start, d);
                }
            }
            if !free(start) || (!king && last >> start & 1 != 0) {
                continue;
            }
            placed |= 1 << over;
            at = start;
            route |= 1 << at;
            crowned |= last >> at & 1 != 0;
            break;
        }
    }
    if placed == 0 {
        return None;
    }
    // A king may have been a man until it passed the last rank.
    let was_king = king && !(crowned && last >> at & 1 == 0 && r.chance(0.8));
    let mut kings = v.kings & !(1 << to) | (was_king as u32) << at;
    for s in Bits(placed) {
        kings |= (r.chance(king_odds) as u32) << s;
    }
    let from = board(View { own: v.own & !(1 << to) | 1 << at, enemy: v.enemy | placed, kings }, side);
    leads_to(&from, side, b).then_some(from)
}

/// A random board from which White gets to `b` without a capture.
pub fn quiet(b: &Board, r: &mut Random) -> Option<Board> {
    let to = r.pick(b.white)?;
    let empty = !b.occupied();
    let king = b.kings >> to & 1 != 0;
    let was_king = king && !(RANK_8 >> to & 1 != 0 && r.chance(0.8));
    let d = if was_king { r.below(4) } else { 2 + r.below(2) };
    let mut from = neighbour(to, d);
    if was_king {
        while from < 32 && empty >> from & 1 != 0 && r.chance(0.5) {
            let next = neighbour(from, d);
            if next == 32 || empty >> next & 1 == 0 {
                break;
            }
            from = next;
        }
    }
    if from == 32 || empty >> from & 1 == 0 {
        return None;
    }
    let kings = b.kings & !(1 << to) | (was_king as u32) << from;
    let prev = Board { white: b.white & !(1 << to) | 1 << from, black: b.black, kings };
    leads_to(&prev, Color::White, b).then_some(prev)
}
