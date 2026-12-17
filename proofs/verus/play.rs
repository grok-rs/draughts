//! What `Board::make` calculates is the position after the move.

use crate::captures::*;
use crate::legal::*;
use crate::lemmas::*;
use crate::rules::*;
use vstd::prelude::*;

verus! {

pub proof fn xor_contains(a: u32, b: u32, s: int)
    requires
        0 <= s < 32,
    ensures
        contains(a ^ b, s) == (contains(a, s) != contains(b, s)),
{
    let i = s as u32;
    assert((((a ^ b) >> i) & 1 == 1) == (((a >> i) & 1 == 1) != ((b >> i) & 1 == 1))) by (bit_vector);
}

/// Where a legal move ends, and what it takes.
pub proof fn legal_facts(b: Pieces, white: bool, a: Act)
    requires
        fine(b),
        legal(b, white, a),
    ensures
        0 <= a.from < 32,
        contains(own(b, white), a.from),
        0 <= a.end.to < 32,
        a.end.to == a.from || !contains(b.white | b.black, a.end.to),
        contains(promotion(white), a.end.to) ==> a.end.king,
        contains(b.kings, a.from) ==> a.end.king,
        forall|t: int| 0 <= t < 32 && #[trigger] contains(a.end.taken, t) ==> contains(own(b, !white), t),
{
    hide(step);
    broadcast use sets;

    last_ranks(white);
    let s = a.from;
    let t = a.end.to;
    if captures(b, white, a) {
        captures_take(b, white, a);
        bit_contains(s, t);
        assert(hunt(b, white, s).enemy == own(b, !white));
    } else {
        let occ = b.white | b.black;
        if contains(b.kings, s) {
            let d = choose|d: int| 0 <= d < 4 && #[trigger] slides(occ, d, s, t);
            slides_facts(occ, d, s, t);
        } else {
            step_fine(0, s);
            step_fine(1, s);
            step_fine(2, s);
            step_fine(3, s);
        }
    }
}

pub proof fn played(b: Pieces, white: bool, a: Act, mine: u32, theirs: u32, kings: u32)
    requires
        fine(b),
        legal(b, white, a),
        mine == own(b, white) ^ bit(a.from) ^ bit(a.end.to),
        theirs == own(b, !white) & !a.end.taken,
        kings == (b.kings & !a.end.taken & !bit(a.from)) | (if a.end.king { 1u32 } else { 0 }) << (a.end.to as u32),
    ensures
        ({
            let after = if white { Pieces { white: mine, black: theirs, kings } } else { Pieces { white: theirs, black: mine, kings } };
            plays(b, white, a, after) && fine(after)
        }),
{
    hide(legal);
    broadcast use sets;

    let (s, t) = (a.from, a.end.to);
    legal_facts(b, white, a);
    let other = !white;
    fine_is(b, white);
    fine_is(b, other);
    let after = if white { Pieces { white: mine, black: theirs, kings } } else { Pieces { white: theirs, black: mine, kings } };
    let crown = (if a.end.king { 1u32 } else { 0 }) << (t as u32);
    assert(crown == if a.end.king { bit(t) } else { 0 }) by {
        let i = t as u32;
        assert(0u32 << i == 0) by (bit_vector);
    }
    assert forall|u: int| 0 <= u < 32 implies #[trigger] contains(mine, u) == (u == t || contains(own(b, white), u) && u != s) by {
        xor_contains(own(b, white) ^ bit(s), bit(t), u);
        xor_contains(own(b, white), bit(s), u);
        bit_contains(s, u);
        bit_contains(t, u);
    }
    assert forall|u: int| 0 <= u < 32 implies #[trigger] contains(theirs, u) == (contains(own(b, !white), u) && !contains(a.end.taken, u)) by {}
    assert forall|u: int| 0 <= u < 32 implies #[trigger] contains(kings, u) == if u == t {
        a.end.king
    } else {
        contains(b.kings, u) && u != s && !contains(a.end.taken, u)
    } by {
        bit_contains(s, u);
        bit_contains(t, u);
        if u == t && t != s && contains(b.kings, u) {
            empty_set(b.kings & !(b.white | b.black));
            assert(!contains(b.kings & !(b.white | b.black), u));
        }
    }
    fine_after(b, white, a, mine, theirs, kings);
}

proof fn fine_after(b: Pieces, white: bool, a: Act, mine: u32, theirs: u32, kings: u32)
    requires
        fine(b),
        0 <= a.from < 32,
        0 <= a.end.to < 32,
        contains(own(b, white), a.from),
        a.end.to == a.from || !contains(b.white | b.black, a.end.to),
        contains(promotion(white), a.end.to) ==> a.end.king,
        forall|t: int| 0 <= t < 32 && #[trigger] contains(a.end.taken, t) ==> contains(own(b, !white), t),
        forall|u: int| 0 <= u < 32 ==> #[trigger] contains(mine, u) == (u == a.end.to || contains(own(b, white), u) && u != a.from),
        forall|u: int| 0 <= u < 32 ==> #[trigger] contains(theirs, u) == (contains(own(b, !white), u) && !contains(a.end.taken, u)),
        forall|u: int| 0 <= u < 32 ==> #[trigger] contains(kings, u) == if u == a.end.to {
            a.end.king
        } else {
            contains(b.kings, u) && u != a.from && !contains(a.end.taken, u)
        },
    ensures
        fine(if white { Pieces { white: mine, black: theirs, kings } } else { Pieces { white: theirs, black: mine, kings } }),
{
    broadcast use sets;

    let other = !white;
    fine_is(b, white);
    fine_is(b, other);
    empty_set(b.kings & !(b.white | b.black));
    let after = if white { Pieces { white: mine, black: theirs, kings } } else { Pieces { white: theirs, black: mine, kings } };
    assert forall|u: int| 0 <= u < 32 implies !(contains(mine, u) && contains(theirs, u)) && (#[trigger] contains(kings, u) ==> contains(
        mine, u) || contains(theirs, u)) && !(contains(mine, u) && !contains(kings, u) && contains(promotion(white), u)) && !(contains(
        theirs, u) && !contains(kings, u) && contains(promotion(!white), u)) by {
        assert(!contains(b.kings & !(b.white | b.black), u));
        assert(contains(own(b, white), u) ==> !contains(own(b, !white), u));
        assert(contains(own(b, !white), u) ==> !contains(own(b, white), u));
    }
    empty_set(after.white & after.black);
    empty_set(after.kings & !(after.white | after.black));
    empty_set(after.white & !after.kings & WHITE_PROMOTES);
    empty_set(after.black & !after.kings & BLACK_PROMOTES);
    assert forall|u: int| 0 <= u < 32 implies !(#[trigger] contains(after.white & after.black, u)) && !contains(
        after.kings & !(after.white | after.black), u) && !contains(after.white & !after.kings & WHITE_PROMOTES, u) && !contains(
        after.black & !after.kings & BLACK_PROMOTES, u) by {
        assert(contains(kings, u) || !contains(kings, u));
    }
}

} // verus!
