//! Quiet moves: what `quiets` of `movegen.rs` lists.

use crate::bitboard::{FILE_A, FILE_H};
use crate::captures::*;
use crate::first_jumps::{hop, hop_fine, hop_is_fine, unhop};
use crate::legal::*;
use crate::lemmas::*;
use crate::rules::*;
use crate::starts::*;
use vstd::prelude::*;
use vstd::std_specs::bits::*;

verus! {

/// The two directions of men, to the left and to the right as White sees it.
pub open spec fn ahead(white: bool, right: bool) -> int {
    if white { if right { 1 } else { 0 } } else { if right { 2 } else { 3 } }
}

pub open spec fn entry_is_fine(d: int, t: int) -> bool {
    (step(d, unhop(d, t)) == Some(t)) == (!contains(if d == 1 || d == 2 { FILE_A } else { FILE_H }, t) && rank(unhop(d, t)) != if d < 2 {
        7int
    } else {
        0
    })
}

pub open spec fn entries_are_fine(i: nat) -> bool
    decreases i,
{
    i == 0 || entry_is_fine((i - 1) % 4, (i - 1) / 4) && entries_are_fine((i - 1) as nat)
}

proof fn entries_are_fine_at(i: nat, j: int)
    requires
        entries_are_fine(i),
        0 <= j < i,
    ensures
        entry_is_fine(j % 4, j / 4),
    decreases i,
{
    if j < i - 1 {
        entries_are_fine_at((i - 1) as nat, j);
    }
}

/// A step to the left never ends on file h, and one to the right never on file a. Where the number of the origin wraps
/// around the board, the origin is on the last rank, and no man stands there.
pub proof fn entry_fine(d: int, t: int)
    requires
        0 <= d < 4,
        0 <= t < 32,
    ensures
        entry_is_fine(d, t),
{
    assert(entries_are_fine(128)) by (compute_only);
    entries_are_fine_at(128, 4 * t + d);
    assert((4 * t + d) % 4 == d && (4 * t + d) / 4 == t) by (nonlinear_arith)
        requires
            0 <= d < 4,
    ;
}

/// A man can step to `t`.
pub open spec fn steps_to(b: Pieces, white: bool, right: bool, t: int) -> bool {
    let d = ahead(white, right);
    let s = unhop(d, t);
    &&& contains(own(b, white), s)
    &&& !contains(b.kings, s)
    &&& !contains(occupied(b), t)
    &&& step(d, s) == Some(t)
}

pub open spec fn man_step(white: bool, right: bool, t: int) -> Act {
    Act { from: unhop(ahead(white, right), t), end: End { to: t, taken: 0, king: contains(promotion(white), t) } }
}

pub open spec fn king_step(b: Pieces, white: bool, s: int, t: int) -> bool {
    &&& contains(own(b, white), s)
    &&& contains(b.kings, s)
    &&& reaches(occupied(b), s, t)
}

pub open spec fn reaches(occ: u32, s: int, t: int) -> bool {
    slides(occ, 0, s, t) || slides(occ, 1, s, t) || slides(occ, 2, s, t) || slides(occ, 3, s, t)
}

pub open spec fn king_can_step(occ: u32, s: int) -> bool {
    exists|t: int| #[trigger] reaches(occ, s, t)
}

pub proof fn reaches_inside(occ: u32, s: int, t: int)
    requires
        0 <= s < 32,
        reaches(occ, s, t),
    ensures
        0 <= t < 32,
{
    hide(slides);
    let d = if slides(occ, 0, s, t) { 0int } else if slides(occ, 1, s, t) { 1 } else if slides(occ, 2, s, t) { 2 } else { 3 };
    slides_facts(occ, d, s, t);
}

/// `quiet`, taken apart the way the engine lists it.
pub proof fn quiet_men(b: Pieces, white: bool, a: Act)
    ensures
        (quiet(b, white, a) && !contains(b.kings, a.from)) == exists|right: bool, t: int| 0 <= t < 32 && #[trigger] steps_to(
            b, white, right, t) && a == man_step(white, right, t),
{
    hide(step);
    last_ranks(white);
    let s = a.from;
    let t = a.end.to;
    if quiet(b, white, a) && !contains(b.kings, s) {
        let right = if white { step(1, s) == Some(t) } else { step(2, s) == Some(t) };
        let d = ahead(white, right);
        step_fine(d, s);
        hop_fine(d, s);
        assert(steps_to(b, white, right, t) && a == man_step(white, right, t));
    }
    if exists|right: bool, t: int| 0 <= t < 32 && #[trigger] steps_to(b, white, right, t) && a == man_step(white, right, t) {
        let (right, t) = choose|right: bool, t: int| 0 <= t < 32 && #[trigger] steps_to(b, white, right, t) && a == man_step(white, right, t);
        assert(quiet(b, white, a));
    }
}

