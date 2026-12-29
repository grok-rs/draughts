use crate::bitboard::{RAY, neighbour};
use crate::lemmas::*;
use crate::rules::*;
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
#[repr(C, align(8))]
pub struct LineEntry {
    pub reach: u32,
    pub targets: u32,
}

//@{
pub open spec fn entry_is_right(e: LineEntry, sq: int, line: int, occ: u32) -> bool {
    &&& forall|t: int| 0 <= t < 32 ==> #[trigger] contains(e.reach, t)
        == (slides(occ, line, sq, t) || slides(occ, line + 2, sq, t))
    &&& forall|v: int| 0 <= v < 32 ==> #[trigger] contains(e.targets, v)
        == (exposed(occ, line, sq) == Some(v) || exposed(occ, line + 2, sq) == Some(v))
}

//@}
const fn entry(sq: u32, line: usize, occ: u32) -> /*@*/(e: /*@*/LineEntry/*@*/)/*@*/
    //@{
    requires
        sq < 32,
        line < 2,
    ensures
        entry_is_right(e, sq as int, line as int, occ),
    //@}
{
    //@{
    hide(step);
    broadcast use sets;
    let ghost s = sq as int;
    proof {
        squares_one_by_one(occ);
    }
    //@}
    let mut reach = 0;
    let mut targets = 0;
    let mut k = 0;
    while k < 2
        //@{
        invariant
            k <= 2,
            sq < 32,
            line < 2,
            s == sq,
            tested(occ),
            forall|t: int| 0 <= t < 32 ==> #[trigger] contains(reach, t) == (k > 0 && slides(occ, line as int, s, t) || k > 1 && slides(
                occ, line + 2, s, t)),
            forall|v: int| 0 <= v < 32 ==> #[trigger] contains(targets, v) == (k > 0 && exposed(occ, line as int, s) == Some(v) || k > 1
                && exposed(occ, line + 2, s) == Some(v)),
        decreases 2 - k,
        //@}
    {
        let dir = line + 2 * k;
        let mut t = neighbour(sq, dir);
        //@{
        broadcast use sets;
        let ghost reach0 = reach;
        let ghost d = dir as int;
        //@}
        while t < 32 && occ & (1 << t) == 0
            //@{
            invariant
                dir < 4,
                d == dir,
                s == sq,
                sq < 32,
                t <= 32,
                tested(occ),
                forall|x: int| 0 <= x < 32 ==> #[trigger] contains(reach, x) == (contains(reach0, x) || slides(occ, d, s, x) && !(t < 32
                    && !contains(occ, t as int) && (x == t || slides(occ, d, t as int, x)))),
                t < 32 && !contains(occ, t as int) ==> slides(occ, d, s, t as int) && forall|x: int| slides(occ, d, t as int, x)
                    ==> slides(occ, d, s, x),
                exposed(occ, d, s) == if t == 32 { None } else { exposed_from(occ, d, t as int) },
            ensures
                t < 32 ==> contains(occ, t as int),
            decreases if t < 32 { 1 + room(d, t as int) } else { 0 },
            //@}
        {
            //@{
            broadcast use sets;
            proof {
                step_fine(d, t as int);
                assert(1u32 << t == bit(t as int));
                if slides(occ, d, t as int, t as int) {
                    slides_facts(occ, d, t as int, t as int);
                    beyond_climbs(d, t as int, t as int);
                }
            }
            let ghost (t0, reach1) = (t as int, reach);
            //@}
            reach |= 1 << t;
            t = neighbour(t, dir);
            //@{
            proof {
                assert forall|x: int| 0 <= x < 32 implies #[trigger] contains(reach, x) == (contains(reach0, x) || slides(occ, d, s, x)
                    && !(t < 32 && !contains(occ, t as int) && (x == t || slides(occ, d, t as int, x)))) by {
                    assert(contains(reach, x) == (contains(reach1, x) || x == t0));
                    assert(slides(occ, d, t0, x) == (t < 32 && !contains(occ, t as int) && (x == t || slides(occ, d, t as int, x))));
                }
            }
            //@}
        }
        if t < 32 {
            let behind = neighbour(t, dir);
            if behind < 32 && occ & (1 << behind) == 0 {
                targets |= 1 << t;
            }
        }
        //@{
        assert(forall|v: int| 0 <= v < 32 && exposed(occ, d, s) == Some(v) ==> t == v);
        assert(1u32 << t == bit(t as int) || t == 32);
        //@}
        k += 1;
    }
    LineEntry { reach, targets }
}

