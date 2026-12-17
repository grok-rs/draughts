//! Facts about the rules for a whole board.

use crate::captures::*;
use crate::first_jumps::{captures_are, enough, hop_is_fine};
use crate::lemmas::*;
use crate::rules::*;
use vstd::prelude::*;

verus! {

pub open spec fn ranks_are_last(i: nat) -> bool
    decreases i,
{
    i == 0 || ({
        let t = i - 1;
        contains(WHITE_PROMOTES, t) == (rank(t) == 7) && contains(BLACK_PROMOTES, t) == (rank(t) == 0)
    }) && ranks_are_last((i - 1) as nat)
}

proof fn ranks_are_last_at(i: nat, t: int)
    requires
        ranks_are_last(i),
        0 <= t < i,
    ensures
        contains(WHITE_PROMOTES, t) == (rank(t) == 7),
        contains(BLACK_PROMOTES, t) == (rank(t) == 0),
    decreases i,
{
    if t < i - 1 {
        ranks_are_last_at((i - 1) as nat, t);
    }
}

pub proof fn last_ranks(white: bool)
    ensures
        is_last_rank(promotion(white)),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(promotion(white), t) == (rank(t) == last_rank(white)),
{
    assert(ranks_are_last(32)) by (compute_only);
    assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(promotion(white), t) == (rank(t) == last_rank(white)) by {
        ranks_are_last_at(32, t);
    }
}

/// What every position satisfies: no square holds two pieces, and no man stands on its last rank.
pub open spec fn fine(b: Pieces) -> bool {
    &&& b.white & b.black == 0
    &&& b.kings & !(b.white | b.black) == 0
    &&& b.white & !b.kings & WHITE_PROMOTES == 0
    &&& b.black & !b.kings & BLACK_PROMOTES == 0
}

pub proof fn fine_is(b: Pieces, white: bool)
    requires
        fine(b),
    ensures
        forall|s: int| 0 <= s < 32 && #[trigger] contains(own(b, white), s) ==> !contains(own(b, !white), s) && (!contains(b.kings, s)
            ==> !contains(promotion(white), s)),
{
    broadcast use sets;

    empty_set(b.white & b.black);
    empty_set(b.white & !b.kings & WHITE_PROMOTES);
    empty_set(b.black & !b.kings & BLACK_PROMOTES);
    assert forall|s: int| 0 <= s < 32 && #[trigger] contains(own(b, white), s) implies !contains(own(b, !white), s) && (!contains(
        b.kings,
        s,
    ) ==> !contains(promotion(white), s)) by {
        assert(!contains(b.white & b.black, s));
        assert(!contains(b.white & !b.kings & WHITE_PROMOTES, s));
        assert(!contains(b.black & !b.kings & BLACK_PROMOTES, s));
    }
}

pub proof fn hunts_are_sound(b: Pieces, white: bool, s: int)
    requires
        fine(b),
        0 <= s < 32,
        contains(own(b, white), s),
    ensures
        sound(hunt(b, white, s)),
{
    broadcast use sets;

    fine_is(b, white);
    let h = hunt(b, white, s);
    assert forall|t: int| 0 <= t < 32 && #[trigger] contains(h.enemy, t) implies contains(h.occ, t) by {
        bit_contains(s, t);
    }
}

// ---- Lines ----

/// Only the squares ahead matter.
pub proof fn only_ahead(occ: u32, other: u32, d: int, s: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        forall|t: int| #[trigger] beyond(d, s, t) ==> contains(occ, t) == contains(other, t),
    ensures
        exposed(occ, d, s) == exposed(other, d, s),
        forall|t: int| #[trigger] slides(occ, d, s, t) == slides(other, d, s, t),
    decreases room(d, s),
{
    step_fine(d, s);
    if step(d, s) is Some {
        let u = step(d, s)->0;
        assert(beyond(d, s, u));
        assert forall|t: int| #[trigger] beyond(d, u, t) implies contains(occ, t) == contains(other, t) by {
            assert(beyond(d, s, t));
        }
        only_ahead(occ, other, d, u);
        step_fine(d, u);
        if step(d, u) is Some {
            assert(beyond(d, u, step(d, u)->0));
        }
        assert forall|t: int| #[trigger] slides(occ, d, s, t) == slides(other, d, s, t) by {
            assert(slides(occ, d, u, t) == slides(other, d, u, t));
        }
    } else {
        assert forall|t: int| #[trigger] slides(occ, d, s, t) == slides(other, d, s, t) by {}
    }
}

