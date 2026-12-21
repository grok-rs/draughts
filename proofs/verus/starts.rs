//! How captures begin: what `men_captures` and `king_captures` of `movegen.rs` list.

use crate::captures::*;
use crate::first_jumps::*;
use crate::legal::*;
use crate::lemmas::*;
use crate::rules::*;
use vstd::prelude::*;

verus! {

pub open spec fn occupied(b: Pieces) -> u32 {
    b.white | b.black
}

/// The origin of a jump that lands on `t`.
pub open spec fn origin(d: int, t: int) -> int {
    unhop(d, unhop(d, t))
}

/// A man can make its first jump in direction `d` and land on `t`.
pub open spec fn jumps_to(b: Pieces, white: bool, d: int, t: int) -> bool {
    let s = origin(d, t);
    contains(own(b, white), s) && !contains(b.kings, s) && could_jump(occupied(b), own(b, !white), d, s)
}

/// A capture that begins with this jump.
pub open spec fn man_move(b: Pieces, white: bool, d: int, t: int, a: Act) -> bool {
    let s = origin(d, t);
    jumps_to(b, white, d, t) && a.from == s && finishes(hunt(b, white, s), contains(promotion(white), t), bit(unhop(d, t)), t, a.end)
}

pub open spec fn king_move(b: Pieces, white: bool, s: int, a: Act) -> bool {
    &&& contains(own(b, white), s)
    &&& contains(b.kings, s)
    &&& a.from == s
    &&& finishes(hunt(b, white, s), true, 0, s, a.end)
}

/// A jump from `s` as the rules see it.
pub proof fn first_jump(b: Pieces, white: bool, s: int, d: int, e: End)
    requires
        fine(b),
        0 <= d < 4,
        0 <= s < 32,
        contains(own(b, white), s),
        !contains(b.kings, s),
    ensures
        ({
            let h = hunt(b, white, s);
            let v = hop(d, s);
            let l = hop(d, v);
            &&& could_jump(occupied(b), own(b, !white), d, s) == (victim(h, false, 0, s, d) is Some)
            &&& could_jump(occupied(b), own(b, !white), d, s) ==> {
                &&& goes_on(h, false, 0, s, d, e) == finishes(h, contains(h.last, l), bit(v), l, e)
                &&& contains(h.last, l) ==> line_is_closed(plain(h), bit(v), l, d % 2)
                &&& !contains(occupied(b), l)
            }
            &&& !could_jump(occupied(b), own(b, !white), d, s) ==> !goes_on(h, false, 0, s, d, e)
        }),
{
    hide(step);
    hide(hop);
    hide(unhop);
    hide(exposed);
    hide(finishes);
    broadcast use sets;

    let h = hunt(b, white, s);
    let occ = occupied(b);
    let v = hop(d, s);
    let l = hop(d, v);
    last_ranks(white);
    fine_is(b, white);
    hunts_are_sound(b, white, s);
    assert(0 <= v < 32 && 0 <= l < 32) by {
        reveal(hop);
    }
    hop_fine(d, s);
    hop_fine(d, v);
    step_fine(d, s);
    step_fine(d, v);
    step_climbs(d, s);
    step_climbs(d, v);
    bit_contains(s, v);
    bit_contains(s, l);
    if step(d, s) is Some && step(d, v) is Some {
        assert(l != s && v != s);
        assert(contains(h.occ, l) == contains(occ, l));
        assert(contains(h.enemy, v) ==> contains(h.occ, v));
    }
    if could_jump(occ, h.enemy, d, s) {
        man_finds(h, 0, s, d, e);
        assert(0u32 | bit(v) == bit(v)) by {
            let m = bit(v);
            assert(0u32 | m == m) by (bit_vector);
        }
        if contains(h.last, l) {
            promotion_closes_the_line(h, 0, s, d);
        }
    }
}

/// Captures of men, sorted by the direction and the landing square of the first jump.
pub proof fn men_capture(b: Pieces, white: bool, a: Act)
    requires
        fine(b),
    ensures
        (captures(b, white, a) && !contains(b.kings, a.from)) == exists|d: int, t: int| 0 <= d < 4 && 0 <= t < 32
            && #[trigger] man_move(b, white, d, t, a),
{
    hide(step);
    hide(exposed);
    hide(finishes);
    hide(could_jump);
    hide(victim);
    hide(goes_on);
    captures_are(b, white, a);
    let s = a.from;
    if 0 <= s < 32 && contains(own(b, white), s) && !contains(b.kings, s) {
        let h = hunt(b, white, s);
        finishes_is(h, false, 0, s, a.end);
        assert forall|d: int| 0 <= d < 4 implies #[trigger] goes_on(h, false, 0, s, d, a.end) == man_move(
            b, white, d, hop(d, hop(d, s)), a) by {
            first_jump(b, white, s, d, a.end);
            hop_fine(d, s);
            hop_fine(d, hop(d, s));
        }
        assert forall|d: int, t: int| 0 <= d < 4 && 0 <= t < 32 && #[trigger] man_move(b, white, d, t, a) implies goes_on(
            h, false, 0, s, d, a.end) && can_jump(h, false, 0, s) by {
            hop_fine(d, t);
            hop_fine(d, unhop(d, t));
            first_jump(b, white, s, d, a.end);
            assert(hop(d, hop(d, s)) == t);
            assert(d == 0 || d == 1 || d == 2 || d == 3);
        }
        first_jump(b, white, s, 0, a.end);
        first_jump(b, white, s, 1, a.end);
        first_jump(b, white, s, 2, a.end);
        first_jump(b, white, s, 3, a.end);
        assert(goes_on(h, false, 0, s, 0, a.end) == man_move(b, white, 0, hop(0, hop(0, s)), a));
        assert(goes_on(h, false, 0, s, 1, a.end) == man_move(b, white, 1, hop(1, hop(1, s)), a));
        assert(goes_on(h, false, 0, s, 2, a.end) == man_move(b, white, 2, hop(2, hop(2, s)), a));
        assert(goes_on(h, false, 0, s, 3, a.end) == man_move(b, white, 3, hop(3, hop(3, s)), a));
    }
    assert forall|d: int, t: int| 0 <= d < 4 && 0 <= t < 32 && #[trigger] man_move(b, white, d, t, a) implies 0 <= s < 32
        && contains(own(b, white), s) && !contains(b.kings, s) by {}
}

