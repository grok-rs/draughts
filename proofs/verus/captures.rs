//! What the recursion of `movegen.rs` computes, put in terms of the rules.

use crate::bitboard::{INNER, rank_set, rank_set_is, square_fine};
use crate::lemmas::*;
use crate::rules::*;
use vstd::prelude::*;

verus! {

/// A hunt as it can occur.
pub open spec fn sound(h: Hunt) -> bool {
    forall|s: int| 0 <= s < 32 && #[trigger] contains(h.enemy, s) ==> contains(h.occ, s)
}

/// The capture goes on in direction `d` and ends like `e`.
pub open spec fn goes_on(h: Hunt, king: bool, taken: u32, s: int, d: int, e: End) -> bool {
    victim(h, king, taken, s, d) is Some
        && ends_after(h, left(h.enemy, taken), king, taken, d, victim(h, king, taken, s, d)->0, e)
}

/// `ends` with the number of jumps that is always enough.
pub open spec fn finishes(h: Hunt, king: bool, taken: u32, s: int, e: End) -> bool {
    ends(h, left(h.enemy, taken), king, taken, s, e)
}

pub proof fn finishes_is(h: Hunt, king: bool, taken: u32, s: int, e: End)
    ensures
        finishes(h, king, taken, s, e) == if can_jump(h, king, taken, s) {
            goes_on(h, king, taken, s, 0, e) || goes_on(h, king, taken, s, 1, e) || goes_on(h, king, taken, s, 2, e)
                || goes_on(h, king, taken, s, 3, e)
        } else {
            taken != 0 && e == End { to: s, taken, king }
        },
{
    reveal_with_fuel(ends, 2);
    if can_jump(h, king, taken, s) {
        let n = left(h.enemy, taken);
        if finishes(h, king, taken, s, e) {
            let d = choose|d: int| 0 <= d < 4 && #[trigger] victim(h, king, taken, s, d) is Some
                && ends_after(h, n, king, taken, d, victim(h, king, taken, s, d)->0, e);
            assert(d == 0 || d == 1 || d == 2 || d == 3);
        }
    }
}

/// A victim is an enemy not taken yet.
pub proof fn victim_facts(h: Hunt, king: bool, taken: u32, s: int, d: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        victim(h, king, taken, s, d) is Some,
    ensures
        ({
            let v = victim(h, king, taken, s, d)->0;
            &&& 0 <= v < 32
            &&& contains(h.occ, v)
            &&& contains(h.enemy, v)
            &&& !contains(taken, v)
            &&& step(d, v) is Some
            &&& !contains(h.occ, step(d, v)->0)
            &&& beyond(d, s, v)
            &&& left(h.enemy, taken) == left(h.enemy, taken | bit(v)) + 1
        }),
{
    step_fine(d, s);
    if king {
        exposed_facts(h.occ, d, s);
    }
    one_less(h.enemy, taken, victim(h, king, taken, s, d)->0);
}

/// The capture goes on along the line that crosses the one it came along.
pub open spec fn turns(h: Hunt, taken: u32, s: int, other: int, e: End) -> bool {
    goes_on(h, true, taken, s, other, e) || goes_on(h, true, taken, s, other + 2, e)
}

pub open spec fn can_turn(h: Hunt, taken: u32, s: int, other: int) -> bool {
    victim(h, true, taken, s, other) is Some || victim(h, true, taken, s, other + 2) is Some
}

/// Having taken `v` in direction `d`, all landing squares of a king share what lies ahead, and the way back is closed.
proof fn from_landing(h: Hunt, taken: u32, d: int, v: int, t: int)
    requires
        0 <= d < 4,
        0 <= v < 32,
        contains(h.occ, v),
        contains(taken, v),
        slides(h.occ, d, v, t),
    ensures
        0 <= t < 32,
        taken != 0,
        victim(h, true, taken, t, d) == victim(h, true, taken, v, d),
        victim(h, true, taken, t, back(d)) is None,
        can_jump(h, true, taken, t) == (victim(h, true, taken, v, d) is Some || can_turn(h, taken, t, 1 - d % 2)),
{
    same_ahead(h.occ, d, v, t);
    only_victim_behind(h.occ, d, v, t);
    slides_facts(h.occ, d, v, t);
    assert(d == 0 || d == 1 || d == 2 || d == 3);
    zero_contains(v);
}

proof fn finishes_from_landing(h: Hunt, taken: u32, d: int, v: int, t: int, e: End)
    requires
        0 <= d < 4,
        0 <= v < 32,
        contains(h.occ, v),
        contains(taken, v),
        slides(h.occ, d, v, t),
    ensures
        finishes(h, true, taken, t, e) == if can_jump(h, true, taken, t) {
            goes_on(h, true, taken, v, d, e) || turns(h, taken, t, 1 - d % 2, e)
        } else {
            e == End { to: t, taken, king: true }
        },
{
    hide(step);
    hide(exposed);
    hide(slides);
    hide(ends);
    hide(ends_after);
    hide(victim);
    from_landing(h, taken, d, v, t);
    finishes_is(h, true, taken, t, e);
    assert(goes_on(h, true, taken, v, d, e) == goes_on(h, true, taken, t, d, e));
    assert(!goes_on(h, true, taken, t, back(d), e));
    assert(d == 0 || d == 1 || d == 2 || d == 3);
}

/// What `Sequence::king` has to find: everything that can follow once a king has taken `v` in direction `d`.
pub proof fn king_finds(h: Hunt, taken: u32, d: int, v: int)
    requires
        sound(h),
        0 <= d < 4,
        0 <= v < 32,
        contains(h.enemy, v),
        !contains(taken, v),
        step(d, v) is Some,
        !contains(h.occ, step(d, v)->0),
    ensures
        ({
            let taken2 = taken | bit(v);
            let other = 1 - d % 2;
            let stopped = victim(h, true, taken2, v, d) is None && forall|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t)
                ==> !can_turn(h, taken2, t, other);
            forall|e: End| #[trigger] ends_after(h, left(h.enemy, taken), true, taken, d, v, e) == if stopped {
                exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && e == End { to: t, taken: taken2, king: true }
            } else {
                goes_on(h, true, taken2, v, d, e) || exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t)
                    && turns(h, taken2, t, other, e)
            }
        }),
{
    broadcast use sets;

    let taken2 = taken | bit(v);
    let other = 1 - d % 2;
    let ahead = victim(h, true, taken2, v, d) is Some;
    let n = left(h.enemy, taken);
    one_less(h.enemy, taken, v);
    step_fine(d, v);
    let l = step(d, v)->0;
    assert(slides(h.occ, d, v, l));
    assert forall|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) implies
        can_jump(h, true, taken2, t) == (ahead || can_turn(h, taken2, t, other)) by {
        from_landing(h, taken2, d, v, t);
    }
    let stopped = !ahead && forall|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) ==> !can_turn(h, taken2, t, other);
    assert forall|t: int| 0 <= t < 32 implies #[trigger] may_land(h, true, taken, d, v, t) == (slides(h.occ, d, v, t) && (stopped
        || can_jump(h, true, taken2, t))) by {
        if slides(h.occ, d, v, t) && may_land(h, true, taken, d, v, t) && !can_jump(h, true, taken2, t) {
            assert forall|u: int| 0 <= u < 32 && #[trigger] slides(h.occ, d, v, u) implies !can_turn(h, taken2, u, other) by {
                assert(lands(h, true, d, v, u));
            }
        }
    }
    assert forall|e: End| #[trigger] ends_after(h, n, true, taken, d, v, e) == if stopped {
        exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && e == End { to: t, taken: taken2, king: true }
    } else {
        goes_on(h, true, taken2, v, d, e) || exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t)
            && turns(h, taken2, t, other, e)
    } by {
        if ends_after(h, n, true, taken, d, v, e) {
            let t = choose|t: int| 0 <= t < 32 && #[trigger] may_land(h, true, taken, d, v, t)
                && ends(h, (n - 1) as nat, true, taken2, t, e);
            assert(lands(h, true, d, v, t));
            from_landing(h, taken2, d, v, t);
            finishes_from_landing(h, taken2, d, v, t, e);
            assert(finishes(h, true, taken2, t, e));
            assert(slides(h.occ, d, v, t));
        }
        if stopped {
            if exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && e == (End { to: t, taken: taken2, king: true }) {
                let t = choose|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && e == (End { to: t, taken: taken2, king: true });
                from_landing(h, taken2, d, v, t);
                finishes_from_landing(h, taken2, d, v, t, e);
                assert(finishes(h, true, taken2, t, e));
                assert(may_land(h, true, taken, d, v, t));
            }
        } else {
            if goes_on(h, true, taken2, v, d, e) {
                from_landing(h, taken2, d, v, l);
                finishes_from_landing(h, taken2, d, v, l, e);
                assert(finishes(h, true, taken2, l, e));
                assert(may_land(h, true, taken, d, v, l));
            }
            if exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && turns(h, taken2, t, other, e) {
                let t = choose|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && turns(h, taken2, t, other, e);
                from_landing(h, taken2, d, v, t);
                finishes_from_landing(h, taken2, d, v, t, e);
                assert(finishes(h, true, taken2, t, e));
                assert(may_land(h, true, taken, d, v, t));
            }
        }
    }
}

