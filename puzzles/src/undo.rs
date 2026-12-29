//! Moves backwards: positions from which a move leads to a given one. Each is checked with the move generator. `capture`
//! and `quiet` draw one of them, `all_captures` and `all_quiet` list them.

use crate::random::Random;
use crate::{neighbour, position};
use shashki::bitboard::{Bits, RANK_1, RANK_8};
use shashki::{Board, Color, Move};

fn sides(b: &Board, side: Color) -> (u32, u32) {
    if side == Color::White { (b.white, b.black) } else { (b.black, b.white) }
}

/// The board before the piece of `side` on `to` came from `from`, as a king or a man, and took `taken`. `kings` has the
/// kings among these.
fn before(b: &Board, side: Color, to: u32, from: u32, king: bool, taken: u32, kings: u32) -> Board {
    let (own, enemy) = sides(b, side);
    let (own, enemy) = (own & !(1 << to) | 1 << from, enemy | taken);
    let kings = b.kings & !(1 << to) | (king as u32) << from | kings;
    if side == Color::White { Board { white: own, black: enemy, kings } } else { Board { white: enemy, black: own, kings } }
}

fn last_rank(side: Color) -> u32 {
    if side == Color::White { RANK_8 } else { RANK_1 }
}

/// A board with the move of `side` that leads from it to the other, if there is one.
fn leads(from: Board, side: Color, to: &Board) -> Option<(Board, Move)> {
    let p = position(&from, side);
    let m = from.is_valid().then(|| p.legal_moves().iter().copied().find(|&m| p.make(m).board == *to))??;
    Some((from, m))
}

/// One random way back for the piece of `side` on `to` over up to `wanted` pieces, each of them a king with these odds.
pub fn capture(b: &Board, side: Color, to: u32, wanted: u32, king_odds: f64, r: &mut Random) -> Option<(Board, Move)> {
    let last = last_rank(side);
    let king = b.kings >> to & 1 != 0;
    let empty = !b.occupied() | 1 << to;
    let (mut at, mut placed, mut passed) = (to, 0u32, 1u32 << to);
    // A king may have been a man until it passed the last rank, and before that its steps were short.
    let mut flies = king;
    for _ in 0..wanted {
        for _ in 0..6 {
            if flies && last >> at & 1 != 0 && r.chance(0.5) {
                flies = false;
            }
            let free = |s: u32| s < 32 && empty >> s & 1 != 0 && placed >> s & 1 == 0;
            let d = r.below(4);
            let (mut over, mut line) = (neighbour(at, d), 0u32);
            while flies && free(over) && passed >> over & 1 == 0 && r.chance(0.5) {
                line |= 1 << over;
                over = neighbour(over, d);
            }
            if !free(over) || passed >> over & 1 != 0 {
                continue;
            }
            let mut start = neighbour(over, d);
            while flies && free(start) && free(neighbour(start, d)) && r.chance(0.4) {
                line |= 1 << start;
                start = neighbour(start, d);
            }
            if !free(start) || !flies && last >> start & 1 != 0 {
                continue;
            }
            placed |= 1 << over;
            at = start;
            passed |= line | 1 << at;
            break;
        }
    }
    if placed == 0 {
        return None;
    }
    let kings = Bits(placed).filter(|_| r.chance(king_odds)).fold(0, |set, s| set | 1 << s);
    leads(before(b, side, to, at, flies, placed, kings), side, b)
}

/// Squares from which the piece of `side` on `to` can have come without a capture: as a king if it `flies`.
fn origins(b: &Board, side: Color, to: u32, flies: bool) -> u32 {
    let empty = !b.occupied();
    let mut from = 0u32;
    let ways = match side {
        _ if flies => 0..4,
        Color::White => 2..4,
        Color::Black => 0..2,
    };
    for d in ways {
        let mut s = neighbour(to, d);
        while s < 32 && empty >> s & 1 != 0 {
            from |= 1 << s;
            s = if flies { neighbour(s, d) } else { 32 };
        }
    }
    from
}

/// A move without a capture taken back for the piece of `side` on `to`. A king on the last rank comes there as a man if
/// `man`.
pub fn quiet(b: &Board, side: Color, to: u32, man: bool, r: &mut Random) -> Option<(Board, Move)> {
    let flies = b.kings >> to & 1 != 0 && !(man && last_rank(side) >> to & 1 != 0);
    let from = r.pick(origins(b, side, to, flies))?;
    leads(before(b, side, to, from, flies, 0, 0), side, b)
}

/// All moves without a capture that lead to `b`.
pub fn all_quiet(b: &Board, side: Color) -> Vec<(Board, Move)> {
    let mut out = Vec::new();
    for to in Bits(sides(b, side).0) {
        let king = b.kings >> to & 1 != 0;
        // A king on the last rank may have been a man.
        let man = !king || last_rank(side) >> to & 1 != 0;
        for flies in [false, true].into_iter().filter(|&flies| if flies { king } else { man }) {
            out.extend(Bits(origins(b, side, to, flies)).filter_map(|s| leads(before(b, side, to, s, flies, 0, 0), side, b)));
        }
    }
    out
}

