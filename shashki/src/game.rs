//! Untimed Russian draughts. Histories include the initial and current position.
//! Count moves *after* a material relation has been established.
use crate::{Color, Position, bitboard::MAIN_ROAD, board::DRAW_PLIES};

fn material(p: &Position) -> [u32; 4] {
    let b = p.board;
    [
        b.white.count_ones(),
        b.black.count_ones(),
        (b.white & b.kings).count_ones(),
        (b.black & b.kings).count_ones(),
    ]
}

fn limit(p: &Position, side: Color) -> Option<u32> {
    let [w, b, wk, bk] = material(p);
    let (own, other, k, enemy_k, lone) = if side == Color::White {
        (w, b, wk, bk, p.board.black)
    } else {
        (b, w, bk, wk, p.board.white)
    };
    match lone_limit(own, other, k, enemy_k, lone & MAIN_ROAD != 0) {
        0 => None,
        n => Some(n),
    }
}

fn lone_limit(own: u32, other: u32, k: u32, enemy_k: u32, road: bool) -> u32 {
    if other != 1 || enemy_k != 1 || k == 0 {
        0
    } else if own <= 2 || (own == 3 && road) {
        5
    } else if k >= 3 {
        15
    } else {
        0
    }
}

fn unchanged_limit(total: u32, plies: usize) -> bool {
    ((total == 4 || total == 5) && plies >= 60) || ((total == 6 || total == 7) && plies >= 120)
}

// The lone king must take, and every landing allows immediate recapture.
// Both captures reset the clocks. No search score is needed.
fn forced_recapture(p: &Position) -> bool {
    let replies = p.legal_moves();
    !replies.is_empty()
        && replies
            .into_iter()
            .all(|m| m.is_capture() && p.make(m).legal_moves().into_iter().any(|r| r.is_capture()))
}

/// Draw after a legal turn. The caller first awards a win for no legal reply.
/// The five-move rule recognizes a forced recapture as a winning position.
/// More distant winning positions still require adjudication.
pub fn draw(history: &[Position]) -> Option<&'static str> {
    let p = history.last()?;
    if history
        .iter()
        .filter(|q| q.side == p.side && q.board == p.board)
        .nth(2)
        .is_some()
    {
        return Some("threefold repetition");
    }
    if p.quiet_plies >= DRAW_PLIES {
        return Some("15 king moves each without capture");
    }
    let m = material(p);
    if m[2] == 0 || m[3] == 0 {
        return None;
    }
    let unchanged = history
        .iter()
        .rev()
        .skip(1)
        .take_while(|q| material(q) == m)
        .count();
    if unchanged_limit(m[0] + m[1], unchanged) {
        return Some("unchanged material with kings");
    }
    let mover = p.side.flip();
    if let Some(n) = limit(p, mover) {
        // Leaving the long diagonal ends the five-move window but does
        // not restart the overlapping three-kings counter.
        let elapsed = history
            .iter()
            .rev()
            .skip(1)
            .take_while(|q| {
                if n == 15 {
                    let [_, _, w, b] = material(q);
                    limit(q, mover).is_some() && (if mover == Color::White { w } else { b }) >= 3
                } else {
                    limit(q, mover) == Some(n)
                }
            })
            .filter(|q| q.side == mover)
            .count();
        if elapsed >= n as usize && !(n == 5 && forced_recapture(p)) {
            return Some(if n == 5 {
                "five-move ending"
            } else {
                "three kings against one"
            });
        }
    }
    None
}

pub fn result(history: &[Position]) -> Option<&'static str> {
    let p = history.last()?;
    if p.legal_moves().is_empty() {
        return Some(if p.side == Color::White {
            "Black wins"
        } else {
            "White wins"
        });
    }
    draw(history)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regulation_boundaries() {
        for (total, limit) in [(4, 60), (5, 60), (6, 120), (7, 120)] {
            assert!(!unchanged_limit(total, limit - 1));
            assert!(unchanged_limit(total, limit));
        }
        assert!(!unchanged_limit(8, 120));
        assert_eq!(lone_limit(3, 1, 3, 1, true), 5);
        assert_eq!(lone_limit(3, 1, 3, 1, false), 15);
        assert_eq!(lone_limit(3, 1, 1, 1, false), 0);
        assert_eq!(lone_limit(4, 1, 3, 1, true), 15);
        assert_eq!(lone_limit(2, 1, 1, 1, false), 5);
        assert_eq!(lone_limit(2, 1, 0, 1, false), 0);
    }
}