//@{
/// `exposed` from the first square on.
pub open spec fn exposed_from(occ: u32, d: int, t: int) -> Option<int> {
    if !contains(occ, t) {
        exposed(occ, d, t)
    } else {
        match step(d, t) {
            Some(l) => if !contains(occ, l) { Some(t) } else { None },
            None => None,
        }
    }
}

/// How the engine looks at a single square.
pub open spec fn tested(m: u32) -> bool {
    forall|t: u32| t < 32 ==> (m & #[trigger] (1u32 << t) == 0) == !contains(m, t as int)
}

pub proof fn squares_one_by_one(m: u32)
    ensures
        tested(m),
{
    assert forall|t: u32| t < 32 implies (m & #[trigger] (1u32 << t) == 0) == !contains(m, t as int) by {
        assert((m & (1u32 << t) == 0) == ((m >> t) & 1 != 1)) by (bit_vector)
            requires
                t < 32,
        ;
    }
}
//@}

#[derive(Clone, Copy)]
struct Line {
    mask: u32,
    offset: u32,
    magic: u32,
    /// 32 minus the number of squares in `mask`.
    shift: u32,
}

//@{
/// Which of the two ways of indexing is built in. The proof holds for both.
uninterp spec fn uses_pext() -> bool;

#[verifier::external_body]
exec//@}
const USE_PEXT: bool/*@*/
    ensures
        USE_PEXT == uses_pext(),
{/*@*//*+ = */cfg!(all(target_arch = "x86_64", target_feature = "bmi2", not(slow_pext)))/*+;*//*@*/}/*@*/

/// Multipliers by `[square * 2 + line]`, found by random search.
#[rustfmt::skip]
const MAGICS: [u32; 64] = [
    0x01820504, 0x0300400D, 0x08812888, 0x08801015, 0x27310090, 0x14400023, 0x00000000, 0x02010805,
    0x00001114, 0x12401005, 0x00089241, 0x08202090, 0x00430411, 0x01401401, 0x80B18208, 0x02400000,
    0x08C29008, 0x01040800, 0x94400411, 0x46803000, 0x03058209, 0x00110200, 0x50406020, 0x22300320,
    0x11008221, 0x03848002, 0x40840405, 0x05088000, 0x800A0610, 0x40144000, 0x40201884, 0x40020820,
    0x01010082, 0x00003100, 0x62844241, 0x00148886, 0x81090190, 0x40404400, 0x18228020, 0x22042000,
    0x20210841, 0x41000402, 0xA0B20120, 0x10A00E40, 0x8988000A, 0x000000B0, 0x22021002, 0x80100230,
    0x02410403, 0x22081050, 0x60501084, 0x48040082, 0x08209010, 0x00911110, 0x19404460, 0x00002020,
    0x00000000, 0x31000101, 0x08C40140, 0x21004101, 0x04042860, 0x41004009, 0x03010880, 0x0200C282,
];

//@{
// ---- Numbering the subsets of a set ----

pub assume_specification[ u32::isolate_lowest_one ](x: u32) -> (r: u32)
    ensures
        x != 0 ==> r == lowest(x),
;

pub open spec fn lowest(m: u32) -> u32 {
    m & !((m - 1) as u32)
}

pub open spec fn others(m: u32) -> u32 {
    m & (m - 1) as u32
}

/// How many squares a set has.
pub open spec fn size(m: u32) -> nat
    decreases m,
    when true
    via others_are_less
{
    if m == 0 { 0 } else { 1 + size(others(m)) }
}

#[via_fn]
pub proof fn others_are_less(m: u32) {
    lowest_facts(m);
}

proof fn lowest_facts(m: u32)
    ensures
        m != 0 ==> {
            &&& others(m) < m
            &&& m ^ lowest(m) == others(m)
            &&& lowest(m) != 0
            &&& forall|x: u32| #![auto] x & m == x & others(m) | x & lowest(m)
            &&& forall|x: u32| #![auto] x & lowest(m) == 0 || x & lowest(m) == lowest(m)
        },
{
    if m != 0 {
        let n = (m - 1) as u32;
        assert(m & n < m && m ^ (m & !n) == m & n && m & !n != 0) by (bit_vector)
            requires
                n == sub(m, 1),
                m != 0,
        ;
        assert forall|x: u32| #![auto] x & m == x & others(m) | x & lowest(m) by {
            assert(x & m == x & (m & n) | x & (m & !n)) by (bit_vector);
        }
        assert forall|x: u32| #![auto] x & lowest(m) == 0 || x & lowest(m) == lowest(m) by {
            assert(x & (m & !n) == 0 || x & (m & !n) == m & !n) by (bit_vector)
                requires
                    n == sub(m, 1),
                    m != 0,
            ;
        }
    }
}