/// A king does not see itself.
pub proof fn self_unseen(occ: u32, d: int, s: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
    ensures
        exposed(occ & !bit(s), d, s) == exposed(occ, d, s),
{
    broadcast use sets;

    assert forall|t: int| #[trigger] beyond(d, s, t) implies contains(occ & !bit(s), t) == contains(occ, t) by {
        beyond_climbs(d, s, t);
    }
    only_ahead(occ & !bit(s), occ, d, s);
}

pub open spec fn turns_aside(i: nat) -> bool
    decreases i,
{
    i == 0 || match step((i - 1) % 4, (i - 1) / 4) {
        Some(t) => file(t) == file((i - 1) / 4) + if (i - 1) % 4 == 1 || (i - 1) % 4 == 2 { 1int } else { -1 },
        None => true,
    } && turns_aside((i - 1) as nat)
}

proof fn turns_aside_at(i: nat, j: int)
    requires
        turns_aside(i),
        0 <= j < i,
    ensures
        match step(j % 4, j / 4) {
            Some(t) => file(t) == file(j / 4) + if j % 4 == 1 || j % 4 == 2 { 1int } else { -1 },
            None => true,
        },
    decreases i,
{
    if j < i - 1 {
        turns_aside_at((i - 1) as nat, j);
    }
}

proof fn beyond_aside(d: int, s: int, t: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        beyond(d, s, t),
    ensures
        d == 1 || d == 2 ==> file(t) > file(s),
        d == 0 || d == 3 ==> file(t) < file(s),
    decreases room(d, s),
{
    step_fine(d, s);
    assert(turns_aside(128)) by (compute_only);
    turns_aside_at(128, 4 * s + d);
    assert((4 * s + d) % 4 == d && (4 * s + d) / 4 == s) by (nonlinear_arith)
        requires
            0 <= d < 4,
    ;
    let u = step(d, s)->0;
    if t != u {
        beyond_aside(d, u, t);
    }
}

/// The four rays of a square have no square in common.
pub proof fn one_direction(d: int, x: int, s: int, t: int)
    requires
        0 <= d < 4,
        0 <= x < 4,
        0 <= s < 32,
        beyond(d, s, t),
        beyond(x, s, t),
    ensures
        d == x,
{
    beyond_climbs(d, s, t);
    beyond_climbs(x, s, t);
    beyond_aside(d, s, t);
    beyond_aside(x, s, t);
}

// ---- How captures end ----

/// What holds at the end of a capture that has come to `s`.
pub open spec fn ends_well(h: Hunt, king: bool, taken: u32, s: int, e: End) -> bool {
    &&& e.taken != 0
    &&& forall|t: int| 0 <= t < 32 && #[trigger] contains(e.taken, t) ==> contains(taken, t) || contains(h.enemy, t)
    &&& 0 <= e.to < 32
    &&& e.to == s || !contains(h.occ, e.to)
    &&& king ==> e.king
    &&& contains(h.last, e.to) ==> e.king
}

pub proof fn captures_end_well(h: Hunt, n: nat, king: bool, taken: u32, s: int, e: End)
    requires
        0 <= s < 32,
        contains(h.last, s) ==> king,
        ends(h, n, king, taken, s, e),
    ensures
        ends_well(h, king, taken, s, e),
    decreases n,
{
    hide(step);
    hide(exposed);
    hide(slides);
    reveal_with_fuel(ends, 2);
    broadcast use sets;

    if can_jump(h, king, taken, s) {
        let d = choose|d: int| 0 <= d < 4 && #[trigger] victim(h, king, taken, s, d) is Some && ends_after(
            h, n, king, taken, d, victim(h, king, taken, s, d)->0, e);
        victim_facts(h, king, taken, s, d);
        let v = victim(h, king, taken, s, d)->0;
        let t = choose|t: int| 0 <= t < 32 && #[trigger] may_land(h, king, taken, d, v, t)
            && ends(h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e);
        captures_end_well(h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e);
        assert(!contains(h.occ, t)) by {
            if king {
                slides_facts(h.occ, d, v, t);
            }
        }
        assert forall|u: int| 0 <= u < 32 && #[trigger] contains(e.taken, u) implies contains(taken, u) || contains(h.enemy, u) by {
            or_contains(taken, bit(v), u);
            bit_contains(v, u);
        }
    }
}

