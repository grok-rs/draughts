//! Facts about sets of squares as bits, and about lines of the board.

use crate::rules::*;
use vstd::prelude::*;
use vstd::std_specs::bits::*;

verus! {

// ---- Sets as bits ----

pub broadcast proof fn and_contains(a: u32, b: u32, s: int)
    requires
        0 <= s < 32,
    ensures
        #[trigger] contains(a & b, s) == (contains(a, s) && contains(b, s)),
{
    let i = s as u32;
    assert(((a & b) >> i) & 1 == 1 <==> (a >> i) & 1 == 1 && (b >> i) & 1 == 1) by (bit_vector);
}

pub broadcast proof fn or_contains(a: u32, b: u32, s: int)
    requires
        0 <= s < 32,
    ensures
        #[trigger] contains(a | b, s) == (contains(a, s) || contains(b, s)),
{
    let i = s as u32;
    assert(((a | b) >> i) & 1 == 1 <==> (a >> i) & 1 == 1 || (b >> i) & 1 == 1) by (bit_vector);
}

pub broadcast proof fn not_contains(a: u32, s: int)
    requires
        0 <= s < 32,
    ensures
        #[trigger] contains(!a, s) == !contains(a, s),
{
    let i = s as u32;
    assert(((!a) >> i) & 1 == 1 <==> (a >> i) & 1 != 1) by (bit_vector)
        requires
            i < 32,
    ;
}

pub broadcast proof fn bit_contains(t: int, s: int)
    requires
        0 <= s < 32,
        0 <= t < 32,
    ensures
        #[trigger] contains(bit(t), s) == (s == t),
{
    let (i, j) = (s as u32, t as u32);
    assert(((1u32 << j) >> i) & 1 == 1 <==> i == j) by (bit_vector)
        requires
            i < 32,
            j < 32,
    ;
}

pub broadcast proof fn zero_contains(s: int)
    requires
        0 <= s < 32,
    ensures
        !#[trigger] contains(0, s),
{
    let i = s as u32;
    assert((0u32 >> i) & 1 != 1) by (bit_vector);
}

pub broadcast group sets {
    and_contains,
    or_contains,
    not_contains,
    bit_contains,
    zero_contains,
}

/// The lowest element.
pub open spec fn first(m: u32) -> int {
    u32_trailing_zeros(m) as int
}

pub proof fn first_is_in(m: u32)
    requires
        m != 0,
    ensures
        0 <= first(m) < 32,
        contains(m, first(m)),
{
    axiom_u32_trailing_zeros(m);
}

/// Sets with the same elements are equal.
pub proof fn same_set(a: u32, b: u32)
    requires
        forall|s: int| 0 <= s < 32 ==> contains(a, s) == contains(b, s),
    ensures
        a == b,
{
    if a != b {
        assert(a ^ b != 0) by (bit_vector)
            requires
                a != b,
        ;
        first_is_in(a ^ b);
        let i = first(a ^ b) as u32;
        assert(((a ^ b) >> i) & 1 == 1 ==> ((a >> i) & 1 == 1) != ((b >> i) & 1 == 1)) by (bit_vector);
        assert(contains(a, i as int) == contains(b, i as int));
    }
}

pub proof fn empty_set(m: u32)
    ensures
        m == 0 <==> forall|s: int| 0 <= s < 32 ==> !contains(m, s),
{
    broadcast use sets;

    if forall|s: int| 0 <= s < 32 ==> !contains(m, s) {
        same_set(m, 0);
    }
}

/// A set with just one element.
pub proof fn single(m: u32, s: int)
    requires
        0 <= s < 32,
        forall|t: int| 0 <= t < 32 ==> contains(m, t) == (t == s),
    ensures
        m == bit(s),
        m != 0,
        first(m) == s,
{
    broadcast use sets;

    same_set(m, bit(s));
    empty_set(m);
    assert(contains(m, s));
    first_is_in(m);
}

pub proof fn first_of_bit(s: int)
    requires
        0 <= s < 32,
    ensures
        first(bit(s)) == s,
        bit(s) != 0,
{
    broadcast use sets;

    single(bit(s), s);
}

/// How many of the first `k` squares are in the set.
pub open spec fn count(m: u32, k: nat) -> nat
    decreases k,
{
    if k == 0 { 0 } else { count(m, (k - 1) as nat) + if contains(m, k - 1) { 1nat } else { 0 } }
}

pub proof fn count_without(a: u32, b: u32, s: int, k: nat)
    requires
        0 <= s < 32,
        k <= 32,
        contains(a, s),
        forall|t: int| 0 <= t < 32 ==> contains(b, t) == (contains(a, t) && t != s),
    ensures
        count(a, k) == count(b, k) + if s < k { 1nat } else { 0 },
    decreases k,
{
    if k > 0 {
        count_without(a, b, s, (k - 1) as nat);
    }
}

/// Enemy pieces not taken yet: so many jumps at most.
pub open spec fn left(enemy: u32, taken: u32) -> nat {
    count(enemy & !taken, 32)
}

pub proof fn one_less(enemy: u32, taken: u32, v: int)
    requires
        0 <= v < 32,
        contains(enemy, v),
        !contains(taken, v),
    ensures
        left(enemy, taken) == left(enemy, taken | bit(v)) + 1,
{
    broadcast use sets;

    count_without(enemy & !taken, enemy & !(taken | bit(v)), v, 32);
}

// ---- Lines ----

pub open spec fn back(d: int) -> int {
    (d + 2) % 4
}

/// `t` lies beyond `s` in direction `d`.
pub open spec fn beyond(d: int, s: int, t: int) -> bool
    decreases room(d, s),
    when 0 <= d < 4 && 0 <= s < 32
    via beyond_ends
{
    match step(d, s) {
        Some(u) => t == u || beyond(d, u, t),
        None => false,
    }
}

#[via_fn]
proof fn beyond_ends(d: int, s: int, t: int) {
    step_fine(d, s);
}

/// Lines go up or down all the way, and stay on the board.
pub proof fn beyond_climbs(d: int, s: int, t: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        beyond(d, s, t),
    ensures
        0 <= t < 32,
        d < 2 ==> rank(t) > rank(s),
        d >= 2 ==> rank(t) < rank(s),
    decreases room(d, s),
{
    step_fine(d, s);
    step_climbs(d, s);
    let u = step(d, s)->0;
    if t != u {
        beyond_climbs(d, u, t);
    }
}

pub open spec fn climbs(i: nat) -> bool
    decreases i,
{
    i == 0 || climbs((i - 1) as nat) && match step((i - 1) % 4, (i - 1) / 4) {
        Some(t) => rank(t) == rank((i - 1) / 4) + if (i - 1) % 4 < 2 { 1int } else { -1 },
        None => true,
    }
}

proof fn climbs_at(i: nat, j: int)
    requires
        climbs(i),
        0 <= j < i,
    ensures
        match step(j % 4, j / 4) {
            Some(t) => rank(t) == rank(j / 4) + if j % 4 < 2 { 1int } else { -1 },
            None => true,
        },
    decreases i,
{
    if j < i - 1 {
        climbs_at((i - 1) as nat, j);
    }
}

pub proof fn step_climbs(d: int, s: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
    ensures
        match step(d, s) {
            Some(t) => rank(t) == rank(s) + if d < 2 { 1int } else { -1 },
            None => true,
        },
{
    assert(climbs(128)) by (compute_only);
    climbs_at(128, 4 * s + d);
    assert((4 * s + d) % 4 == d && (4 * s + d) / 4 == s) by (nonlinear_arith)
        requires
            0 <= d < 4,
    ;
}

pub proof fn slides_facts(occ: u32, d: int, s: int, t: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        slides(occ, d, s, t),
    ensures
        0 <= t < 32,
        !contains(occ, t),
        beyond(d, s, t),
    decreases room(d, s),
{
    step_fine(d, s);
    let u = step(d, s)->0;
    if t != u {
        slides_facts(occ, d, u, t);
    }
}

pub proof fn exposed_facts(occ: u32, d: int, s: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        exposed(occ, d, s) is Some,
    ensures
        ({
            let v = exposed(occ, d, s)->0;
            &&& 0 <= v < 32
            &&& contains(occ, v)
            &&& beyond(d, s, v)
            &&& step(d, v) is Some
            &&& !contains(occ, step(d, v)->0)
            &&& slides(occ, d, v, step(d, v)->0)
        }),
    decreases room(d, s),
{
    step_fine(d, s);
    let u = step(d, s)->0;
    if !contains(occ, u) {
        exposed_facts(occ, d, u);
    }
}

/// From every square a king slides to, it sees the same piece ahead.
pub proof fn same_ahead(occ: u32, d: int, s: int, t: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        slides(occ, d, s, t),
    ensures
        exposed(occ, d, t) == exposed(occ, d, s),
    decreases room(d, s),
{
    step_fine(d, s);
    let u = step(d, s)->0;
    if t != u {
        same_ahead(occ, d, u, t);
    }
}

/// What a king sees that comes to `s` in direction `d`.
spec fn exposed_at(occ: u32, d: int, s: int) -> Option<int> {
    if !contains(occ, s) {
        exposed(occ, d, s)
    } else {
        match step(d, s) {
            Some(l) => if !contains(occ, l) { Some(s) } else { None },
            None => None,
        }
    }
}

/// Looking back from a square behind `s`, a king sees what there is at `s`.
proof fn look_back(occ: u32, d: int, s: int, t: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        slides(occ, d, s, t),
    ensures
        exposed(occ, back(d), t) == exposed_at(occ, back(d), s),
    decreases room(d, s),
{
    step_fine(d, s);
    let u = step(d, s)->0;
    if t != u {
        look_back(occ, d, u, t);
    }
}

/// Behind a piece just jumped, the way back is closed by that piece.
pub proof fn only_victim_behind(occ: u32, d: int, v: int, t: int)
    requires
        0 <= d < 4,
        0 <= v < 32,
        contains(occ, v),
        slides(occ, d, v, t),
    ensures
        exposed(occ, back(d), t) is Some ==> exposed(occ, back(d), t) == Some(v),
{
    look_back(occ, d, v, t);
}

} // verus!