/// The bits of `occ` in `mask`, moved together (pext).
pub open spec fn pulled(occ: u32, mask: u32) -> u32
    decreases mask,
    when true
    via pulled_ends
{
    if mask == 0 { 0 } else { (if occ & lowest(mask) != 0 { 1u32 } else { 0 }) | pulled(occ, others(mask)) << 1 }
}

#[via_fn]
pub proof fn pulled_ends(occ: u32, mask: u32) {
    lowest_facts(mask);
}

/// And back (pdep).
pub open spec fn put(v: u32, mask: u32) -> u32
    decreases mask,
    when true
    via put_ends
{
    if mask == 0 { 0 } else { (if v & 1 != 0 { lowest(mask) } else { 0 }) | put(v >> 1, others(mask)) }
}

#[via_fn]
pub proof fn put_ends(v: u32, mask: u32) {
    lowest_facts(mask);
}

proof fn pulled_and_put(occ: u32, mask: u32)
    requires
        size(mask) < 32,
    ensures
        put(pulled(occ, mask), mask) == occ & mask,
        pulled(occ, mask) < 1u32 << (size(mask) as u32),
    decreases mask,
{
    if mask == 0 {
        assert(occ & 0 == 0 && 1u32 << 0u32 == 1) by (bit_vector);
    } else {
        lowest_facts(mask);
        let rest = others(mask);
        pulled_and_put(occ, rest);
        let (k, p) = (size(rest) as u32, pulled(occ, rest));
        let b = if occ & lowest(mask) != 0 { 1u32 } else { 0 };
        let v = b | p << 1;
        assert(v & 1 == b && v >> 1 == p && v < 1u32 << add(k, 1)) by (bit_vector)
            requires
                v == b | p << 1,
                b == 0 || b == 1,
                p < 1u32 << k,
                k < 31,
        ;
        assert(put(v, mask) == (if v & 1 != 0 { lowest(mask) } else { 0 }) | put(v >> 1, rest));
        let (x, y) = (occ & lowest(mask), occ & rest);
        assert(x | y == y | x && 0u32 | y == y) by (bit_vector);
        assert(occ & mask == occ & others(mask) | occ & lowest(mask));
    }
}

//@}
impl Line {
    /// Number of an occupancy among those of this line.
    #[inline(always)]
    fn index(&self, occ: u32) -> /*@*/(r: /*@*/usize/*@*/)/*@*/
        //@{
        requires
            size(self.mask) < 32,
        ensures
            r == number_in(*self, occ),
        //@}
    {
        if USE_PEXT { extract(occ, self.mask) as usize } else { self.magic_index(occ) }
    }