/// Kings do not care where men become kings.
pub open spec fn plain(h: Hunt) -> Hunt {
    Hunt { occ: h.occ, enemy: h.enemy, last: 0 }
}

pub proof fn kings_need_no_last(h: Hunt, n: nat, taken: u32, s: int, e: End)
    ensures
        ends(h, n, true, taken, s, e) == ends(plain(h), n, true, taken, s, e),
    decreases n, 1nat,
{
    let g = plain(h);
    assert(forall|d: int| #[trigger] victim(h, true, taken, s, d) == victim(g, true, taken, s, d));
    assert forall|d: int| 0 <= d < 4 && #[trigger] victim(h, true, taken, s, d) is Some implies ends_after(
        h, n, true, taken, d, victim(h, true, taken, s, d)->0, e)
        == ends_after(g, n, true, taken, d, victim(h, true, taken, s, d)->0, e) by {
        kings_need_no_last_after(h, n, taken, d, victim(h, true, taken, s, d)->0, e);
    }
}

pub proof fn kings_need_no_last_after(h: Hunt, n: nat, taken: u32, d: int, v: int, e: End)
    ensures
        ends_after(h, n, true, taken, d, v, e) == ends_after(plain(h), n, true, taken, d, v, e),
    decreases n, 0nat,
{
    hide(step);
    hide(slides);
    hide(exposed);
    let g = plain(h);
    if n > 0 {
        assert forall|t: int| #![trigger may_land(h, true, taken, d, v, t)] #![trigger may_land(g, true, taken, d, v, t)]
            may_land(h, true, taken, d, v, t) == may_land(g, true, taken, d, v, t) by {
            assert(forall|u: int| #![trigger lands(h, true, d, v, u)] #![trigger lands(g, true, d, v, u)]
                lands(h, true, d, v, u) == lands(g, true, d, v, u));
            assert(forall|u: int|
                #![trigger can_jump(h, true, taken | bit(v), u)]
                #![trigger can_jump(g, true, taken | bit(v), u)]
                can_jump(h, true, taken | bit(v), u) == can_jump(g, true, taken | bit(v), u));
        }
        assert forall|t: int|
            #![trigger ends(h, (n - 1) as nat, true, taken | bit(v), t, e)]
            #![trigger may_land(h, true, taken, d, v, t)]
            #![trigger may_land(g, true, taken, d, v, t)]
            ends(h, (n - 1) as nat, true, taken | bit(v), t, e) == ends(g, (n - 1) as nat, true, taken | bit(v), t, e) by {
            kings_need_no_last(h, (n - 1) as nat, taken | bit(v), t, e);
        }
    }
}