/// Where the landing square allows no further jump and is not on the last rank, the capture is over.
pub proof fn ends_at_once(b: Pieces, white: bool, d: int, t: int, a: Act)
    requires
        fine(b),
        0 <= d < 4,
        0 <= t < 32,
        jumps_to(b, white, d, t),
        !contains(promotion(white), t),
        !could_jump(occupied(b), own(b, !white), 0, t),
        !could_jump(occupied(b), own(b, !white), 1, t),
        !could_jump(occupied(b), own(b, !white), 2, t),
        !could_jump(occupied(b), own(b, !white), 3, t),
    ensures
        man_move(b, white, d, t, a) == (a == Act { from: origin(d, t), end: End { to: t, taken: bit(unhop(d, t)), king: false } }),
{
    hide(could_jump);
    hide(finishes);
    hide(victim);
    hide(unhop);
    hide(hop);
    let s = origin(d, t);
    let v = unhop(d, t);
    let h = hunt(b, white, s);
    assert(0 <= s < 32 && 0 <= v < 32) by {
        reveal(unhop);
    }
    hop_fine(d, t);
    hop_fine(d, v);
    hop_fine(d, s);
    hunts_are_sound(b, white, s);
    assert forall|u: int| 0 <= u < 32 implies #[trigger] contains(h.occ, u) == (contains(occupied(b), u) && u != s) by {
        broadcast use sets;

        bit_contains(s, u);
    }
    assert(contains(occupied(b), s)) by {
        broadcast use sets;
    }
    no_update_needed(h, occupied(b), s, d);
    finishes_is(h, false, bit(v), t, a.end);
    first_of_bit(v);
}

/// Where it does not end at once, `man` or `promoted` has to go on from a state they can handle.
pub proof fn goes_on_well(b: Pieces, white: bool, d: int, t: int)
    requires
        fine(b),
        0 <= d < 4,
        0 <= t < 32,
        jumps_to(b, white, d, t),
    ensures
        ({
            let h = hunt(b, white, origin(d, t));
            &&& 0 <= origin(d, t) < 32
            &&& 0 <= unhop(d, t) < 32
            &&& sound(h)
            &&& bit(unhop(d, t)) != 0
            &&& !contains(h.occ, t)
            &&& contains(h.last, t) ==> line_is_closed(plain(h), bit(unhop(d, t)), t, d % 2)
            &&& forall|e: End| #[trigger] finishes(h, true, bit(unhop(d, t)), t, e) == finishes(plain(h), true, bit(unhop(d, t)), t, e)
        }),
{
    hide(could_jump);
    hide(finishes);
    hide(unhop);
    hide(hop);
    let s = origin(d, t);
    let v = unhop(d, t);
    let h = hunt(b, white, s);
    assert(0 <= s < 32 && 0 <= v < 32) by {
        reveal(unhop);
    }
    hop_fine(d, t);
    hop_fine(d, v);
    first_of_bit(v);
    hunts_are_sound(b, white, s);
    first_jump(b, white, s, d, End { to: 0, taken: 0, king: false });
    assert(!contains(h.occ, t)) by {
        broadcast use sets;
    }
    assert forall|e: End| #[trigger] finishes(h, true, bit(v), t, e) == finishes(plain(h), true, bit(v), t, e) by {
        reveal(finishes);
        kings_need_no_last(h, left(h.enemy, bit(v)), bit(v), t, e);
    }
}

pub proof fn king_capture(b: Pieces, white: bool, a: Act)
    ensures
        (captures(b, white, a) && contains(b.kings, a.from)) == (0 <= a.from < 32 && king_move(b, white, a.from, a)),
{
    captures_are(b, white, a);
}

/// Whether men or kings can capture, as `movegen.rs` finds it out.
pub proof fn can_start_is(b: Pieces, white: bool, s: int)
    requires
        fine(b),
        0 <= s < 32,
        contains(own(b, white), s),
        !contains(b.kings, s),
    ensures
        can_start(b, white, s) == (could_jump(occupied(b), own(b, !white), 0, s) || could_jump(occupied(b), own(b, !white), 1, s)
            || could_jump(occupied(b), own(b, !white), 2, s) || could_jump(occupied(b), own(b, !white), 3, s)),
{
    hide(could_jump);
    hide(victim);
    let e = End { to: 0, taken: 0, king: false };
    first_jump(b, white, s, 0, e);
    first_jump(b, white, s, 1, e);
    first_jump(b, white, s, 2, e);
    first_jump(b, white, s, 3, e);
}

} // verus!