    #[inline(always)]
    const fn magic_index(&self, occ: u32) -> /*@*/(r: /*@*/usize/*@*/)/*@*/
        //@{
        ensures
            r == magic_number(occ, self.mask, self.magic, self.shift),
        //@}
    {
        // A line without other squares has shift 32, which wraps to 0, and
        // the product 0.
        (occ & self.mask).wrapping_mul(self.magic).wrapping_shr(self.shift) as usize
    }
}

//@{
spec fn magic_number(occ: u32, mask: u32, magic: u32, shift: u32) -> u32 {
    (((occ & mask) as nat * magic as nat) % 0x1_0000_0000) as u32 >> (shift % 32)
}

/// What `index` calculates.
spec fn number_in(l: Line, occ: u32) -> u32 {
    if uses_pext() { pulled(occ, l.mask) } else { magic_number(occ, l.mask, l.magic, l.shift) }
}
//@}

const ENTRIES: usize = 2562;

struct Tables {
    /// Indexed by `[square * 2 + line]`.
    lines: [Line; 64],
    entries: [LineEntry; ENTRIES],
}

/// Deposits the low bits of `v` into the positions of `mask` (software pdep).
pub const fn deposit(v: u32, mask: u32) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
    //@{
    requires
        size(mask) < 32,
    ensures
        r == put(v, mask),
    //@}
{
    let mut rest = mask;
    let mut out = 0;
    let mut i = 0;
    //@{
    proof {
        let p = put(v, mask);
        assert(v >> 0 == v && 0u32 | p == p) by (bit_vector);
    }
    //@}
    while rest != 0
        //@{
        invariant
            0 <= i,
            i + size(rest) == size(mask),
            size(mask) < 32,
            out | put(v >> (i as u32), rest) == put(v, mask),
        decreases rest,
        //@}
    {
        //@{
        let ghost (rest0, out0) = (rest, out);
        proof {
            lowest_facts(rest);
            assert(size(rest) == 1 + size(others(rest)));
        }
        //@}
        let low = rest.isolate_lowest_one();
        if (v >> i) & 1 != 0 {
            out |= low;
        }
        rest ^= low;
        //@{
        proof {
            let n = i as u32;
            assert((v >> n) >> 1 == v >> add(n, 1)) by (bit_vector)
                requires
                    n < 32,
            ;
            let q = put(v >> add(n, 1), rest);
            assert(out0 | (low | q) == (out0 | low) | q && out0 | (0 | q) == out0 | q) by (bit_vector);
        }
        //@}
        i += 1;
    }
    //@{
    proof {
        assert(out | 0 == out) by (bit_vector);
    }
    //@}
    out
}

/// Gathers the bits of `occ` selected by `mask` into the low bits (pext).
#[inline(always)]
pub fn extract(occ: u32, mask: u32) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
    //@{
    requires
        size(mask) < 32,
    ensures
        r == pulled(occ, mask),
    //@}
{
    /*+cfg_select! {
        all(target_arch = "x86_64", target_feature = "bmi2") => {
            // SAFETY: BMI2 is statically enabled for this build.
            unsafe { core::arch::x86_64::_pext_u32(occ, mask) }
        }
        _ => {*/
            let mut rest = mask;
            let mut out = 0;
            let mut i = 0;
            //@{
            proof {
                let p = pulled(occ, mask);
                assert(0u32 | p << 0 == p) by (bit_vector);
            }
            //@}
            while rest != 0
                //@{
                invariant
                    0 <= i,
                    i + size(rest) == size(mask),
                    size(mask) < 32,
                    out | pulled(occ, rest) << (i as u32) == pulled(occ, mask),
                decreases rest,
                //@}
            {
                //@{
                let ghost (rest0, out0) = (rest, out);
                proof {
                    lowest_facts(rest);
                    assert(size(rest) == 1 + size(others(rest)));
                }
                //@}
                let low = rest.isolate_lowest_one();
                out |= ((occ & low != 0) as u32) << i;
                rest ^= low;
                //@{
                proof {
                    let n = i as u32;
                    let b = if occ & low != 0 { 1u32 } else { 0 };
                    let q = pulled(occ, rest);
                    assert(out0 | (b | q << 1) << n == (out0 | b << n) | q << add(n, 1)) by (bit_vector)
                        requires
                            n < 32,
                    ;
                }
                //@}
                i += 1;
            }
            //@{
            proof {
                let n = i as u32;
                assert(out | 0u32 << n == out) by (bit_vector);
            }
            //@}
            out
    /*+    }
    }*/
}

