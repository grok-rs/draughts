//! Prints positions and the engine's moves for `Compare.lean` to check.
//!
//!     compare COUNT [SEED] > positions.txt
//!
//! Half of the positions are random boards with many kings, the other half
//! come from random games. Nothing is played or learned here.

#[path = "../../../shashki/tests/common/mod.rs"]
mod common;

use common::Rng;
use shashki::board::{Color, Position};
use std::io::Write;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1).map(|a| a.parse::<u64>().expect("a number"));
    let (count, seed) = (args.next().expect("usage: compare COUNT [SEED]"), args.next().unwrap_or(1));
    let mut rng = Rng(seed.max(1));
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut game = Position::START;
    for i in 0..count {
        let p = if i % 2 == 0 {
            let side = if rng.below(2) == 0 { Color::White } else { Color::Black };
            let (pieces, kings) = (1 + rng.below(12), rng.below(9));
            Position { board: rng.board(pieces, kings), side, quiet_plies: 0 }
        } else {
            game
        };
        let moves = p.legal_moves();
        let b = p.board;
        write!(out, "{} {} {} {}:", b.white, b.black, b.kings, (p.side == Color::Black) as u8)?;
        for m in moves.iter() {
            write!(out, " {}", m.0 & !(1 << 43))?;
        }
        writeln!(out)?;
        if i % 2 == 1 {
            let over = moves.is_empty() || game.quiet_plies > 40;
            game = if over { Position::START } else { p.make(moves[rng.below(moves.len() as u32) as usize]) };
        }
    }
    out.flush()
}
