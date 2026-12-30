//! The parts of the composer, for the program in `main.rs` and for the one that runs in a browser, `play/wasm/composer`.

pub mod check;
pub mod climb;
pub mod collection;
pub mod compose;
pub mod fill;
pub mod json;
pub mod offer;
pub mod proof;
pub mod quiet;
pub mod random;
pub mod rating;
pub mod refute;
pub mod roots;
pub mod solve;
pub mod types;
pub mod undo;
pub mod zugzwang;

use compose::Puzzle;
use shashki::{Board, Color, Position};

pub fn position(b: &Board, side: Color) -> Position {
    Position { board: *b, side, quiet_plies: 0 }
}

/// One diagonal step; 32 is off the board and stays there.
pub fn neighbour(s: u32, d: u32) -> u32 {
    if s < 32 { shashki::bitboard::neighbour(s, d as usize) } else { 32 }
}

/// The board without the piece on a square.
pub fn without(b: &Board, s: u32) -> Board {
    let keep = !(1 << s);
    Board { white: b.white & keep, black: b.black & keep, kings: b.kings & keep }
}

/// The moves of the solution as text, White and Black in turn.
pub fn texts(p: &Puzzle) -> Vec<String> {
    let mut at = position(&p.board, Color::White);
    let mut out = Vec::new();
    for m in p.line.iter().flat_map(|s| [Some(s.white), s.black]).flatten() {
        out.push(at.move_text(m));
        at = at.make(m);
    }
    out
}