//@{
// ---- The layout of the table ----

/// The squares beyond `s`, as a set; `n` bounds the number of steps.
spec fn ray(d: int, s: int, n: nat) -> u32
    decreases n,
{
    if n == 0 {
        0
    } else {
        match step(d, s) {
            Some(t) => bit(t) | ray(d, t, (n - 1) as nat),
            None => 0,
        }
    }
}

proof fn ray_is(d: int, s: int, n: nat)
    requires
        0 <= d < 4,
        0 <= s < 32,
        n >= room(d, s),
    ensures
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(ray(d, s, n), t) == beyond(d, s, t),
    decreases n,
{
    broadcast use sets;

    step_fine(d, s);
    if step(d, s) is Some {
        let u = step(d, s)->0;
        let rest = ray(d, u, (n - 1) as nat);
        ray_is(d, u, (n - 1) as nat);
        assert(ray(d, s, n) == bit(u) | rest);
        assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(ray(d, s, n), t) == beyond(d, s, t) by {
            or_contains(bit(u), rest, t);
            bit_contains(u, t);
            assert(contains(rest, t) == beyond(d, u, t));
        }
    } else {
        assert(ray(d, s, n) == 0);
    }
}

/// Line `i` is the diagonal `i % 2` of the square `i / 2`.
spec fn mask_of(i: int) -> u32 {
    ray(i % 2, i / 2, 7) | ray(i % 2 + 2, i / 2, 7)
}

spec fn shift_of(i: int) -> u32 {
    (32 - size(mask_of(i))) as u32
}

/// Entries for line `i`, one for each subset of its squares.
spec fn room_of(i: int) -> u32 {
    1u32 << (size(mask_of(i)) as u32)
}

spec fn start_of(i: nat) -> nat
    decreases i,
{
    if i == 0 { 0 } else { start_of((i - 1) as nat) + room_of(i - 1) as nat }
}

/// The place of subset `v` in its line.
spec fn slot(i: int, v: u32) -> u32 {
    if uses_pext() { v } else { magic_number(put(v, mask_of(i)), mask_of(i), MAGICS[i], shift_of(i)) }
}

/// The multiplication sends the subsets from `v` on to distinct places that are not in `seen`.
spec fn no_collisions(mask: u32, magic: u32, shift: u32, room: u32, v: u32, seen: u128) -> bool
    decreases room - v,
{
    v >= room || ({
        let s = magic_number(put(v, mask), mask, magic, shift);
        s < room && s < 128 && (seen >> (s as u128)) & 1 == 0 && no_collisions(mask, magic, shift, room, (v + 1) as u32, seen | 1u128 << (
        s as u128))
    })
}

spec fn lines_are_good(i: nat) -> bool
    decreases i,
{
    i == 0 || ({
        let m = mask_of(i - 1);
        &&& size(m) <= 7
        &&& size(m) == vstd::bits::nat_count_ones(m as nat)
        &&& no_collisions(m, MAGICS[i - 1], (32 - size(m)) as u32, 1u32 << (size(m) as u32), 0, 0)
    }) && lines_are_good((i - 1) as nat)
}

proof fn lines_are_good_at(i: nat, j: int)
    requires
        lines_are_good(i),
        0 <= j < i,
    ensures
        size(mask_of(j)) <= 7,
        size(mask_of(j)) == vstd::bits::nat_count_ones(mask_of(j) as nat),
        no_collisions(mask_of(j), MAGICS[j], shift_of(j), room_of(j), 0, 0),
    decreases i,
{
    if j < i - 1 {
        lines_are_good_at((i - 1) as nat, j);
    }
}

