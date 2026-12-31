//! What `puzzles solve` answers, as people see it.

use puzzles::{collection, position, texts};
use shashki::Color;
use std::path::Path;
use std::process::Command;

const PROVED: &str = "the only solution, proved with ";

fn solve(words: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_puzzles")).arg("solve").args(words).output().unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

fn has_tables(pieces: u32) -> bool {
    let there = Path::new(&format!("../shashki/db/{pieces}.tbl")).exists();
    if !there {
        eprintln!("skipped: no endgame tables of {pieces} pieces");
    }
    there
}

/// A strike; one with a quiet move that leaves Black three answers; one in which White only wins slowly after other answers;
/// quiet play up to a zugzwang; and one with a proof only if Black takes in one order and not in the other.
#[test]
fn all_kinds_are_solved() {
    if !has_tables(4) {
        return;
    }
    for (fen, first) in [
        ("W:Wb4,g5,f6,h6:Bb2,d2,d4,e5,b6,d6,f8", "b4-c5"),
        ("W:Wa1,c1,e1,g1,a3,g3,c5,g5:Bb2,f2,h2,c3,e3,b4,a5,e5,d6,e7", "g3-f4"),
        ("W:Wg3,c5,e7:Bb2,d2,g5,d6,h6", "e7-f8"),
        ("W:Wc1,g1,b4,b6:Bg3,a5,d6,d8", "b6-a7"),
        ("W:Wa1,g1,b4,c3,e3,h4,e5:Bf2,h2,a5,b6,a7,e7,f8", "e5-f6"),
    ] {
        let (_, text) = solve(&[fen]);
        assert!(text.contains(&format!("\n{first} ")) && text.contains(PROVED), "{fen}: {text}");
    }
}

/// Every fortieth of the collection, and those that were the hardest to solve. With tables of four pieces many of them have no
/// proof.
#[test]
fn the_collection_is_solved() {
    if !has_tables(6) {
        return;
    }
    let all = collection::read("collection.jsonl").unwrap();
    let hardest = ["118", "335", "384", "2515", "3218"];
    for (_, e) in all.iter().enumerate().filter(|(i, e)| i % 40 == 0 || hardest.contains(&e.id.as_str())) {
        let (_, text) = solve(&[&position(&e.puzzle.board, Color::White).to_string()]);
        assert!(text.contains(&format!("\n{} ", texts(&e.puzzle)[0])) && text.contains(PROVED), "{}: {text}", e.id);
    }
}

/// In one piece or in many.
#[test]
fn moves_after_the_position_are_proved() {
    if !has_tables(4) {
        return;
    }
    let (fen, moves) = ("W:Wb2,e5:Bb4,h6", "e5-f6 h6-g5 f6:h4 b4-a3 b2-c3 a3-b2 c3:a1");
    assert!(solve(&[fen, moves]).1.contains(PROVED));
    let words: Vec<&str> = [fen].into_iter().chain(moves.split(' ')).collect();
    assert!(solve(&words).1.contains(PROVED));
    // It wins, but so does the other man.
    assert!(solve(&["W:Wc3,e3:Bd4", "c3:e5"]).1.contains("not proved"));
    // Black has the last word, and a move that is not there.
    for wrong in ["e5-f6 h6-g5", "e5-g7"] {
        assert_eq!(solve(&[fen, wrong]).0, Some(2), "{wrong}");
    }
}

/// Either man can take, but `solve` does not claim to know.
#[test]
fn what_is_not_found_is_not_denied() {
    for tables in ["../shashki/db", "nowhere"] {
        let (status, text) = solve(&["W:Wc3,e3:Bd4", "--tables", tables]);
        assert!(status == Some(0) && text.contains("does not mean that there is none"), "{tables}: {text}");
    }
}