/// A man has just one square to land on.
pub proof fn man_finds(h: Hunt, taken: u32, s: int, d: int, e: End)
    requires
        0 <= d < 4,
        0 <= s < 32,
        victim(h, false, taken, s, d) is Some,
    ensures
        ({
            let v = victim(h, false, taken, s, d)->0;
            let l = step(d, v)->0;
            &&& step(d, s) == Some(v)
            &&& step(d, v) == Some(l)
            &&& 0 <= l < 32
            &&& goes_on(h, false, taken, s, d, e) == finishes(h, contains(h.last, l), taken | bit(v), l, e)
        }),
{
    victim_facts(h, false, taken, s, d);
    let v = victim(h, false, taken, s, d)->0;
    let l = step(d, v)->0;
    step_fine(d, v);
    assert(forall|t: int| #[trigger] lands(h, false, d, v, t) <==> t == l);
    assert(may_land(h, false, taken, d, v, l));
    assert(forall|t: int| #[trigger] may_land(h, false, taken, d, v, t) ==> t == l);
}

/// Where the men of one side become kings.
pub open spec fn is_last_rank(last: u32) -> bool {
    ||| forall|t: int| 0 <= t < 32 ==> #[trigger] contains(last, t) == (rank(t) == 7)
    ||| forall|t: int| 0 <= t < 32 ==> #[trigger] contains(last, t) == (rank(t) == 0)
}

/// A new king cannot go on along the line it came along.
pub open spec fn line_is_closed(h: Hunt, taken: u32, s: int, line: int) -> bool {
    victim(h, true, taken, s, line) is None && victim(h, true, taken, s, line + 2) is None
}

pub proof fn promotion_closes_the_line(h: Hunt, taken: u32, s: int, d: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        is_last_rank(h.last),
        !contains(h.last, s),
        victim(h, false, taken, s, d) is Some,
        contains(h.last, step(d, step(d, s)->0)->0),
    ensures
        ({
            let v = step(d, s)->0;
            line_is_closed(h, taken | bit(v), step(d, v)->0, d % 2)
        }),
{
    hide(file);
    hide(rank);
    hide(number);
    victim_facts(h, false, taken, s, d);
    let v = step(d, s)->0;
    let l = step(d, v)->0;
    or_contains(taken, bit(v), v);
    bit_contains(v, v);
    step_fine(d, v);
    step_climbs(d, s);
    step_climbs(d, v);
    step_climbs(d, l);
    square_fine(s);
    square_fine(l);
    if step(d, l) is Some {
        step_fine(d, l);
        square_fine(step(d, l)->0);
    }
    assert(slides(h.occ, d, v, l));
    only_victim_behind(h.occ, d, v, l);
    assert(contains(taken | bit(v), v));
    assert(d == 0 || d == 1 || d == 2 || d == 3);
}

// ---- One step as a rotation, `bitboard.rs: step` ----

pub open spec fn turned(m: u32, d: int) -> u32 {
    if d == 0 {
        vstd::wrapping::u32_specs::rotate_left(m, 7)
    } else if d == 1 {
        vstd::wrapping::u32_specs::rotate_left(m, 1)
    } else if d == 2 {
        vstd::wrapping::u32_specs::rotate_right(m, 7)
    } else {
        vstd::wrapping::u32_specs::rotate_right(m, 1)
    }
}

pub open spec fn turn_is_fine(d: int, s: int) -> bool {
    &&& contains(INNER, s) ==> step(d, s) is Some
    &&& match step(d, s) {
        Some(t) => turned(1u32 << (s as u32), d) == 1u32 << (t as u32) && (step(d, t) is Some ==> contains(INNER, t)),
        None => turned(1u32 << (s as u32), d) & INNER == 0,
    }
}

pub open spec fn turns_are_fine(i: nat) -> bool
    decreases i,
{
    i == 0 || turn_is_fine((i - 1) % 4, (i - 1) / 4) && turns_are_fine((i - 1) as nat)
}

proof fn turns_are_fine_at(i: nat, j: int)
    requires
        turns_are_fine(i),
        0 <= j < i,
    ensures
        turn_is_fine(j % 4, j / 4),
    decreases i,
{
    if j < i - 1 {
        turns_are_fine_at((i - 1) as nat, j);
    }
}

pub proof fn turn_fine(d: int, s: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
    ensures
        turn_is_fine(d, s),
{
    assert(turns_are_fine(128)) by (compute_only);
    turns_are_fine_at(128, 4 * s + d);
    assert((4 * s + d) % 4 == d && (4 * s + d) / 4 == s) by (nonlinear_arith)
        requires
            0 <= d < 4,
    ;
}

/// The jump of a man as `Sequence::man` computes it.
pub proof fn man_jump_is_right(h: Hunt, taken: u32, s: int, d: int)
    requires
        sound(h),
        0 <= d < 4,
        0 <= s < 32,
    ensures
        ({
            let mid = turned(bit(s), d) & (h.enemy & INNER & !taken);
            let land = turned(mid, d) & !h.occ;
            &&& (land != 0) == (victim(h, false, taken, s, d) is Some)
            &&& land != 0 ==> mid == bit(step(d, s)->0) && land == bit(step(d, step(d, s)->0)->0)
        }),
{
    hide(step);
    hide(turned);
    broadcast use sets;

    turn_fine(d, s);
    step_fine(d, s);
    let targets = h.enemy & INNER & !taken;
    let mid = turned(bit(s), d) & targets;
    let land = turned(mid, d) & !h.occ;
    assert(turned(0, d) == 0) by {
        reveal(turned);
        assert((0u32 << 7) | (0u32 >> 25) == 0) by (bit_vector);
        assert((0u32 << 1) | (0u32 >> 31) == 0) by (bit_vector);
        assert((0u32 >> 7) | (0u32 << 25) == 0) by (bit_vector);
        assert((0u32 >> 1) | (0u32 << 31) == 0) by (bit_vector);
    }
    assert(0u32 & !h.occ == 0) by (bit_vector);
    match step(d, s) {
        None => {
            let r = turned(bit(s), d);
            let (e, i) = (h.enemy, INNER);
            assert(r & i == 0 ==> r & (e & i & !taken) == 0) by (bit_vector);
        }
        Some(v) => {
            assert(turned(bit(s), d) == bit(v));
            if contains(targets, v) {
                assert forall|t: int| 0 <= t < 32 implies contains(mid, t) == (t == v) by {
                    and_contains(bit(v), targets, t);
                }
                single(mid, v);
                turn_fine(d, v);
                step_fine(d, v);
                let l = step(d, v)->0;
                assert(turned(mid, d) == bit(l));
                assert forall|t: int| 0 <= t < 32 implies contains(land, t) == (t == l && !contains(h.occ, l)) by {
                    and_contains(bit(l), !h.occ, t);
                }
                if contains(h.occ, l) {
                    empty_set(land);
                } else {
                    single(land, l);
                }
            } else {
                empty_set(mid);
            }
        }
    }
}

} // verus!