proof fn distinct(mask: u32, magic: u32, shift: u32, room: u32, v: u32, seen: u128)
    requires
        no_collisions(mask, magic, shift, room, v, seen),
    ensures
        forall|w: u32| v <= w < room ==> {
            let s = #[trigger] magic_number(put(w, mask), mask, magic, shift);
            s < room && s < 128 && (seen >> (s as u128)) & 1 == 0
        },
        forall|w: u32, x: u32| v <= w < x < room ==> #[trigger] magic_number(put(w, mask), mask, magic, shift) != #[trigger] magic_number(
            put(x, mask), mask, magic, shift),
    decreases room - v,
{
    if v < room {
        let s = magic_number(put(v, mask), mask, magic, shift);
        let after = seen | 1u128 << (s as u128);
        distinct(mask, magic, shift, room, (v + 1) as u32, after);
        assert forall|w: u32| v < w < room implies {
            let x = #[trigger] magic_number(put(w, mask), mask, magic, shift);
            x < room && x < 128 && (seen >> (x as u128)) & 1 == 0 && x != s
        } by {
            let x = magic_number(put(w, mask), mask, magic, shift);
            assert((after >> (x as u128)) & 1 == 0);
            let (i, j) = (x as u128, s as u128);
            assert((seen >> i) & 1 == 0 && i != j) by (bit_vector)
                requires
                    ((seen | 1u128 << j) >> i) & 1 == 0,
                    i < 128,
                    j < 128,
            ;
        }
    }
}

/// Every line has its part of the table, and every subset of its squares a place of its own there.
proof fn line_facts(i: int)
    requires
        0 <= i < 64,
    ensures
        size(mask_of(i)) <= 7,
        size(mask_of(i)) == vstd::bits::nat_count_ones(mask_of(i) as nat),
        forall|v: u32| v < room_of(i) ==> #[trigger] slot(i, v) < room_of(i),
        forall|v: u32, w: u32| v < room_of(i) && w < room_of(i) && v != w ==> #[trigger] slot(i, v) != #[trigger] slot(i, w),
        start_of(i as nat) + room_of(i) == start_of((i + 1) as nat),
        start_of((i + 1) as nat) <= ENTRIES,
{
    assert(lines_are_good(64)) by (compute_only);
    lines_are_good_at(64, i);
    distinct(mask_of(i), MAGICS[i], shift_of(i), room_of(i), 0, 0);
    starts_grow((i + 1) as nat, 64);
    assert(start_of(64) == 2562) by (compute_only);
}

proof fn starts_grow(i: nat, j: nat)
    requires
        i <= j,
    ensures
        start_of(i) <= start_of(j),
    decreases j,
{
    if i < j {
        starts_grow(i, (j - 1) as nat);
    }
}

spec fn line_is_right(l: Line, i: int) -> bool {
    l == (Line { mask: mask_of(i), offset: start_of(i as nat) as u32, magic: MAGICS[i], shift: shift_of(i) })
}

