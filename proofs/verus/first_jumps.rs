//! First jumps of men, which `movegen.rs` finds for all men at once.

use crate::bitboard::*;
use crate::captures::*;
use crate::lemmas::*;
use crate::rules::*;
use vstd::prelude::*;
use vstd::std_specs::bits::*;
use vstd::wrapping::u32_specs::{rotate_left, rotate_right};

verus! {

/// A step adds this to the number of the square, modulo 32.
pub open spec fn offset(d: int) -> int {
    if d == 0 { 7 } else if d == 1 { 1 } else if d == 2 { 25 } else { 31 }
}

pub open spec fn hop(d: int, s: int) -> int {
    (s + offset(d)) % 32
}

/// From the landing square back to the victim and to the origin.
pub open spec fn unhop(d: int, t: int) -> int {
    (t + 32 - offset(d)) % 32
}

pub open spec fn hop_is_fine(d: int, s: int) -> bool {
    &&& match step(d, s) {
        Some(t) => t == hop(d, s) && unhop(d, t) == s,
        None => !contains(INNER, hop(d, s)),
    }
    &&& unhop(d, hop(d, s)) == s && hop(d, unhop(d, s)) == s
    &&& hop(d, s) != hop((d + 1) % 4, s) && hop(d, s) != hop((d + 2) % 4, s) && hop(d, s) != hop((d + 3) % 4, s)
    &&& hop(d, hop(d, s)) != hop((d + 1) % 4, hop((d + 1) % 4, s))
    &&& hop(d, hop(d, s)) != hop((d + 2) % 4, hop((d + 2) % 4, s))
    &&& hop(d, hop(d, s)) != hop((d + 3) % 4, hop((d + 3) % 4, s))
    &&& hop(back(d), hop(d, s)) == s
}

pub open spec fn hops_are_fine(i: nat) -> bool
    decreases i,
{
    i == 0 || hop_is_fine((i - 1) % 4, (i - 1) / 4) && hops_are_fine((i - 1) as nat)
}

proof fn hops_are_fine_at(i: nat, j: int)
    requires
        hops_are_fine(i),
        0 <= j < i,
    ensures
        hop_is_fine(j % 4, j / 4),
    decreases i,
{
    if j < i - 1 {
        hops_are_fine_at((i - 1) as nat, j);
    }
}

pub proof fn hop_fine(d: int, s: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
    ensures
        hop_is_fine(d, s),
{
    assert(hops_are_fine(128)) by (compute_only);
    hops_are_fine_at(128, 4 * s + d);
    assert((4 * s + d) % 4 == d && (4 * s + d) / 4 == s) by (nonlinear_arith)
        requires
            0 <= d < 4,
    ;
}

pub proof fn rotations_contain(m: u32, s: int)
    requires
        0 <= s < 32,
    ensures
        contains(rotate_left(m, 7), s) == contains(m, (s + 25) % 32),
        contains(rotate_left(m, 1), s) == contains(m, (s + 31) % 32),
        contains(rotate_right(m, 7), s) == contains(m, (s + 7) % 32),
        contains(rotate_right(m, 1), s) == contains(m, (s + 1) % 32),
        contains(rotate_left(m, 14), s) == contains(m, (s + 18) % 32),
        contains(rotate_left(m, 2), s) == contains(m, (s + 30) % 32),
        contains(rotate_right(m, 14), s) == contains(m, (s + 14) % 32),
        contains(rotate_right(m, 2), s) == contains(m, (s + 2) % 32),
{
    let i = s as u32;
    assert(i < 32 ==> ((m << 7 | m >> 25) >> i) & 1 == (m >> ((i + 25) % 32)) & 1) by (bit_vector);
    assert(i < 32 ==> ((m << 1 | m >> 31) >> i) & 1 == (m >> ((i + 31) % 32)) & 1) by (bit_vector);
    assert(i < 32 ==> ((m >> 7 | m << 25) >> i) & 1 == (m >> ((i + 7) % 32)) & 1) by (bit_vector);
    assert(i < 32 ==> ((m >> 1 | m << 31) >> i) & 1 == (m >> ((i + 1) % 32)) & 1) by (bit_vector);
    assert(i < 32 ==> ((m << 14 | m >> 18) >> i) & 1 == (m >> ((i + 18) % 32)) & 1) by (bit_vector);
    assert(i < 32 ==> ((m << 2 | m >> 30) >> i) & 1 == (m >> ((i + 30) % 32)) & 1) by (bit_vector);
    assert(i < 32 ==> ((m >> 14 | m << 18) >> i) & 1 == (m >> ((i + 14) % 32)) & 1) by (bit_vector);
    assert(i < 32 ==> ((m >> 2 | m << 30) >> i) & 1 == (m >> ((i + 2) % 32)) & 1) by (bit_vector);
}

/// A man on `s` could jump in direction `d`.
pub open spec fn could_jump(occ: u32, enemy: u32, d: int, s: int) -> bool {
    match step(d, s) {
        Some(v) => contains(enemy, v) && match step(d, v) {
            Some(l) => !contains(occ, l),
            None => false,
        },
        None => false,
    }
}

/// `jump_origins` as sets.
pub open spec fn origins_are_right(origins: [u32; 4], occ: u32, enemy: u32) -> bool {
    forall|d: int, s: int| 0 <= d < 4 && 0 <= s < 32 ==> #[trigger] contains(origins[d], s) == could_jump(occ, enemy, d, s)
}

pub proof fn origin_is_right(occ: u32, enemy: u32, d: int, s: int, o: u32)
    requires
        0 <= d < 4,
        0 <= s < 32,
        contains(o, s) == (contains(enemy & INNER, hop(d, s)) && !contains(occ, hop(d, hop(d, s)))),
    ensures
        contains(o, s) == could_jump(occ, enemy, d, s),
{
    hide(step);
    let v = hop(d, s);
    hop_fine(d, s);
    hop_fine(d, v);
    turn_fine(d, v);
    turn_fine(d, s);
    and_contains(enemy, INNER, v);
}

/// One direction of `no_update_needed`.
proof fn no_update_needed_for(h: Hunt, occ: u32, s: int, d: int, x: int)
    requires
        sound(h),
        0 <= d < 4,
        0 <= x < 4,
        0 <= s < 32,
        contains(occ, s),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(h.occ, t) == (contains(occ, t) && t != s),
        could_jump(occ, h.enemy, d, s),
    ensures
        ({
            let v = hop(d, s);
            let l = hop(d, v);
            (victim(h, false, bit(v), l, x) is Some) == could_jump(occ, h.enemy, x, l)
        }),
{
    hide(step);
    hide(hop);
    hide(unhop);
    hide(exposed);
    let v = hop(d, s);
    let l = hop(d, v);
    assert(0 <= v < 32 && 0 <= l < 32) by {
        reveal(hop);
    }
    hop_fine(d, s);
    hop_fine(d, v);
    step_fine(d, s);
    step_fine(d, v);
    assert(step(d, s) == Some(v));
    assert(step(d, v) == Some(l));
    hop_fine(x, l);
    step_fine(x, l);
    if step(x, l) is Some {
        let u = hop(x, l);
        assert(0 <= u < 32) by {
            reveal(hop);
        }
        hop_fine(x, u);
        step_fine(x, u);
        bit_contains(v, u);
        if step(x, u) is Some {
            let m = hop(x, u);
            assert(0 <= m < 32) by {
                reveal(hop);
            }
            assert(contains(h.enemy, u) ==> contains(h.occ, u));
            assert(m == s || (contains(h.occ, m) == contains(occ, m)));
            hop_back(d, s, x);
            if contains(h.enemy, u) && u != v && m == s {
                assert(false);
            }
            if u == v {
                assert(m == s);
            }
        }
    }
}

pub open spec fn hop_back_is_fine(d: int, s: int, x: int) -> bool {
    let l = hop(d, hop(d, s));
    (hop(x, l) == hop(d, s)) == (hop(x, hop(x, l)) == s)
}

pub open spec fn hops_back_are_fine(i: nat) -> bool
    decreases i,
{
    i == 0 || hop_back_is_fine((i - 1) % 4, (i - 1) / 4 % 32, (i - 1) / 128) && hops_back_are_fine((i - 1) as nat)
}

proof fn hops_back_are_fine_at(i: nat, j: int)
    requires
        hops_back_are_fine(i),
        0 <= j < i,
    ensures
        hop_back_is_fine(j % 4, j / 4 % 32, j / 128),
    decreases i,
{
    if j < i - 1 {
        hops_back_are_fine_at((i - 1) as nat, j);
    }
}

/// Two hops lead back to the origin only over the piece that was just taken.
proof fn hop_back(d: int, s: int, x: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        0 <= x < 4,
    ensures
        hop_back_is_fine(d, s, x),
{
    assert(hops_back_are_fine(512)) by (compute_only);
    let j = 128 * x + 4 * s + d;
    hops_back_are_fine_at(512, j);
    assert(j % 4 == d && j / 4 % 32 == s && j / 128 == x);
}

/// The first jump is over: whether it goes on can be read off the board as it was before.
pub proof fn no_update_needed(h: Hunt, occ: u32, s: int, d: int)
    requires
        sound(h),
        0 <= d < 4,
        0 <= s < 32,
        contains(occ, s),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(h.occ, t) == (contains(occ, t) && t != s),
        could_jump(occ, h.enemy, d, s),
    ensures
        ({
            let v = hop(d, s);
            let l = hop(d, v);
            can_jump(h, false, bit(v), l) == (could_jump(occ, h.enemy, 0, l) || could_jump(occ, h.enemy, 1, l)
                || could_jump(occ, h.enemy, 2, l) || could_jump(occ, h.enemy, 3, l))
        }),
{
    hide(could_jump);
    hide(victim);
    no_update_needed_for(h, occ, s, d, 0);
    no_update_needed_for(h, occ, s, d, 1);
    no_update_needed_for(h, occ, s, d, 2);
    no_update_needed_for(h, occ, s, d, 3);
}

// ---- More jumps than enemies change nothing ----

pub proof fn enough(h: Hunt, n: nat, king: bool, taken: u32, s: int, e: End)
    requires
        0 <= s < 32,
        n >= left(h.enemy, taken),
    ensures
        ends(h, n, king, taken, s, e) == finishes(h, king, taken, s, e),
    decreases n, 1nat,
{
    hide(step);
    hide(exposed);
    hide(slides);
    hide(victim);
    let k = left(h.enemy, taken);
    assert forall|d: int| 0 <= d < 4 && #[trigger] victim(h, king, taken, s, d) is Some implies ends_after(
        h, n, king, taken, d, victim(h, king, taken, s, d)->0, e)
        == ends_after(h, k, king, taken, d, victim(h, king, taken, s, d)->0, e) by {
        victim_facts(h, king, taken, s, d);
        enough_after(h, n, king, taken, d, victim(h, king, taken, s, d)->0, e);
    }
}

proof fn enough_after(h: Hunt, n: nat, king: bool, taken: u32, d: int, v: int, e: End)
    requires
        n >= left(h.enemy, taken),
        left(h.enemy, taken) == left(h.enemy, taken | bit(v)) + 1,
    ensures
        ends_after(h, n, king, taken, d, v, e) == ends_after(h, left(h.enemy, taken), king, taken, d, v, e),
    decreases n, 0nat,
{
    hide(may_land);
    let k = left(h.enemy, taken);
    assert forall|t: int| 0 <= t < 32 && #[trigger] may_land(h, king, taken, d, v, t) implies ends(
        h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e)
        == ends(h, (k - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e) by {
        enough(h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e);
    }
}

proof fn count_at_most(m: u32, k: nat)
    ensures
        count(m, k) <= k,
    decreases k,
{
    if k > 0 {
        count_at_most(m, (k - 1) as nat);
    }
}

/// The rules allow 32 jumps, more than there can be.
pub proof fn captures_are(b: Pieces, white: bool, a: Act)
    ensures
        captures(b, white, a) == (0 <= a.from < 32 && contains(own(b, white), a.from) && finishes(
            hunt(b, white, a.from), contains(b.kings, a.from), 0, a.from, a.end)),
{
    if 0 <= a.from < 32 {
        let h = hunt(b, white, a.from);
        count_at_most(h.enemy & !0u32, 32);
        enough(h, 32, contains(b.kings, a.from), 0, a.from, a.end);
    }
}

// ---- Sets of 128 bits ----

pub open spec fn contains128(m: u128, i: int) -> bool {
    (m >> (i as u128)) & 1 == 1
}

pub proof fn without_first_128(m: u128)
    requires
        m != 0,
    ensures
        u128_trailing_zeros(m) < 128,
        contains128(m, u128_trailing_zeros(m) as int),
        m & (m - 1) as u128 <= m - 1,
        forall|s: int| 0 <= s < 128 ==> #[trigger] contains128(m & (m - 1) as u128, s) == (contains128(m, s) && s != u128_trailing_zeros(m)),
{
    axiom_u128_trailing_zeros(m);
    let i = u128_trailing_zeros(m) as u128;
    let n = (m - 1) as u128;
    assert(m & n <= n) by (bit_vector);
    assert forall|s: int| 0 <= s < 128 implies #[trigger] contains128(m & n, s) == (contains128(m, s) && s != u128_trailing_zeros(m)) by {
        let j = s as u128;
        assert(((m & n) >> j) & 1 == 1 <==> (m >> j) & 1 == 1 && i != j) by (bit_vector)
            requires
                n == sub(m, 1),
                m != 0,
                (m >> i) & 1 == 1,
                m << sub(128, i) == 0,
                i < 128,
                j < 128,
        ;
    }
}

pub proof fn zero_contains_128(m: u128)
    ensures
        m == 0 ==> forall|s: int| 0 <= s < 128 ==> !#[trigger] contains128(m, s),
{
    if m == 0 {
        assert forall|s: int| 0 <= s < 128 implies !#[trigger] contains128(m, s) by {
            let j = s as u128;
            assert((0u128 >> j) & 1 != 1) by (bit_vector);
        }
    }
}