pub proof fn captures_take(b: Pieces, white: bool, a: Act)
    requires
        fine(b),
        captures(b, white, a),
    ensures
        ends_well(hunt(b, white, a.from), contains(b.kings, a.from), 0, a.from, a.end),
        a.end.taken != 0,
{
    fine_is(b, white);
    captures_end_well(hunt(b, white, a.from), 32, contains(b.kings, a.from), 0, a.from, a.end);
}

/// Whoever can capture can also finish it.
pub proof fn captures_end(h: Hunt, king: bool, taken: u32, s: int) -> (e: End)
    requires
        0 <= s < 32,
        taken != 0 || can_jump(h, king, taken, s),
    ensures
        finishes(h, king, taken, s, e),
    decreases left(h.enemy, taken),
{
    hide(step);
    hide(exposed);
    hide(slides);
    if can_jump(h, king, taken, s) {
        let d = if victim(h, king, taken, s, 0) is Some {
            0int
        } else if victim(h, king, taken, s, 1) is Some {
            1
        } else if victim(h, king, taken, s, 2) is Some {
            2
        } else {
            3
        };
        victim_facts(h, king, taken, s, d);
        let v = victim(h, king, taken, s, d)->0;
        let near = step(d, v)->0;
        step_fine(d, v);
        assert(lands(h, king, d, v, near)) by {
            reveal(slides);
        }
        let after = taken | bit(v);
        assert(after != 0) by {
            or_contains(taken, bit(v), v);
            bit_contains(v, v);
            empty_set(after);
        }
        let good = |t: int| 0 <= t < 32 && lands(h, king, d, v, t) && can_jump(h, king || contains(h.last, t), after, t);
        let t = if exists|t: int| #[trigger] good(t) {
            choose|t: int| #[trigger] good(t)
        } else {
            assert forall|u: int| 0 <= u < 32 && #[trigger] lands(h, king, d, v, u) implies !can_jump(
                h, king || contains(h.last, u), after, u) by {
                assert(!good(u));
            }
            near
        };
        assert(may_land(h, king, taken, d, v, t));
        let e = captures_end(h, king || contains(h.last, t), after, t);
        assert(ends_after(h, left(h.enemy, taken), king, taken, d, v, e));
        assert(goes_on(h, king, taken, s, d, e));
        finishes_is(h, king, taken, s, e);
        e
    } else {
        let e = End { to: s, taken, king };
        finishes_is(h, king, taken, s, e);
        e
    }
}

/// Whether the piece on `s` can capture.
pub open spec fn can_start(b: Pieces, white: bool, s: int) -> bool {
    &&& 0 <= s < 32
    &&& contains(own(b, white), s)
    &&& can_jump(hunt(b, white, s), contains(b.kings, s), 0, s)
}

pub open spec fn can_capture(b: Pieces, white: bool) -> bool {
    exists|s: int| #[trigger] can_start(b, white, s)
}

pub proof fn can_capture_is(b: Pieces, white: bool)
    ensures
        can_capture(b, white) == exists|a: Act| captures(b, white, a),
{
    hide(can_jump);
    if can_capture(b, white) {
        let s = choose|s: int| #[trigger] can_start(b, white, s);
        let h = hunt(b, white, s);
        let e = captures_end(h, contains(b.kings, s), 0, s);
        let a = Act { from: s, end: e };
        captures_are(b, white, a);
        assert(captures(b, white, a));
    }
    if exists|a: Act| captures(b, white, a) {
        let a = choose|a: Act| captures(b, white, a);
        captures_are(b, white, a);
        finishes_is(hunt(b, white, a.from), contains(b.kings, a.from), 0, a.from, a.end);
        assert(can_start(b, white, a.from));
    }
}

} // verus!