/// The entries for the first `n` subsets of line `i`.
spec fn part_is_right(entries: [LineEntry; ENTRIES], i: int, n: u32) -> bool {
    forall|v: u32| v < n ==> entry_is_right(entries[start_of(i as nat) + #[trigger] slot(i, v)], i / 2, i % 2, put(v, mask_of(i)))
}

/// The tables are done up to line `n`.
spec fn tables_are_right(t: Tables, n: int) -> bool {
    &&& forall|i: int| 0 <= i < n ==> line_is_right(#[trigger] t.lines[i], i)
    &&& forall|i: int|
        #![trigger t.lines[i]]
        #![trigger part_is_right(t.entries, i, room_of(i))]
        0 <= i < n ==> part_is_right(t.entries, i, room_of(i))
}

/// Writing into the part of line `i` leaves the others alone.
proof fn parts_are_apart(old: [LineEntry; ENTRIES], new: [LineEntry; ENTRIES], i: int, at: int)
    requires
        0 <= i < 64,
        start_of(i as nat) <= at,
        forall|j: int| 0 <= j < ENTRIES && j != at ==> #[trigger] new[j] == old[j],
        forall|k: int| 0 <= k < i ==> #[trigger] part_is_right(old, k, room_of(k)),
    ensures
        forall|k: int| 0 <= k < i ==> #[trigger] part_is_right(new, k, room_of(k)),
{
    assert forall|k: int| 0 <= k < i implies #[trigger] part_is_right(new, k, room_of(k)) by {
        line_facts(k);
        starts_grow((k + 1) as nat, i as nat);
        assert(part_is_right(old, k, room_of(k)));
    }
}

/// An entry depends on nothing but the squares of its line.
proof fn only_its_line(e: LineEntry, i: int, occ: u32)
    requires
        0 <= i < 64,
        entry_is_right(e, i / 2, i % 2, occ & mask_of(i)),
    ensures
        entry_is_right(e, i / 2, i % 2, occ),
{
    hide(step);
    broadcast use sets;

    let (s, d) = (i / 2, i % 2);
    ray_is(d, s, 7);
    ray_is(d + 2, s, 7);
    let m = mask_of(i);
    assert forall|t: int| #[trigger] beyond(d, s, t) implies contains(occ & m, t) == contains(occ, t) by {
        beyond_climbs(d, s, t);
        assert(contains(m, t) == (contains(ray(d, s, 7), t) || contains(ray(d + 2, s, 7), t)));
    }
    assert forall|t: int| #[trigger] beyond(d + 2, s, t) implies contains(occ & m, t) == contains(occ, t) by {
        beyond_climbs(d + 2, s, t);
        assert(contains(m, t) == (contains(ray(d, s, 7), t) || contains(ray(d + 2, s, 7), t)));
    }
    crate::legal::only_ahead(occ & mask_of(i), occ, d, s);
    crate::legal::only_ahead(occ & mask_of(i), occ, d + 2, s);
}