/// Captures of up to `most` pieces that lead to `b`: all ways of men, and a sample of those of kings. With these odds one
/// of the pieces taken is a king.
pub fn all_captures(b: &Board, side: Color, most: u32, king_odds: f64, r: &mut Random) -> Vec<(Board, Move)> {
    let last = last_rank(side);
    let mut out = Vec::new();
    for to in Bits(sides(b, side).0) {
        let king = b.kings >> to & 1 != 0;
        let empty = !b.occupied() | 1 << to;
        // Where the piece stands on its way back, what it has taken, where it was, and whether it has been on the last rank.
        let mut open = vec![(to, 0u32, 1u32 << to, last >> to & 1 != 0)];
        while let Some((at, taken, way, crowned)) = open.pop() {
            if taken != 0 {
                let crown = if r.chance(king_odds) { r.pick(taken).map(|s| 1 << s) } else { None };
                for kings in [Some(0), crown].into_iter().flatten() {
                    for flies in [false, true].into_iter().filter(|&flies| if flies { king } else { !king || crowned }) {
                        out.extend(leads(before(b, side, to, at, flies, taken, kings), side, b));
                    }
                }
            }
            if taken.count_ones() == most {
                continue;
            }
            let free = |s: u32| s < 32 && empty >> s & 1 != 0 && (taken | way) >> s & 1 == 0;
            for d in 0..4 {
                let mut over = neighbour(at, d);
                while king && free(over) && r.chance(0.35) {
                    over = neighbour(over, d);
                }
                if !free(over) {
                    continue;
                }
                let mut from = neighbour(over, d);
                while king && free(from) && free(neighbour(from, d)) && r.chance(0.35) {
                    from = neighbour(from, d);
                }
                if free(from) {
                    open.push((from, taken | 1 << over, way | 1 << from, crowned || last >> from & 1 != 0));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever is taken back, playing it again gives the board, and all kinds of steps occur.
    #[test]
    fn steps_back_can_be_played() {
        let mut r = Random(5);
        let (mut long, mut crowned, mut quiet_crowned) = (0, 0, 0);
        for _ in 0..20_000 {
            let mut b = Board { white: 0, black: 0, kings: 0 };
            for _ in 0..3 {
                b.white |= 1 << r.pick(!b.occupied()).unwrap();
                b.black |= 1 << r.pick(!b.occupied()).unwrap();
            }
            b.kings = b.white & RANK_8 | b.black & RANK_1;
            let side = if r.chance(0.5) { Color::White } else { Color::Black };
            let to = r.pick(sides(&b, side).0).unwrap();
            let was_king = |before: &Board| {
                let mover = sides(before, side).0 & !sides(&b, side).0;
                before.kings & mover != 0
            };
            if let Some((before, m)) = capture(&b, side, to, 4, 0.1, &mut r) {
                assert!(m.is_capture() && m.to() == to);
                long += (m.captured().count_ones() >= 4) as u32;
                crowned += (b.kings >> to & 1 != 0 && !was_king(&before)) as u32;
            }
            if let Some((before, m)) = quiet(&b, side, to, true, &mut r) {
                assert!(!m.is_capture() && m.to() == to);
                quiet_crowned += (b.kings >> to & 1 != 0 && !was_king(&before)) as u32;
            }
        }
        assert!(long > 100 && crowned > 100 && quiet_crowned > 100, "{long} {crowned} {quiet_crowned}");
    }

    /// Every move of random boards is found again from the board after it, except captures of and by kings, which are a
    /// sample.
    #[test]
    fn no_step_back_is_missing() {
        let mut r = Random(3);
        let (mut quiets, mut captures) = (0, 0);
        while quiets < 3_000 || captures < 3_000 {
            let mut b = Board { white: 0, black: 0, kings: 0 };
            for i in 0..2 + r.below(12) {
                let s = r.pick(!b.occupied()).unwrap();
                *(if i % 2 == 0 { &mut b.white } else { &mut b.black }) |= 1 << s;
                b.kings |= (r.chance(0.2) as u32) << s;
            }
            if !b.is_valid() {
                continue;
            }
            for side in [Color::White, Color::Black] {
                let p = position(&b, side);
                for &m in p.legal_moves().iter() {
                    let next = p.make(m).board;
                    if !m.is_capture() {
                        assert!(all_quiet(&next, side).contains(&(b, m)), "{b:?} {m:?}");
                        quiets += 1;
                    } else if b.kings & (m.from_bit() | m.captured()) == 0
                        && m.captured().count_ones() <= 3
                        && m.king_after() == 0
                    {
                        assert!(all_captures(&next, side, 3, 0.0, &mut r).contains(&(b, m)), "{b:?} {m:?}");
                        captures += 1;
                    }
                }
            }
        }
    }

    #[test]
    fn a_king_may_have_been_a_man() {
        let board = |fen: &str| fen.parse::<shashki::Position>().unwrap().board;
        let steps = all_quiet(&board("W:Wa1:BKe1"), Color::Black);
        assert!(steps.iter().any(|(b, _)| *b == board("W:Wa1:Bd2")));
        assert!(steps.iter().any(|(b, _)| *b == board("W:Wa1:BKh4")));
    }
}