/// Four sets one after the other.
pub proof fn four_in_one(a: u32, b: u32, c: u32, d: u32, m: u128)
    requires
        m == (((0u128 << 32u32 | d as u128) << 32u32 | c as u128) << 32u32 | b as u128) << 32u32 | a as u128,
    ensures
        forall|s: int|
            #![trigger contains(a, s)]
            #![trigger contains(b, s)]
            #![trigger contains(c, s)]
            #![trigger contains(d, s)]
            0 <= s < 32 ==> {
                &&& contains(a, s) == contains128(m, s)
                &&& contains(b, s) == contains128(m, 32 + s)
                &&& contains(c, s) == contains128(m, 64 + s)
                &&& contains(d, s) == contains128(m, 96 + s)
            },
{
    assert forall|s: int|
        #![trigger contains(a, s)]
        #![trigger contains(b, s)]
        #![trigger contains(c, s)]
        #![trigger contains(d, s)]
        0 <= s < 32 implies contains(a, s) == contains128(m, s) && contains(b, s) == contains128(m, 32 + s)
        && contains(c, s) == contains128(m, 64 + s) && contains(d, s) == contains128(m, 96 + s) by {
        let i = s as u32;
        let j = s as u128;
        assert(((a >> i) & 1 == 1 <==> (m >> j) & 1 == 1) && ((b >> i) & 1 == 1 <==> (m >> add(32, j)) & 1 == 1)
            && ((c >> i) & 1 == 1 <==> (m >> add(64, j)) & 1 == 1) && ((d >> i) & 1 == 1 <==> (m >> add(96, j)) & 1 == 1)) by (bit_vector)
            requires
                m == (((0u128 << 32u32 | d as u128) << 32u32 | c as u128) << 32u32 | b as u128) << 32u32 | a as u128,
                i < 32,
                j == i as u128,
        ;
    }
}

} // verus!
