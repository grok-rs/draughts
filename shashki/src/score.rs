//! Score scale shared by the evaluation, the tables and the search.
//!
//! Evaluations measure winning chances: the expected result of a position with
//! score `s` is `1 / (1 + exp(-s / 100))`, so 100 points mean 73%. A clean
//! extra man is usually worth more than that.
//!
//! Everything fits in 14 bits signed so that a transposition entry stays 8
//! bytes:
//!
//! ```text
//! 8000 - ply             the opponent has no move at `ply`
//! 7000 - ply - t         endgame table win, `t` plies (1..=30) to conversion
//! -6500 ..= 6500         evaluation
//! ```

pub const MAX_PLY: usize = 128;
pub const INFINITE: i32 = 8100;
pub const WIN: i32 = 8000;
pub const TABLE_WIN: i32 = 7000;
pub const EVAL_LIMIT: i32 = 6500;
pub const DRAW: i32 = 0;

/// Whether a score is a proven result rather than an estimate.
#[inline(always)]
pub const fn is_decisive(score: i32) -> bool {
    score > EVAL_LIMIT || score < -EVAL_LIMIT
}