pub proof fn quiet_kings(b: Pieces, white: bool, a: Act)
    ensures
        (quiet(b, white, a) && contains(b.kings, a.from)) == (0 <= a.from < 32 && 0 <= a.end.to < 32 && king_step(b, white, a.from, a.end.to)
            && a.end.taken == 0 && a.end.king),
{
    hide(slides);
    let s = a.from;
    let t = a.end.to;
    let occ = occupied(b);
    if quiet(b, white, a) && contains(b.kings, s) {
        let d = choose|d: int| 0 <= d < 4 && #[trigger] slides(occ, d, s, t);
        slides_facts(occ, d, s, t);
        assert(d == 0 || d == 1 || d == 2 || d == 3);
    }
    if 0 <= s < 32 && king_step(b, white, s, t) && a.end.taken == 0 && a.end.king {
        assert(exists|d: int| 0 <= d < 4 && #[trigger] slides(occ, d, s, t));
    }
}

/// The men's targets as `man_targets` finds them.
pub proof fn steps_are(b: Pieces, white: bool, right: bool, t: int, x: u32)
    requires
        fine(b),
        0 <= t < 32,
        contains(x, t) == (contains(own(b, white) & !b.kings, unhop(ahead(white, right), t)) && !contains(occupied(b), t) && !contains(
            if right { FILE_A } else { FILE_H }, t)),
    ensures
        contains(x, t) == steps_to(b, white, right, t),
{
    hide(step);
    broadcast use sets;

    entry_fine(ahead(white, right), t);
    last_ranks(white);
    fine_is(b, white);
}

// ---- Sets of 64 bits ----

pub open spec fn contains64(m: u64, i: int) -> bool {
    (m >> (i as u64)) & 1 == 1
}

pub proof fn without_first_64(m: u64)
    requires
        m != 0,
    ensures
        u64_trailing_zeros(m) < 64,
        contains64(m, u64_trailing_zeros(m) as int),
        m & (m - 1) as u64 <= m - 1,
        forall|s: int| 0 <= s < 64 ==> #[trigger] contains64(m & (m - 1) as u64, s) == (contains64(m, s) && s != u64_trailing_zeros(m)),
{
    axiom_u64_trailing_zeros(m);
    let i = u64_trailing_zeros(m) as u64;
    let n = (m - 1) as u64;
    assert(m & n <= n) by (bit_vector);
    assert forall|s: int| 0 <= s < 64 implies #[trigger] contains64(m & n, s) == (contains64(m, s) && s != u64_trailing_zeros(m)) by {
        let j = s as u64;
        assert(((m & n) >> j) & 1 == 1 <==> (m >> j) & 1 == 1 && i != j) by (bit_vector)
            requires
                n == sub(m, 1),
                m != 0,
                (m >> i) & 1 == 1,
                m << sub(64, i) == 0,
                i < 64,
                j < 64,
        ;
    }
}

pub proof fn zero_contains_64()
    ensures
        forall|s: int| 0 <= s < 64 ==> !#[trigger] contains64(0, s),
{
    assert forall|s: int| 0 <= s < 64 implies !#[trigger] contains64(0, s) by {
        let j = s as u64;
        assert((0u64 >> j) & 1 != 1) by (bit_vector);
    }
}

/// Two sets one after the other.
pub proof fn two_in_one(l: u32, r: u32, m: u64)
    requires
        m == l as u64 | (r as u64) << 32,
    ensures
        forall|i: int| 0 <= i < 64 ==> #[trigger] contains64(m, i) == if i < 32 { contains(l, i) } else { contains(r, i - 32) },
{
    assert forall|i: int| 0 <= i < 64 implies #[trigger] contains64(m, i) == if i < 32 { contains(l, i) } else { contains(r, i - 32) } by {
        let j = i as u64;
        if i < 32 {
            let k = i as u32;
            assert((m >> j) & 1 == 1 <==> (l >> k) & 1 == 1) by (bit_vector)
                requires
                    m == l as u64 | (r as u64) << 32,
                    j == k as u64,
                    k < 32,
            ;
        } else {
            let k = (i - 32) as u32;
            assert((m >> j) & 1 == 1 <==> (r >> k) & 1 == 1) by (bit_vector)
                requires
                    m == l as u64 | (r as u64) << 32,
                    j == add(k as u64, 32),
                    k < 32,
            ;
        }
    }
}

} // verus!
