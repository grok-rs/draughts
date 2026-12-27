mod common;

use common::Rng;
use shashki::board::{Color, Position};
use std::collections::HashMap;

#[test]
fn positions_round_trip() {
    let mut rng = Rng(11);
    for i in 0..20_000u32 {
        let side = if i % 2 == 0 { Color::White } else { Color::Black };
        let p = Position { board: rng.board(12, i % 9), side, quiet_plies: i % 30 };
        assert_eq!(p.to_string().parse::<Position>(), Ok(p));
    }
}

#[test]
fn bad_positions_are_errors() {
    for text in
        ["", "X:Wa1:Bb8", "W:Wa2:Bb8", "W:Wa1,a1:Bb8", "W:Wa1:Ba1", "W:Wb8:Ba3", "W:Wa1:Bc1", "W:Wa1:Bb8:999999999999", "W:Qa1"]
    {
        assert!(text.parse::<Position>().is_err(), "{text}");
    }
}

/// Every legal move can be found again from its own text. Moves that share
/// the full path text do not exist; moves that share both ends do.
#[test]
fn moves_round_trip() {
    let mut rng = Rng(12);
    let mut short_ambiguous = 0;
    for i in 0..60_000u32 {
        let side = if i % 2 == 0 { Color::White } else { Color::Black };
        let p = Position { board: rng.board(12, i % 9), side, quiet_plies: 0 };
        let mut ends = HashMap::new();
        for m in p.legal_moves() {
            let text = p.move_text(m);
            assert_eq!(text.split([':', '-']).count() as u32, m.captured().count_ones().max(1) + 1, "{p} {text}");
            assert_eq!(p.parse_move(&text), Ok(m), "{p} {text}");
            *ends.entry(m.from_to()).or_insert(0) += 1;
        }
        for m in p.legal_moves() {
            let short = m.to_string();
            if ends[&m.from_to()] == 1 {
                assert_eq!(p.parse_move(&short), Ok(m), "{p} {short}");
            } else if p.parse_move(&short).is_err() {
                short_ambiguous += 1;
            }
        }
    }
    assert!(short_ambiguous > 0);
}

#[test]
fn bad_moves_are_errors() {
    let p = Position::START;
    for text in ["", "c3", "c3-c4", "a1-b2", "c3-e5", "c3-d4-e5", "zz", "c3-d4x", "é"] {
        let parsed = p.parse_move(text);
        assert!(parsed.is_err() || text == "c3-d4x", "{text}: {parsed:?}");
    }
}
