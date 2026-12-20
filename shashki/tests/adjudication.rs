use shashki::{
    Position,
    game::{draw, result},
};

fn replay(fen: &str, moves: &str) -> Vec<Position> {
    let mut p: Position = fen.parse().unwrap();
    let mut h = vec![p];
    for text in moves.split_whitespace() {
        p = p.make(p.parse_move(text).unwrap());
        h.push(p);
    }
    h
}

#[test]
fn terminal_priority() {
    let h = replay("W:Wa1:Bc3", "a1-b2 c3:a1");
    assert_eq!(result(&h), Some("Black wins"));
    assert_eq!(
        result(&["W:Wa1:Bb2,c3:30".parse().unwrap()]),
        Some("Black wins")
    );
}

#[test]
fn threefold_counts_side_and_ignores_counter() {
    let p = Position::START;
    let mut q = p;
    q.side = q.side.flip();
    let h = [
        p,
        q,
        p,
        q,
        Position {
            quiet_plies: 8,
            ..p
        },
    ];
    assert_eq!(draw(&h[..4]), None);
    assert_eq!(draw(&h), Some("threefold repetition"));
}

#[test]
fn king_clock_resets_on_capture_and_man() {
    assert_eq!(
        draw(&replay("W:WKa1:BKh6:29", "a1-b2")),
        Some("15 king moves each without capture")
    );
    assert_eq!(draw(&replay("W:Wa1:BKh6:29", "a1-b2")), None);
    assert_eq!(draw(&replay("W:WKa1:Bc3,Kh6:29", "a1:d4")), None);
}

#[test]
fn fifth_turn_of_stronger_side() {
    let h = replay(
        "W:WKa1,Ka3:BKh6",
        "a1-b2 h6-g5 b2-a1 g5-h4 a1-b2 h4-g3 b2-a1 g3-h2 a1-b2",
    );
    assert!(draw(&h[..9]).is_none());
    assert_eq!(draw(&h), Some("five-move ending"));
}

#[test]
fn fifth_move_forces_the_lone_king_into_recapture() {
    let mut h = replay(
        "W:Wa1,Kc5,a7:BKe5:3",
        "a7-b8 e5-g7 c5-a3 g7-c3 a3-f8 c3-f6 f8-b4 f6-g7 b4-c3",
    );
    for text in ["g7:b2", "a1:c3"] {
        assert_eq!(result(&h), None);
        let p = *h.last().unwrap();
        assert_eq!(p.legal_moves().len(), 1);
        h.push(p.make(p.parse_move(text).unwrap()));
    }
    assert_eq!(result(&h), Some("White wins"));
}
