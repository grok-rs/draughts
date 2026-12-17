//! Position hashing.
//!
//! A position is 96 bits, so it is cheaper to mix the whole of it than to
//! maintain a Zobrist key through multi-piece captures.

use crate::board::{Board, Side};

const K0: u64 = 0x9E37_79B9_7F4A_7C15;
const K1: u64 = 0xD6E8_FEB8_6659_FD93;
const K2: u64 = 0xA076_1D64_78BD_642F;

#[inline(always)]
const fn fold(a: u64, b: u64) -> u64 {
    let p = (a as u128).wrapping_mul(b as u128);
    (p as u64) ^ (p >> 64) as u64
}

#[inline(always)]
const fn mix(b: &Board, side: u64) -> u64 {
    let men = (b.white as u64) | (b.black as u64) << 32;
    let rest = (b.kings as u64) | side << 32;
    fold(fold(men ^ K0, rest ^ K1) ^ men, K2)
}

#[inline(always)]
pub fn hash<S: Side>(b: &Board) -> u64 {
    mix(b, S::COLOR as u64)
}
