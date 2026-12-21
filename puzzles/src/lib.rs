//! The parts of the composer, for the program in `main.rs` and for the one that runs in a browser, `play/wasm/composer`.

pub mod compose;
pub mod ideas;
pub mod random;
pub mod refute;
pub mod solve;
pub mod undo;

use compose::Puzzle;
use shashki::{Board, Color, Position};

pub fn white_to_move(b: &Board) -> Position {
    Position { board: *b, side: Color::White, quiet_plies: 0 }
}

/// The moves of the solution as text, White and Black in turn.
pub fn texts(p: &Puzzle) -> Vec<String> {
    let mut at = white_to_move(&p.board);
    let mut out = Vec::new();
    for m in p.line.iter().flat_map(|s| [Some(s.white), s.black]).flatten() {
        out.push(at.move_text(m));
        at = at.make(m);
    }
    out
}
