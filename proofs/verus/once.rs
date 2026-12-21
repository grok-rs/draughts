//! Why no capture is listed twice: two different series of fewer than four jumps never end alike. `Sequence::emit` looks
//! for a double only from four captured pieces on.
//!
//! A square lies on a row and a column of diagonals, `file + rank` and `file - rank`. A jump stays on one of the two, and
//! the captured pieces stay on the board, so none is passed but the one that is taken. The rest is arithmetic.

use crate::bitboard::*;
use crate::captures::*;
use crate::first_jumps::*;
use crate::legal::*;
use crate::lemmas::*;
use crate::rules::*;
use crate::starts::*;
use vstd::prelude::*;
use vstd::std_specs::bits::*;

verus! {

pub struct Point {
    pub p: int,
    pub q: int,
}

pub open spec fn point(s: int) -> Point {
    Point { p: file(s) + rank(s), q: file(s) - rank(s) }
}

spec fn between(a: int, b: int, c: int) -> bool {
    a < b < c || a > b > c
}

/// A jump from `a` over `v` to `b`.
spec fn over(a: Point, v: Point, b: Point) -> bool {
    ||| a.p == v.p && b.p == v.p && between(a.q, v.q, b.q)
    ||| a.q == v.q && b.q == v.q && between(a.p, v.p, b.p)
}

/// The piece `o` is not on the way from `a` to `b`.
spec fn clear(a: Point, b: Point, o: Point) -> bool {
    &&& a.p == b.p && a.p == o.p ==> !(a.q <= o.q <= b.q || a.q >= o.q >= b.q)
    &&& a.q == b.q && a.q == o.q ==> !(a.p <= o.p <= b.p || a.p >= o.p >= b.p)
}

/// The same line and side of `v`.
spec fn same_side(v: Point, a: Point, b: Point) -> bool {
    ||| a.p == v.p && b.p == v.p && (v.q < a.q && v.q < b.q || v.q > a.q && v.q > b.q)
    ||| a.q == v.q && b.q == v.q && (v.p < a.p && v.p < b.p || v.p > a.p && v.p > b.p)
}

/// The piece `w` is not on the line of `s` through `o`.
spec fn aside(o: Point, s: Point, w: Point) -> bool {
    !(s.p == o.p && w.p == o.p) && !(s.q == o.q && w.q == o.q)
}

/// A jump that passes neither `x` nor `y`.
spec fn over2(a: Point, v: Point, b: Point, x: Point, y: Point) -> bool {
    over(a, v, b) && clear(a, b, x) && clear(a, b, y)
}

/// The same two pieces from `s` in a different order.
proof fn two_orders(s: Point, v: Point, w: Point, t: Point, u: Point, z: Point)
    requires
        v != w,
        over2(s, v, t, w, w),
        over2(t, w, z, v, v),
        over2(s, w, u, v, v),
        over2(u, v, z, w, w),
    ensures
        false,
{
}

/// Three pieces, beginning with different ones.
proof fn three_orders(s: Point, v: Point, w: Point, x: Point, t1: Point, t2: Point, z: Point, a: Point, b: Point, c: Point, u1: Point, u2: Point)
    requires
        v != w && w != x && v != x,
        over2(s, v, t1, w, x),
        over2(t1, w, t2, v, x),
        over2(t2, x, z, v, w),
        (a, b, c) == (w, v, x) || (a, b, c) == (w, x, v) || (a, b, c) == (x, v, w) || (a, b, c) == (x, w, v),
        over2(s, a, u1, b, c),
        over2(u1, b, u2, a, c),
        over2(u2, c, z, a, b),
    ensures
        false,
{
}

/// Having taken `o`, a king turns off its line at `s` or at `r`, and takes one more piece.
proof fn one_from_two(o: Point, s: Point, r: Point, v: Point, z: Point)
    requires
        s != r,
        same_side(o, s, r),
        over(s, v, z),
        over(r, v, z),
        aside(o, s, v),
    ensures
        false,
{
}

/// The same with two more pieces, in any order.
proof fn two_from_two(o: Point, s: Point, r: Point, v: Point, w: Point, t: Point, z: Point, a: Point, b: Point, u: Point)
    requires
        s != r,
        v != w,
        v != o,
        w != o,
        same_side(o, s, r),
        clear(s, r, v),
        clear(s, r, w),
        aside(o, s, v),
        aside(o, r, a),
        over2(s, v, t, w, o),
        over2(t, w, z, v, o),
        (a, b) == (v, w) || (a, b) == (w, v),
        over2(r, a, u, b, o),
        over2(u, b, z, a, o),
    ensures
        false,
{
}

// ---- Lines as arithmetic ----

spec fn dx(d: int) -> int {
    if d == 0 || d == 3 { -1 } else { 1 }
}

spec fn dy(d: int) -> int {
    if d == 0 || d == 1 { 1 } else { -1 }
}

/// `t` is `n` steps from `s`.
spec fn away(d: int, s: int, t: int, n: int) -> bool {
    file(t) == file(s) + n * dx(d) && rank(t) == rank(s) + n * dy(d)
}

spec fn steps_move(i: nat) -> bool
    decreases i,
{
    i == 0 || steps_move((i - 1) as nat) && match step((i - 1) % 4, (i - 1) / 4) {
        Some(t) => away((i - 1) % 4, (i - 1) / 4, t, 1),
        None => true,
    }
}

proof fn steps_move_at(i: nat, j: int)
    requires
        steps_move(i),
        0 <= j < i,
    ensures
        step(j % 4, j / 4) is Some ==> away(j % 4, j / 4, step(j % 4, j / 4)->0, 1),
    decreases i,
{
    if j < i - 1 {
        steps_move_at((i - 1) as nat, j);
    }
}

proof fn step_moves(d: int, s: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
    ensures
        step(d, s) is Some ==> away(d, s, step(d, s)->0, 1),
{
    assert(steps_move(128)) by (compute_only);
    steps_move_at(128, 4 * s + d);
    assert((4 * s + d) % 4 == d && (4 * s + d) / 4 == s) by (nonlinear_arith)
        requires
            0 <= d < 4,
    ;
}

proof fn one_square(s: int, t: int)
    requires
        0 <= s < 32,
        0 <= t < 32,
        file(s) == file(t),
        rank(s) == rank(t),
    ensures
        s == t,
{
    square_fine(s);
    square_fine(t);
}

/// No piece on the first `n - 1` squares from `s`.
spec fn empty_way(occ: u32, d: int, s: int, n: int) -> bool {
    forall|o: int, m: int| 0 <= o < 32 && #[trigger] contains(occ, o) && 1 <= m < n ==> !#[trigger] away(d, s, o, m)
}

proof fn one_step_more(occ: u32, d: int, s: int, u: int, n: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        0 <= u < 32,
        away(d, s, u, 1),
        !contains(occ, u),
        empty_way(occ, d, u, n),
    ensures
        empty_way(occ, d, s, n + 1),
{
    hide(file);
    hide(rank);
    assert forall|o: int, m: int| 0 <= o < 32 && #[trigger] contains(occ, o) && 1 <= m < n + 1 implies !#[trigger] away(d, s, o, m) by {
        if away(d, s, o, m) {
            assert(away(d, u, o, m - 1)) by {
                assert(m * dx(d) == (m - 1) * dx(d) + dx(d) && m * dy(d) == (m - 1) * dy(d) + dy(d)) by (nonlinear_arith);
            }
            if m == 1 {
                one_square(o, u);
            }
        }
    }
}

proof fn exposed_line(occ: u32, d: int, s: int) -> (n: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        exposed(occ, d, s) is Some,
    ensures
        n >= 1,
        away(d, s, exposed(occ, d, s)->0, n),
        empty_way(occ, d, s, n),
    decreases room(d, s),
{
    hide(file);
    hide(rank);
    hide(step);
    step_fine(d, s);
    step_moves(d, s);
    let u = step(d, s)->0;
    if contains(occ, u) {
        1
    } else {
        let n = exposed_line(occ, d, u);
        one_step_more(occ, d, s, u, n);
        assert((n + 1) * dx(d) == n * dx(d) + dx(d) && (n + 1) * dy(d) == n * dy(d) + dy(d)) by (nonlinear_arith);
        n + 1
    }
}

proof fn slides_line(occ: u32, d: int, s: int, t: int) -> (n: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        slides(occ, d, s, t),
    ensures
        n >= 1,
        away(d, s, t, n),
        empty_way(occ, d, s, n + 1),
    decreases room(d, s),
{
    hide(file);
    hide(rank);
    hide(step);
    step_fine(d, s);
    step_moves(d, s);
    let u = step(d, s)->0;
    if t == u {
        assert(empty_way(occ, d, u, 1));
        one_step_more(occ, d, s, u, 1);
        1
    } else {
        let n = slides_line(occ, d, u, t);
        one_step_more(occ, d, s, u, n + 1);
        assert((n + 1) * dx(d) == n * dx(d) + dx(d) && (n + 1) * dy(d) == n * dy(d) + dy(d)) by (nonlinear_arith);
        n + 1
    }
}

/// An empty way in the other notation.
proof fn way_is_clear(occ: u32, d: int, s: int, t: int, n: int, o: int)
    requires
        0 <= d < 4,
        n >= 1,
        away(d, s, t, n),
        empty_way(occ, d, s, n + 1),
        0 <= o < 32,
        contains(occ, o),
        0 <= s < 32,
        o != s,
    ensures
        clear(point(s), point(t), point(o)),
{
    hide(file);
    hide(rank);
    let m = (file(o) - file(s)) * dx(d);
    assert(dx(d) == 1 || dx(d) == -1);
    assert(dy(d) == 1 || dy(d) == -1);
    assert(n * dx(d) == if dx(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
    ;
    assert(n * dy(d) == if dy(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dy(d) == 1 || dy(d) == -1,
    ;
    assert(m == if dx(d) == 1 { file(o) - file(s) } else { file(s) - file(o) }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
            m == (file(o) - file(s)) * dx(d),
    ;
    assert(m * dx(d) == if dx(d) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
    ;
    assert(m * dy(d) == if dy(d) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dy(d) == 1 || dy(d) == -1,
    ;
    if !clear(point(s), point(t), point(o)) {
        if m == 0 {
            one_square(o, s);
        }
        assert(away(d, s, o, m));
    }
}

/// The jumps of the rules are jumps of the arithmetic, and pass no other piece.
proof fn jump_is_over(h: Hunt, king: bool, taken: u32, s: int, d: int, t: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
        !contains(h.occ, s),
        victim(h, king, taken, s, d) is Some,
        lands(h, king, d, victim(h, king, taken, s, d)->0, t),
    ensures
        ({
            let v = victim(h, king, taken, s, d)->0;
            &&& over(point(s), point(v), point(t))
            &&& forall|o: int| 0 <= o < 32 && #[trigger] contains(h.occ, o) && o != v ==> clear(point(s), point(t), point(o))
            &&& 0 <= t < 32
            &&& !contains(h.occ, t)
        }),
{
    hide(file);
    hide(rank);
    hide(step);
    hide(exposed);
    hide(slides);
    let v = victim(h, king, taken, s, d)->0;
    victim_facts(h, king, taken, s, d);
    step_fine(d, s);
    step_moves(d, s);
    step_fine(d, v);
    step_moves(d, v);
    let n = if king { exposed_line(h.occ, d, s) } else { 1 };
    assert(slides(h.occ, d, v, t)) by {
        reveal(slides);
    }
    let m = slides_line(h.occ, d, v, t);
    slides_facts(h.occ, d, v, t);
    assert(empty_way(h.occ, d, s, n));
    assert(n * dx(d) == if dx(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
    ;
    assert(n * dy(d) == if dy(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dy(d) == 1 || dy(d) == -1,
    ;
    assert(m * dx(d) == if dx(d) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
    ;
    assert(m * dy(d) == if dy(d) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dy(d) == 1 || dy(d) == -1,
    ;
    assert forall|o: int| 0 <= o < 32 && #[trigger] contains(h.occ, o) && o != v implies clear(point(s), point(t), point(o)) by {
        // Up to the victim, and from there on.
        if n >= 2 {
            assert(empty_way(h.occ, d, s, (n - 1) + 1));
        }
        way_is_clear(h.occ, d, v, t, m, o);
        if !clear(point(s), point(t), point(o)) {
            let k = if dx(d) == 1 { file(o) - file(s) } else { file(s) - file(o) };
            assert(k * dx(d) == if dx(d) == 1 { k } else { -k }) by (nonlinear_arith)
                requires
                    dx(d) == 1 || dx(d) == -1,
            ;
            assert(k * dy(d) == if dy(d) == 1 { k } else { -k }) by (nonlinear_arith)
                requires
                    dy(d) == 1 || dy(d) == -1,
            ;
            assert(away(d, s, o, k));
            if k == n {
                one_square(o, v);
            }
            if k == 0 {
                one_square(o, s);
            }
            assert(k > n);
        }
    }
}

// ---- Series of jumps ----

/// From `s` over the pieces `vs`, landing on `ts`.
spec fn run(h: Hunt, taken: u32, s: int, e: End, vs: Seq<int>, ts: Seq<int>) -> bool {
    &&& vs.len() == ts.len()
    &&& vs.no_duplicates()
    &&& forall|i: int| 0 <= i < vs.len() ==> 0 <= #[trigger] vs[i] < 32 && contains(h.occ, vs[i]) && !contains(taken, vs[i])
    &&& forall|i: int| 0 <= i < vs.len() ==> #[trigger] jump_at(h, s, vs, ts, i)
    &&& e.to == if vs.len() == 0 { s } else { ts.last() }
    &&& forall|x: int| 0 <= x < 32 ==> #[trigger] contains(e.taken, x) == (contains(taken, x) || vs.contains(x))
    &&& count(e.taken, 32) == count(taken, 32) + vs.len()
}

spec fn jump_at(h: Hunt, s: int, vs: Seq<int>, ts: Seq<int>, i: int) -> bool {
    let a = if i == 0 { s } else { ts[i - 1] };
    &&& over(point(a), point(vs[i]), point(ts[i]))
    &&& forall|o: int| 0 <= o < 32 && #[trigger] contains(h.occ, o) && o != vs[i] ==> clear(point(a), point(ts[i]), point(o))
}

pub proof fn one_more(taken: u32, v: int)
    requires
        0 <= v < 32,
        !contains(taken, v),
    ensures
        count(taken | bit(v), 32) == count(taken, 32) + 1,
{
    broadcast use sets;

    count_without(taken | bit(v), taken, v, 32);
}

proof fn run_of(h: Hunt, n: nat, king: bool, taken: u32, s: int, e: End) -> (r: (Seq<int>, Seq<int>))
    requires
        0 <= s < 32,
        !contains(h.occ, s),
        ends(h, n, king, taken, s, e),
    ensures
        run(h, taken, s, e, r.0, r.1),
    decreases n, 0nat,
{
    hide(over);
    hide(clear);
    if can_jump(h, king, taken, s) {
        let d = choose|d: int| 0 <= d < 4 && #[trigger] victim(h, king, taken, s, d) is Some && ends_after(
            h, n, king, taken, d, victim(h, king, taken, s, d)->0, e);
        run_after(h, n, king, taken, s, d, e)
    } else {
        let r = (Seq::<int>::empty(), Seq::<int>::empty());
        r
    }
}

/// The same when the first direction is known.
proof fn run_after(h: Hunt, n: nat, king: bool, taken: u32, s: int, d: int, e: End) -> (r: (Seq<int>, Seq<int>))
    requires
        n > 0,
        0 <= s < 32,
        0 <= d < 4,
        !contains(h.occ, s),
        victim(h, king, taken, s, d) is Some,
        ends_after(h, n, king, taken, d, victim(h, king, taken, s, d)->0, e),
    ensures
        run(h, taken, s, e, r.0, r.1),
        r.0.len() > 0,
        r.0[0] == victim(h, king, taken, s, d)->0,
    decreases n - 1, 1nat,
{
    hide(over);
    hide(clear);
    hide(step);
    hide(exposed);
    hide(slides);
    hide(victim);
    let v = victim(h, king, taken, s, d)->0;
    let t = choose|t: int| 0 <= t < 32 && #[trigger] may_land(h, king, taken, d, v, t)
        && ends(h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e);
    victim_facts(h, king, taken, s, d);
    jump_is_over(h, king, taken, s, d, t);
    let (vs, ts) = run_of(h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e);
    let (xs, us) = (seq![v] + vs, seq![t] + ts);
    one_more(taken, v);
    assert forall|x: int| 0 <= x < 32 implies #[trigger] contains(taken | bit(v), x) == (contains(taken, x) || x == v) by {
        broadcast use sets;
    }
    assert forall|i: int| 0 <= i < xs.len() implies 0 <= #[trigger] xs[i] < 32 && contains(h.occ, xs[i]) && !contains(taken, xs[i])
        && (i > 0 ==> xs[i] != v) by {
        if i > 0 {
            assert(xs[i] == vs[i - 1]);
        }
    }
    assert(xs.no_duplicates()) by {
        assert forall|i: int, j: int| 0 <= i < xs.len() && 0 <= j < xs.len() && i != j implies xs[i] != xs[j] by {
            if i > 0 && j > 0 {
                assert(xs[i] == vs[i - 1] && xs[j] == vs[j - 1]);
            }
        }
    }
    assert forall|i: int| 0 <= i < xs.len() implies #[trigger] jump_at(h, s, xs, us, i) by {
        if i > 0 {
            assert(jump_at(h, t, vs, ts, i - 1));
        }
    }
    assert forall|x: int| 0 <= x < 32 implies #[trigger] contains(e.taken, x) == (contains(taken, x) || xs.contains(x)) by {
        assert(contains(taken | bit(v), x) == (contains(taken, x) || x == v));
        if x == v {
            assert(xs[0] == v);
        }
        if vs.contains(x) {
            let i = choose|i: int| 0 <= i < vs.len() && vs[i] == x;
            assert(xs[i + 1] == x);
        }
        if xs.contains(x) && x != v {
            let i = choose|i: int| 0 <= i < xs.len() && xs[i] == x;
            assert(vs[i - 1] == x);
        }
    }
    (xs, us)
}

/// Few enough pieces for `emit` not to look for a double.
pub open spec fn few(e: End) -> bool {
    count(e.taken, 32) < 4
}

proof fn points_differ(s: int, t: int)
    requires
        0 <= s < 32,
        0 <= t < 32,
        s != t,
    ensures
        point(s) != point(t),
{
    hide(file);
    hide(rank);
    if point(s) == point(t) {
        one_square(s, t);
    }
}

/// The first pieces in two directions are two pieces.
proof fn victims_differ(h: Hunt, k1: bool, taken: u32, s: int, d: int, x: int)
    requires
        0 <= s < 32,
        0 <= d < 4,
        0 <= x < 4,
        d != x,
        victim(h, k1, taken, s, d) is Some,
        victim(h, k1, taken, s, x) is Some,
    ensures
        victim(h, k1, taken, s, d) != victim(h, k1, taken, s, x),
{
    hide(file);
    hide(rank);
    hide(step);
    hide(exposed);
    step_moves(d, s);
    step_moves(x, s);
    let n = if k1 { exposed_line(h.occ, d, s) } else { 1 };
    let m = if k1 { exposed_line(h.occ, x, s) } else { 1 };
    assert(n * dx(d) == if dx(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
    ;
    assert(n * dy(d) == if dy(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dy(d) == 1 || dy(d) == -1,
    ;
    assert(m * dx(x) == if dx(x) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dx(x) == 1 || dx(x) == -1,
    ;
    assert(m * dy(x) == if dy(x) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dy(x) == 1 || dy(x) == -1,
    ;
}

/// Two runs over few pieces with the same end take the same pieces.
proof fn same_pieces(h: Hunt, taken: u32, s: int, r: int, e: End, vs: Seq<int>, ts: Seq<int>, ws: Seq<int>, us: Seq<int>)
    requires
        run(h, taken, s, e, vs, ts),
        run(h, taken, r, e, ws, us),
    ensures
        vs.len() == ws.len(),
        forall|i: int| 0 <= i < vs.len() ==> ws.contains(#[trigger] vs[i]),
        forall|i: int| 0 <= i < ws.len() ==> vs.contains(#[trigger] ws[i]),
{
    assert forall|i: int| 0 <= i < vs.len() implies ws.contains(#[trigger] vs[i]) by {
        assert(vs.contains(vs[i]));
        assert(contains(e.taken, vs[i]));
    }
    assert forall|i: int| 0 <= i < ws.len() implies vs.contains(#[trigger] ws[i]) by {
        assert(ws.contains(ws[i]));
        assert(contains(e.taken, ws[i]));
    }
}

/// From one square, a few pieces cannot be taken with the same end when beginning in two directions.
pub proof fn one_first_jump(h: Hunt, king: bool, taken: u32, s: int, d: int, x: int, e: End)
    requires
        0 <= s < 32,
        !contains(h.occ, s),
        0 <= d < 4,
        0 <= x < 4,
        d != x,
        goes_on(h, king, taken, s, d, e),
        goes_on(h, king, taken, s, x, e),
    ensures
        !few(e),
{
    hide(over);
    hide(clear);
    hide(point);
    hide(ends);
    hide(ends_after);
    hide(victim);
    if few(e) {
        victim_facts(h, king, taken, s, d);
        victims_differ(h, king, taken, s, d, x);
        let n = left(h.enemy, taken);
        let (vs, ts) = run_after(h, n, king, taken, s, d, e);
        let (ws, us) = run_after(h, n, king, taken, s, x, e);
        same_pieces(h, taken, s, s, e, vs, ts, ws, us);
        assert(vs.len() <= 3);
        assert(ws.contains(vs[0]));
        assert(jump_at(h, s, vs, ts, 0) && jump_at(h, s, ws, us, 0));
        assert(vs.contains(ws[0]));
        if vs.len() == 2 {
            assert(jump_at(h, s, vs, ts, 1) && jump_at(h, s, ws, us, 1));
            assert(ws[1] == vs[0] && ws[0] == vs[1]);
            points_differ(vs[0], vs[1]);
            two_orders(point(s), point(vs[0]), point(vs[1]), point(ts[0]), point(us[0]), point(e.to));
        } else if vs.len() == 3 {
            assert(jump_at(h, s, vs, ts, 1) && jump_at(h, s, ws, us, 1));
            assert(jump_at(h, s, vs, ts, 2) && jump_at(h, s, ws, us, 2));
            assert(vs.contains(ws[1]) && vs.contains(ws[2]));
            let (a, b, c) = (ws[0], ws[1], ws[2]);
            let (v, w, y) = (vs[0], vs[1], vs[2]);
            assert((a, b, c) == (w, v, y) || (a, b, c) == (w, y, v) || (a, b, c) == (y, v, w) || (a, b, c) == (y, w, v));
            points_differ(v, w);
            points_differ(w, y);
            points_differ(v, y);
            three_orders(point(s), point(v), point(w), point(y), point(ts[0]), point(ts[1]), point(e.to), point(a), point(b), point(c),
                point(us[0]), point(us[1]));
        }
    }
}

/// The first piece on the crossing line is not on the line.
proof fn victim_aside(h: Hunt, taken: u32, d: int, v: int, t: int, x: int)
    requires
        0 <= d < 4,
        0 <= v < 32,
        0 <= x < 4,
        x % 2 != d % 2,
        slides(h.occ, d, v, t),
        victim(h, true, taken, t, x) is Some,
    ensures
        aside(point(v), point(t), point(victim(h, true, taken, t, x)->0)),
{
    hide(file);
    hide(rank);
    hide(step);
    hide(exposed);
    hide(slides);
    slides_facts(h.occ, d, v, t);
    let n = slides_line(h.occ, d, v, t);
    let m = exposed_line(h.occ, x, t);
    assert(n * dx(d) == if dx(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
    ;
    assert(n * dy(d) == if dy(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dy(d) == 1 || dy(d) == -1,
    ;
    assert(m * dx(x) == if dx(x) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dx(x) == 1 || dx(x) == -1,
    ;
    assert(m * dy(x) == if dy(x) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dy(x) == 1 || dy(x) == -1,
    ;
}

/// Two landing squares lie on the same side, with no piece between them.
proof fn landings_together(h: Hunt, d: int, v: int, t: int, r: int)
    requires
        0 <= d < 4,
        0 <= v < 32,
        contains(h.occ, v),
        slides(h.occ, d, v, t),
        slides(h.occ, d, v, r),
    ensures
        same_side(point(v), point(t), point(r)),
        forall|o: int| 0 <= o < 32 && #[trigger] contains(h.occ, o) && o != v ==> clear(point(t), point(r), point(o)),
{
    hide(file);
    hide(rank);
    hide(step);
    hide(slides);
    let n = slides_line(h.occ, d, v, t);
    let m = slides_line(h.occ, d, v, r);
    assert(n * dx(d) == if dx(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
    ;
    assert(n * dy(d) == if dy(d) == 1 { n } else { -n }) by (nonlinear_arith)
        requires
            dy(d) == 1 || dy(d) == -1,
    ;
    assert(m * dx(d) == if dx(d) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dx(d) == 1 || dx(d) == -1,
    ;
    assert(m * dy(d) == if dy(d) == 1 { m } else { -m }) by (nonlinear_arith)
        requires
            dy(d) == 1 || dy(d) == -1,
    ;
    assert forall|o: int| 0 <= o < 32 && #[trigger] contains(h.occ, o) && o != v implies clear(point(t), point(r), point(o)) by {
        way_is_clear(h.occ, d, v, t, n, o);
        way_is_clear(h.occ, d, v, r, m, o);
    }
}

/// The arithmetic of `one_turn`.
proof fn turn_geometry(h: Hunt, taken: u32, v: int, t: int, r: int, e: End, vs: Seq<int>, ts: Seq<int>, ws: Seq<int>, us: Seq<int>)
    requires
        run(h, taken, t, e, vs, ts),
        run(h, taken, r, e, ws, us),
        vs.len() > 0,
        ws.len() > 0,
        few(e),
        count(taken, 32) >= 1,
        0 <= v < 32,
        contains(h.occ, v),
        contains(taken, v),
        point(t) != point(r),
        same_side(point(v), point(t), point(r)),
        forall|o: int| 0 <= o < 32 && #[trigger] contains(h.occ, o) && o != v ==> clear(point(t), point(r), point(o)),
        aside(point(v), point(t), point(vs[0])),
        aside(point(v), point(r), point(ws[0])),
    ensures
        false,
{
    hide(over);
    hide(clear);
    hide(same_side);
    hide(point);
    same_pieces(h, taken, t, r, e, vs, ts, ws, us);
    assert(vs.len() <= 2);
    assert(ws.contains(vs[0]) && vs.contains(ws[0]));
    assert(jump_at(h, t, vs, ts, 0) && jump_at(h, r, ws, us, 0));
    if vs.len() == 1 {
        one_from_two(point(v), point(t), point(r), point(vs[0]), point(e.to));
    } else {
        assert(jump_at(h, t, vs, ts, 1) && jump_at(h, r, ws, us, 1));
        assert(ws.contains(vs[1]) && vs.contains(ws[1]));
        points_differ(vs[0], vs[1]);
        points_differ(vs[0], v);
        points_differ(vs[1], v);
        two_from_two(point(v), point(t), point(r), point(vs[0]), point(vs[1]), point(ts[0]), point(e.to), point(ws[0]), point(ws[1]),
            point(us[0]));
    }
}

/// Nor can they when a king turns off at different landing squares.
pub proof fn one_turn(h: Hunt, taken: u32, d: int, v: int, t: int, r: int, e: End)
    requires
        0 <= d < 4,
        0 <= v < 32,
        contains(h.occ, v),
        contains(taken, v),
        slides(h.occ, d, v, t),
        slides(h.occ, d, v, r),
        t != r,
        turns(h, taken, t, 1 - d % 2, e),
        turns(h, taken, r, 1 - d % 2, e),
    ensures
        !few(e),
{
    hide(over);
    hide(clear);
    hide(same_side);
    hide(point);
    hide(slides);
    hide(ends);
    hide(ends_after);
    hide(victim);
    hide(run);
    hide(aside);
    hide(few);
    if few(e) {
        let other = 1 - d % 2;
        let x = if goes_on(h, true, taken, t, other, e) { other } else { other + 2 };
        let y = if goes_on(h, true, taken, r, other, e) { other } else { other + 2 };
        slides_facts(h.occ, d, v, t);
        slides_facts(h.occ, d, v, r);
        victim_facts(h, true, taken, t, x);
        victim_facts(h, true, taken, r, y);
        landings_together(h, d, v, t, r);
        victim_aside(h, taken, d, v, t, x);
        victim_aside(h, taken, d, v, r, y);
        points_differ(t, r);
        let n = left(h.enemy, taken);
        let (vs, ts) = run_after(h, n, true, taken, t, x, e);
        let (ws, us) = run_after(h, n, true, taken, r, y, e);
        assert(count(taken, 32) == count(taken & !bit(v), 32) + 1) by {
            broadcast use sets;

            count_without(taken, taken & !bit(v), v, 32);
        }
        assert(aside(point(v), point(t), point(vs[0])) && aside(point(v), point(r), point(ws[0]))) by {
            reveal(aside);
        }
        turn_geometry(h, taken, v, t, r, e, vs, ts, ws, us);
    }
}

/// Turning off is not going straight on.
pub proof fn ahead_or_aside(h: Hunt, taken: u32, d: int, v: int, t: int, e: End)
    requires
        0 <= d < 4,
        0 <= v < 32,
        slides(h.occ, d, v, t),
        goes_on(h, true, taken, v, d, e),
        turns(h, taken, t, 1 - d % 2, e),
    ensures
        !few(e),
{
    hide(slides);
    hide(exposed);
    hide(ends_after);
    same_ahead(h.occ, d, v, t);
    slides_facts(h.occ, d, v, t);
    let other = 1 - d % 2;
    let x = if goes_on(h, true, taken, t, other, e) { other } else { other + 2 };
    assert(victim(h, true, taken, t, d) == victim(h, true, taken, v, d));
    one_first_jump(h, true, taken, t, d, x, e);
}

// ---- Counting ----

/// The squares of a set come once each.
pub proof fn elements_once(m: u32)
    ensures
        elements(m).no_duplicates(),
        elements(m).len() == count(m, 32),
    decreases m,
{
    if m == 0 {
        assert forall|k: nat| k <= 32 implies count(0, k) == 0 by {
            none_counted(k);
        }
    } else {
        let n = (m - 1) as u32;
        assert(m & n <= n) by (bit_vector);
        let rest = m & (m - 1) as u32;
        elements_once(rest);
        elements_are(rest);
        without_first(m);
        first_is_in(m);
        count_without(m, rest, first(m), 32);
        let f = u32_trailing_zeros(m);
        assert(elements(m) == seq![f] + elements(rest));
        assert(!elements(rest).contains(f));
        assert forall|i: int, j: int| 0 <= i < elements(m).len() && 0 <= j < elements(m).len() && i != j implies elements(m)[i]
            != elements(m)[j] by {
            if i > 0 {
                assert(elements(m)[i] == elements(rest)[i - 1]);
                assert(elements(rest).contains(elements(rest)[i - 1]));
            }
            if j > 0 {
                assert(elements(m)[j] == elements(rest)[j - 1]);
                assert(elements(rest).contains(elements(rest)[j - 1]));
            }
        }
    }
}

proof fn none_counted(k: nat)
    requires
        k <= 32,
    ensures
        count(0, k) == 0,
    decreases k,
{
    if k > 0 {
        none_counted((k - 1) as nat);
        zero_contains(k - 1);
    }
}

pub proof fn one_counted(s: int)
    requires
        0 <= s < 32,
    ensures
        count(bit(s), 32) == 1,
{
    broadcast use sets;

    none_counted(32);
    count_without(bit(s), 0, s, 32);
}

/// Every capture of a man begins with one jump, unless many pieces are taken.
pub proof fn one_man_move(b: Pieces, w: bool, d: int, t: int, x: int, u: int, a: Act)
    requires
        fine(b),
        0 <= d < 4,
        0 <= t < 32,
        0 <= x < 4,
        0 <= u < 32,
        d != x || t != u,
        man_move(b, w, d, t, a),
        man_move(b, w, x, u, a),
    ensures
        !few(a.end),
{
    let s = origin(d, t);
    assert(origin(x, u) == s);
    back_to(d, t);
    back_to(x, u);
    if d == x {
        assert(t == u);
    }
    from_origin(b, w, d, t, a);
    from_origin(b, w, x, u, a);
    let h = hunt(b, w, s);
    assert(!contains(h.occ, s)) by {
        broadcast use sets;
    }
    one_first_jump(h, false, 0, s, d, x, a.end);
}

/// Two hops from the origin land where the jump does.
pub proof fn back_to(d: int, t: int)
    requires
        0 <= d < 4,
        0 <= t < 32,
    ensures
        hop(d, hop(d, origin(d, t))) == t,
        hop(d, origin(d, t)) == unhop(d, t),
        0 <= origin(d, t) < 32,
        0 <= unhop(d, t) < 32,
{
    hop_fine(d, t);
    hop_fine(d, unhop(d, t));
}

/// A capture of a man as `goes_on` sees it.
proof fn from_origin(b: Pieces, w: bool, d: int, t: int, a: Act)
    requires
        fine(b),
        0 <= d < 4,
        0 <= t < 32,
        man_move(b, w, d, t, a),
    ensures
        goes_on(hunt(b, w, origin(d, t)), false, 0, origin(d, t), d, a.end),
{
    hide(goes_on);
    hide(finishes);
    hide(could_jump);
    hide(line_is_closed);
    hide(hop);
    hide(unhop);
    back_to(d, t);
    first_jump(b, w, origin(d, t), d, a.end);
}

proof fn count_halves(m: u32, k: nat)
    requires
        1 <= k <= 32,
    ensures
        count(m, k) == m % 2 + count(m / 2, (k - 1) as nat),
    decreases k,
{
    let j = (k - 1) as u32;
    if k == 1 {
        reveal_with_fuel(count, 2);
        assert((m >> 0) & 1 == m % 2) by (bit_vector);
    } else {
        count_halves(m, (k - 1) as nat);
        assert((m >> j) & 1 == ((m / 2) >> sub(j, 1)) & 1) by (bit_vector)
            requires
                1 <= j < 32,
        ;
        assert(contains(m, k - 1) == contains(m / 2, k - 2));
    }
}

proof fn ones_are(m: u32, k: nat)
    requires
        k <= 32,
        k < 32 ==> m < (1u32 << (k as u32)),
    ensures
        vstd::bits::nat_count_ones(m as nat) == count(m, k),
    decreases k,
{
    reveal_with_fuel(vstd::bits::nat_count_ones, 2);
    if k == 0 {
        assert(1u32 << 0 == 1) by (bit_vector);
    } else {
        count_halves(m, k);
        let j = k as u32;
        assert(m / 2 < (1u32 << sub(j, 1))) by (bit_vector)
            requires
                1 <= j <= 32,
                j < 32 ==> m < (1u32 << j),
        ;
        ones_are(m / 2, (k - 1) as nat);
    }
}

proof fn count_at_most_k(m: u32, k: nat)
    ensures
        count(m, k) <= k,
    decreases k,
{
    if k > 0 {
        count_at_most_k(m, (k - 1) as nat);
    }
}

/// What `count_ones` counts.
pub proof fn count_ones_is(m: u32)
    ensures
        vstd::bits::nat_count_ones(m as nat) == count(m, 32),
        count(m, 32) <= 32,
{
    ones_are(m, 32);
    count_at_most_k(m, 32);
}

} // verus!
