//! The positions of a line: a FEN and moves, one FEN per line after each move.
//!
//!     line FEN MOVE [MOVE ...]
use shashki::Position;

fn main() {
    let mut a = std::env::args().skip(1);
    let mut p: Position = a.next().expect("usage: line FEN MOVE [MOVE ...]").parse().expect("FEN");
    println!("{p}");
    for text in a {
        let m =
            p.legal_moves().into_iter().find(|&m| p.move_text(m) == text).unwrap_or_else(|| panic!("{text} is not legal in {p}"));
        p = p.make(m);
        println!("{p}");
    }
}
