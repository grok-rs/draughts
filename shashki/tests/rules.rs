//! Rule by rule: positions with all their legal moves.

use shashki::board::Position;
use std::collections::BTreeSet;

#[track_caller]
fn expect(fen: &str, moves: &[&str]) {
    let p: Position = fen.parse().unwrap();
    let legal = p.legal_moves();
    let expected: BTreeSet<_> = moves.iter().map(|t| p.parse_move(t).unwrap().0).collect();
    assert_eq!(expected.len(), moves.len(), "two texts name one move");
    let actual: BTreeSet<_> = legal.iter().map(|m| m.0).collect();
    let texts: Vec<_> = legal.iter().map(|&m| p.move_text(m)).collect();
    assert_eq!(actual, expected, "{fen}: generated {texts:?}");
}

#[test]
fn opening_moves() {
    expect(&Position::START.to_string(), &["a3-b4", "c3-b4", "c3-d4", "e3-d4", "e3-f4", "g3-f4", "g3-h4"]);
}

#[test]
fn men_move_forward_and_capture_both_ways() {
    expect("W:Wd4:B", &["d4-c5", "d4-e5"]);
    expect("B:W:Bd4", &["d4-c3", "d4-e3"]);
    expect("W:Wa3:Bb2", &["a3:c1"]);
    expect("B:Wg7:Bh6", &["h6:f8"]);
}

#[test]
fn capturing_is_mandatory_but_the_choice_is_free() {
    expect("W:Wc3,a1:Bd4", &["c3:e5"]);
    expect("W:Wc3:Bb4,d4,d6", &["c3:a5", "c3:e5:c7"]);
}

#[test]
fn a_man_may_return_to_its_origin_but_takes_each_piece_once() {
    expect("W:Wd2:Bc3,e3,c5,e5,g3", &["d2:f4:d6:b4:d2", "d2:b4:d6:f4:h2", "d2:f4:h2"]);
}

#[test]
fn captured_pieces_block_until_the_move_ends() {
    expect("W:WKc3:Bd4,g5,g3,e3", &["c3:e5:h2", "c3:f6:h4:f2", "c3:f6:h4:e1"]);
    expect("W:WKe1:Bd2,c5,a3", &["e1:b4:d6", "e1:b4:e7", "e1:b4:f8"]);
}

#[test]
fn kings_fly() {
    expect(
        "W:WKd4:B",
        &["d4-c3", "d4-b2", "d4-a1", "d4-e5", "d4-f6", "d4-g7", "d4-h8", "d4-c5", "d4-b6", "d4-a7", "d4-e3", "d4-f2", "d4-g1"],
    );
    expect("W:WKa1:Bc3", &["a1:d4", "a1:e5", "a1:f6", "a1:g7", "a1:h8"]);
    expect("W:WKa1:Bb2,c3", &[]);
    expect("W:WKa1:Bc3,d4", &["a1-b2"]);
}

#[test]
fn a_king_must_land_where_it_can_go_on() {
    expect("B:Wc3,f4,h2:BKa1", &["a1:e5:g3"]);
    expect("W:WKa1:Be5,e7,g5", &["a1:f6:d8", "a1:f6:h4"]);
    expect("W:WKa1:Bc3,c7", &["a1:e5:b8"]);
    // Two pieces on one line: any square between them continues.
    expect("W:WKa1:Bb2,f6", &["a1:c3:g7", "a1:c3:h8"]);
}

#[test]
fn promotion_ends_a_quiet_move_but_not_a_capture() {
    expect("W:Wa7:B", &["a7-b8"]);
    expect("W:Wb6:Bc7", &["b6:d8"]);
    expect("W:Wb6:Bc7,f6", &["b6:d8:g5", "b6:d8:h4"]);
    expect("B:Wd2,g3:Bc3", &["c3:e1:h4"]);
    // Through the last rank and back down: still a king at the end.
    let p: Position = "W:Wb6:Bc7,e7,h8".parse().unwrap();
    let m = p.parse_move("b6:d8:f6").unwrap();
    assert_eq!(p.make(m).to_string(), "B:WKf6:Bh8");
}

#[test]
fn no_pieces_or_no_moves() {
    expect("W:W:Bd4", &[]);
    expect("W:Wa1:Bb2,c3", &[]);
    expect("B:Wa1,c1:Bb2", &[]);
}