//@}
const fn build() -> /*@*/(r: /*@*/Tables/*@*/)/*@*/
    //@{
    ensures
        tables_are_right(r, 64),
    //@}
{
    //@{
    hide(entry_is_right);
    hide(mask_of);
    hide(put);
    hide(size);
    hide(magic_number);
    hide(start_of);
    hide(beyond);
    proof {
        assert(start_of(0) == 0) by {
            reveal(start_of);
        }
    }
    //@}
    let mut t = Tables {
        lines: [Line { mask: 0, offset: 0, magic: 0, shift: 0 }; 64],
        entries: [LineEntry { reach: 0, targets: 0 }; ENTRIES],
    };
    let mut next = 0usize;
    let mut sq = 0;
    while sq < 32
        //@{
        invariant
            sq <= 32,
            next == start_of((2 * sq) as nat),
            tables_are_right(t, 2 * sq),
        decreases 32 - sq,
        //@}
    {
        let mut line = 0;
        while line < 2
            //@{
            invariant
                sq < 32,
                line <= 2,
                next == start_of((2 * sq + line) as nat),
                tables_are_right(t, 2 * sq + line),
            decreases 2 - line,
            //@}
        {
            let mask = RAY[line][sq] | RAY[line + 2][sq];
            //@{
            let ghost i = 2 * sq + line;
            proof {
                broadcast use sets;
                assert(i / 2 == sq && i % 2 == line);
                line_facts(i);
                ray_is(line as int, sq as int, 7);
                ray_is(line + 2, sq as int, 7);
                assert(mask_of(i) == ray(line as int, sq as int, 7) | ray(line + 2, sq as int, 7)) by {
                    reveal(mask_of);
                }
                assert forall|x: int| 0 <= x < 32 implies #[trigger] contains(mask, x) == contains(mask_of(i), x) by {
                    or_contains(ray(line as int, sq as int, 7), ray(line + 2, sq as int, 7), x);
                }
                same_set(mask, mask_of(i));
            }
            //@}
            let bits = mask.count_ones();
            let l = Line { mask, offset: next as u32, magic: MAGICS[sq * 2 + line], shift: 32 - bits };
            t.lines[sq * 2 + line] = l;
            let size = 1u32 << bits;
            let mut v = 0;
            while v < size
                //@{
                invariant
                    sq < 32,
                    line < 2,
                    i == 2 * sq + line,
                    i / 2 == sq && i % 2 == line,
                    v <= size,
                    size == room_of(i),
                    mask == mask_of(i),
                    line_is_right(l, i),
                    next == start_of(i as nat),
                    forall|j: int| 0 <= j <= i ==> line_is_right(#[trigger] t.lines[j], j),
                    forall|j: int| 0 <= j < i ==> #[trigger] part_is_right(t.entries, j, room_of(j)),
                    part_is_right(t.entries, i, v),
                decreases size - v,
                //@}
            {
                //@{
                let ghost before = t.entries;
                proof {
                    line_facts(i);
                }
                //@}
                let occ = deposit(v, mask);
                let index = if USE_PEXT { v as usize } else { l.magic_index(occ) };
                //@{
                assert(index == slot(i, v));
                //@}
                t.entries[next + index] = entry(sq as u32, line, occ);
                //@{
                proof {
                    parts_are_apart(before, t.entries, i, next + index);
                    assert forall|w: u32| w < v + 1 implies entry_is_right(t.entries[start_of(i as nat) + #[trigger] slot(i, w)], i / 2,
                        i % 2, put(w, mask_of(i))) by {
                        if w != v {
                            assert(slot(i, w) != slot(i, v));
                        }
                    }
                }
                //@}
                v += 1;
            }
            next += size as usize;
            line += 1;
        }
        sq += 1;
    }
    //@{
    proof {
        assert(start_of(64) == 2562) by (compute_only);
    }
    //@}
    assert!(next == ENTRIES);
    t
}

/*@*/exec /*@*/static TABLES: Tables/*@*/
    ensures
        tables_are_right(TABLES, 64),
{/*@*//*+ = */build()/*+;*//*@*/}/*@*/

/// The entry of `sq` along `line` (0: up-left/down-right, 1: up-right/
/// down-left) for an occupancy. The occupancy of `sq` itself is ignored.
#[inline(always)]
pub fn line_entry(sq: u32, line: usize, occ: u32) -> /*@*/(e: /*@*/LineEntry/*@*/)/*@*/
    //@{
    requires
        sq < 32,
        line < 2,
    ensures
        entry_is_right(e, sq as int, line as int, occ),
    //@}
{
    //@{
    let ghost i = 2 * sq + line;
    proof {
        let x = sq as usize;
        assert(x & 31 == x && line & 1 == line) by (bit_vector)
            requires
                x < 32,
                line < 2,
        ;
        assert(i / 2 == sq && i % 2 == line);
        line_facts(i);
        pulled_and_put(occ, mask_of(i));
        let v = pulled(occ, mask_of(i));
        let m = mask_of(i);
        assert((occ & m) & m == occ & m) by (bit_vector);
        assert(v < room_of(i) && slot(i, v) < room_of(i));
        assert forall|e: LineEntry| entry_is_right(e, i / 2, i % 2, occ & mask_of(i)) implies #[trigger] entry_is_right(
            e, sq as int, line as int, occ) by {
            only_its_line(e, i, occ);
        }
    }
    //@}
    let l = &TABLES.lines[(sq as usize & 31) * 2 + (line & 1)];
    //@{
    assert(line_is_right(*l, i));
    assert(number_in(*l, occ) == slot(i, pulled(occ, mask_of(i))));
    //@}
    // SAFETY: whatever `occ` is, its index is below the number of entries that
    // `build` laid out for this line from `offset` on. Checking or masking it
    // costs 2% where the index is a product.
    unsafe { *TABLES.entries.get_unchecked(l.offset as usize + l.index(occ)) }
}

} // verus!
