//! A Russian draughts (шашки) engine.
//!
//! ```
//! use shashki::{Engine, Limits, Options, Position};
//!
//! let position: Position = "W:Wb2,c3,g3,h2:Ba5,e5,f6,h6".parse()?;
//! let mut engine = Engine::new(&Options { hash_kb: 1 << 10, ..Default::default() })?;
//! engine.set_position(position, &[]);
//! let info = engine.go(&Limits::depth(8), |info| println!("{} {}", info.depth, info.score));
//!
//! let best = info.best().expect("White can move");
//! println!("{}", position.move_text(best));
//! let next = position.make(best);
//! # assert_eq!(next, position.make(position.parse_move(&position.move_text(best))?));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [`Engine`] searches, with a [`Network`] and endgame [`Tables`] if it is
//! given them. [`Position`] knows the rules and the text of positions and
//! moves. The modules below these are for programs that need more speed than
//! that, such as a generator of training data.

pub mod bitboard;
pub mod board;
pub mod egdb;
pub mod engine;
pub mod eval;
mod hash;
pub mod movegen;
pub mod moves;
pub mod notation;
pub mod params;
pub mod perft;
pub mod score;
mod search;
mod tables;
mod tt;

pub use board::{Board, Color, Position};
pub use egdb::Tables;
pub use engine::{Engine, Info, Limits, Options};
pub use eval::ends::Scale;
pub use eval::nnue::{Network, NetworkError};
pub use moves::Move;
pub use notation::ParseError;

/// Adds to an error which file it is about.
fn about(path: &std::path::Path, error: std::io::Error) -> std::io::Error {
    std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}
pub mod game;
