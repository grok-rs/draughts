use crate::bitboard::*;
use crate::board::*;
use crate::captures::*;
use crate::lemmas::*;
use crate::moves::*;
use crate::quiet::*;
use crate::rules::*;
use crate::tables::*;
use vstd::prelude::*;
use vstd::wrapping::u32_specs::{rotate_left, rotate_right};
use crate::first_jumps::*;
use crate::legal::*;
use crate::starts::*;
use vstd::std_specs::bits::*;
use vstd::std_specs::iter::IteratorSpec;

verus! {

/// One capturing piece: the part of the state that is fixed for its sequences.
struct Sequence<'a> {
    from: u32,
    /// Occupancy without the capturing piece. Captured pieces stay in it.
    occ: u32,
    enemy: u32,
    list: &'a mut MoveList,
}

//@{
/// The new list has the captures from `from` with the property `p` as well.
spec fn grown(from: u32, old: Seq<Move>, new: Seq<Move>, p: spec_fn(End) -> bool) -> bool {
    adds(old, new, true, |a: Act| a.from == from && p(a.end))
}

proof fn grown_twice(from: u32, a: Seq<Move>, b: Seq<Move>, c: Seq<Move>, p: spec_fn(End) -> bool, q: spec_fn(End) -> bool, r: spec_fn(End) -> bool)
    requires
        grown(from, a, b, p),
        grown(from, b, c, q),
        forall|e: End| #[trigger] r(e) == (p(e) || q(e)),
    ensures
        grown(from, a, c, r),
{
}

proof fn grown_not(from: u32, a: Seq<Move>, r: spec_fn(End) -> bool)
    requires
        forall|e: End| !#[trigger] r(e),
    ensures
        grown(from, a, a, r),
{
}

proof fn grown_as(from: u32, a: Seq<Move>, b: Seq<Move>, p: spec_fn(End) -> bool, q: spec_fn(End) -> bool)
    requires
        grown(from, a, b, p),
        forall|e: End| #[trigger] q(e) == p(e),
    ensures
        grown(from, a, b, q),
{
}

/// Enemies on a line that a king on `s` can take, in both directions.
spec fn on_line(h: Hunt, taken: u32, s: int, line: int, v: int) -> bool {
    (exposed(h.occ, line, s) == Some(v) || exposed(h.occ, line + 2, s) == Some(v)) && contains(h.enemy, v) && !contains(taken, v)
}

/// What a table entry says about one of its two directions.
proof fn one_way(h: Hunt, taken: u32, s: int, line: int, d: int, x: u32)
    requires
        0 <= s < 32,
        line == 0 || line == 1,
        d == line || d == line + 2,
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(x, t) == (on_line(h, taken, s, line, t) && beyond(d, s, t)),
    ensures
        (x != 0) == (victim(h, true, taken, s, d) is Some),
        x != 0 ==> x == bit(first(x)) && 0 <= first(x) < 32 && victim(h, true, taken, s, d) == Some(first(x)),
{
    hide(step);
    hide(beyond);
    hide(exposed);
    hide(slides);
    if exposed(h.occ, d, s) is Some {
        exposed_facts(h.occ, d, s);
    }
    if exposed(h.occ, back(d), s) is Some {
        exposed_facts(h.occ, back(d), s);
        let v = exposed(h.occ, back(d), s)->0;
        beyond_climbs(back(d), s, v);
        if beyond(d, s, v) {
            beyond_climbs(d, s, v);
        }
    }
    match victim(h, true, taken, s, d) {
        Some(v) => {
            assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(x, t) == (t == v) by {}
            single(x, v);
        }
        None => {
            assert forall|t: int| 0 <= t < 32 implies !#[trigger] contains(x, t) by {}
            empty_set(x);
        }
    }
}

proof fn both_ways(h: Hunt, taken: u32, s: int, line: int, x: u32)
    requires
        0 <= s < 32,
        line == 0 || line == 1,
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(x, t) == on_line(h, taken, s, line, t),
    ensures
        (x != 0) == can_turn(h, taken, s, line),
{
    hide(step);
    hide(beyond);
    hide(exposed);
    hide(slides);
    empty_set(x);
    if exposed(h.occ, line, s) is Some {
        exposed_facts(h.occ, line, s);
        assert(contains(x, exposed(h.occ, line, s)->0) == on_line(h, taken, s, line, exposed(h.occ, line, s)->0));
    }
    if exposed(h.occ, line + 2, s) is Some {
        exposed_facts(h.occ, line + 2, s);
        assert(contains(x, exposed(h.occ, line + 2, s)->0) == on_line(h, taken, s, line, exposed(h.occ, line + 2, s)->0));
    }
}

proof fn entry_one_way_reach(h: Hunt, e: LineEntry, s: int, line: int, d: int, x: u32)
    requires
        0 <= s < 32,
        line == 0 || line == 1,
        d == line || d == line + 2,
        entry_is_right(e, s, line, h.occ),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(x, t) == (contains(e.reach, t) && beyond(d, s, t)),
    ensures
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(x, t) == slides(h.occ, d, s, t),
{
    hide(step);
    hide(beyond);
    hide(exposed);
    hide(slides);
    assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(x, t) == slides(h.occ, d, s, t) by {
        if slides(h.occ, d, s, t) {
            slides_facts(h.occ, d, s, t);
        }
        if slides(h.occ, back(d), s, t) {
            slides_facts(h.occ, back(d), s, t);
            beyond_climbs(back(d), s, t);
            if beyond(d, s, t) {
                beyond_climbs(d, s, t);
            }
        }
    }
}

proof fn promotion_is_last<S: Side>()
    ensures
        is_last_rank(S::PROMOTION),
{
    S::promotes();
    assert(rank_set(0, 32) == RANK_1 && rank_set(7, 32) == RANK_8) by (compute_only);
    rank_set_is(0, 32);
    rank_set_is(7, 32);
}

/// Everything `man` needs to know about its jump in one direction.
proof fn jump_facts(h: Hunt, taken: u32, s: int, d: int)
    requires
        sound(h),
        is_last_rank(h.last),
        0 <= d < 4,
        0 <= s < 32,
        !contains(h.last, s),
    ensures
        ({
            let mid = turned(bit(s), d) & (h.enemy & INNER & !taken);
            let land = turned(mid, d) & !h.occ;
            let l = first(land);
            let king = land & h.last != 0;
            &&& (land != 0) == (victim(h, false, taken, s, d) is Some)
            &&& land != 0 ==> {
                &&& 0 <= l < 32
                &&& land == bit(l)
                &&& king == contains(h.last, l)
                &&& taken | mid != 0
                &&& left(h.enemy, taken | mid) < left(h.enemy, taken)
                &&& king ==> line_is_closed(plain(h), taken | mid, l, d % 2)
                &&& forall|e: End| #[trigger] goes_on(h, false, taken, s, d, e) == finishes(h, king, taken | mid, l, e)
                &&& forall|e: End| #[trigger] finishes(h, true, taken | mid, l, e) == finishes(plain(h), true, taken | mid, l, e)
            }
        }),
{
    hide(step);
    hide(exposed);
    hide(slides);
    hide(ends);
    hide(ends_after);
    hide(turned);
    hide(victim);
    let mid = turned(bit(s), d) & (h.enemy & INNER & !taken);
    let land = turned(mid, d) & !h.occ;
    man_jump_is_right(h, taken, s, d);
    if land != 0 {
        victim_facts(h, false, taken, s, d);
        let v = victim(h, false, taken, s, d)->0;
        man_finds(h, taken, s, d, End { to: 0, taken: 0, king: false });
        let l = step(d, v)->0;
        first_of_bit(l);
        let last = h.last;
        assert(land & last != 0 <==> contains(last, l)) by {
            broadcast use sets;
            empty_set(land & last);
            assert(contains(land & last, l) == contains(last, l));
            if !contains(last, l) {
                assert forall|t: int| 0 <= t < 32 implies !#[trigger] contains(land & last, t) by {}
            }
        }
        assert(taken | mid != 0) by {
            broadcast use sets;
            assert(contains(taken | mid, v));
            empty_set(taken | mid);
        }
        if contains(last, l) {
            promotion_closes_the_line(h, taken, s, d);
            reveal(victim);
        }
        assert forall|e: End| #[trigger] goes_on(h, false, taken, s, d, e) == finishes(h, contains(last, l), taken | mid, l, e) by {
            man_finds(h, taken, s, d, e);
        }
        assert forall|e: End| #[trigger] finishes(h, true, taken | mid, l, e) == finishes(plain(h), true, taken | mid, l, e) by {
            kings_need_no_last(h, left(h.enemy, taken | mid), taken | mid, l, e);
        }
    }
}

/// What `man` has listed after the first `i` directions, in its order.
spec fn tried(h: Hunt, taken: u32, s: int, i: int, e: End) -> bool {
    ||| i > 0 && goes_on(h, false, taken, s, 0, e)
    ||| i > 1 && goes_on(h, false, taken, s, 1, e)
    ||| i > 2 && goes_on(h, false, taken, s, 2, e)
    ||| i > 3 && goes_on(h, false, taken, s, 3, e)
}

/// What `king` has listed after the first `i` landing squares.
spec fn listed(h: Hunt, taken: u32, v: int, d: int, on: Seq<u32>, i: int, e: End) -> bool {
    goes_on(h, true, taken, v, d, e) || exists|j: int| 0 <= j < i && #[trigger] turns(h, taken, on[j] as int, 1 - d % 2, e)
}

/// Captures that end on one of the first `i` landing squares.
spec fn stops(taken: u32, on: Seq<u32>, i: int, e: End) -> bool {
    exists|j: int| 0 <= j < i && e == End { to: #[trigger] on[j] as int, taken, king: true }
}

/// With all landing squares done, `listed` is what `king_finds` asks for.
proof fn all_listed(h: Hunt, taken: u32, v: int, d: int, landings: u32)
    requires
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(landings, t) == slides(h.occ, d, v, t),
    ensures
        ({
            let on = elements(landings);
            let other = 1 - d % 2;
            &&& forall|e: End| #[trigger] listed(h, taken, v, d, on, on.len() as int, e) == (goes_on(h, true, taken, v, d, e)
                || exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && turns(h, taken, t, other, e))
            &&& (forall|j: int| 0 <= j < on.len() ==> !can_turn(h, taken, #[trigger] on[j] as int, other)) == (forall|t: int|
                0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) ==> !can_turn(h, taken, t, other))
            &&& forall|e: End| #[trigger] stops(taken, on, on.len() as int, e) == (
                exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && e == End { to: t, taken, king: true })
        }),
{
    hide(slides);
    hide(goes_on);
    hide(can_turn);
    hide(turns);
    let on = elements(landings);
    let other = 1 - d % 2;
    elements_are(landings);
    assert forall|j: int| 0 <= j < on.len() implies (#[trigger] on[j]) < 32 && slides(h.occ, d, v, on[j] as int) by {
        assert(on.contains(on[j]));
    }
    assert forall|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) implies exists|j: int| 0 <= j < on.len()
        && #[trigger] on[j] as int == t by {
        assert(on.contains(t as u32));
    }
    assert forall|e: End| #[trigger] listed(h, taken, v, d, on, on.len() as int, e) == (goes_on(h, true, taken, v, d, e)
        || exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && turns(h, taken, t, other, e)) by {
        if exists|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && turns(h, taken, t, other, e) {
            let t = choose|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) && turns(h, taken, t, other, e);
            let j = choose|j: int| 0 <= j < on.len() && #[trigger] on[j] as int == t;
            assert(turns(h, taken, on[j] as int, other, e));
        }
    }
    if forall|j: int| 0 <= j < on.len() ==> !can_turn(h, taken, #[trigger] on[j] as int, other) {
        assert forall|t: int| 0 <= t < 32 && #[trigger] slides(h.occ, d, v, t) implies !can_turn(h, taken, t, other) by {
            let j = choose|j: int| 0 <= j < on.len() && #[trigger] on[j] as int == t;
        }
    }
}

impl<'a> Sequence<'a> {
    spec fn hunt(self, last: u32) -> Hunt {
        Hunt { occ: self.occ, enemy: self.enemy, last }
    }

    spec fn sound(self) -> bool {
        self.from < 32 && sound(self.hunt(0))
    }

    /// The list got the captures by this piece with the property `p`, and nothing else has changed.
    #[verifier::prophetic]
    spec fn found(self, after: Self, p: spec_fn(End) -> bool) -> bool {
        self.same(after) && grown(self.from, self.list@, after.list@, p)
    }

    #[verifier::prophetic]
    spec fn same(self, after: Self) -> bool {
        &&& after.from == self.from && after.occ == self.occ && after.enemy == self.enemy
        &&& *final(after.list) == *final(self.list)
    }
}

//@}
impl<'a> Sequence<'a> {
    #[inline(always)]
    fn new(from: u32, occ: u32, enemy: u32, list: &'a mut MoveList) -> /*@*/(r: /*@*/Self/*@*/)/*@*/
        //@{
        requires
            from < 32,
        ensures
            r.from == from,
            r.occ == occ & !bit(from as int),
            r.enemy == enemy,
            *r.list == *old(list),
            *final(r.list) == *final(list),
        //@}
    {
        Sequence { from, occ: occ & !(1 << from), enemy, list }
    }

    #[inline(always)]
    fn emit(&mut self, to: u32, captured: u32, king_after: bool)
        //@{
        requires
            old(self).sound(),
            to < 32,
        ensures
            old(self).found(*final(self), |e: End| e == End { to: to as int, taken: captured, king: king_after }),
        //@}
    {
        let m = Move::new(self.from, to, captured, king_after, true);
        //@{
        proof {
            pushed(self.list@, m);
        }
        //@}
        // Different paths to one outcome need a closed loop, which takes at
        // least four captures.
        if captured.count_ones() >= 4 && self.list.contains(&m) {
            return;
        }
        self.list.push(m);
    }

    /// A king jumps the single piece `target` in direction `dir`.
    ///
    /// All landing squares are handled together: a further piece on the same
    /// line is reachable from every one of them and is visited once, and the
    /// crossing line is looked up for each.
    //@{
    #[verifier::loop_isolation(false)]
    //@}
    fn king(&mut self, target: u32, dir: usize, captured: u32)
        //@{
        requires
            old(self).sound(),
            dir < 4,
            target == bit(first(target)),
            0 <= first(target) < 32,
            contains(old(self).enemy, first(target)),
            !contains(captured, first(target)),
            step(dir as int, first(target)) is Some,
            !contains(old(self).occ, step(dir as int, first(target))->0),
        ensures
            old(self).found(
                *final(self),
                |e: End| ends_after(old(self).hunt(0), left(old(self).enemy, captured), true, captured, dir as int, first(target), e),
            ),
        decreases left(old(self).enemy, captured), 0int,
        //@}
    {
        //@{
        hide(step);
        hide(beyond);
        hide(exposed);
        hide(slides);
        hide(ends_after);
        hide(ends);
        hide(victim);
        broadcast use sets;
        let ghost h = self.hunt(0);
        let ghost taken = captured;
        let ghost v = first(target);
        let ghost l0 = self.list@;
        proof {
            king_finds(h, taken, dir as int, v);
            one_less(h.enemy, taken, v);
            assert(dir & 1 == dir % 2 && (dir & 1) ^ 1 == 1 - dir % 2) by (bit_vector);
        }
        //@}
        let captured = captured | target;
        let free = self.enemy & !captured;
        let line = dir & 1;
        let other = line ^ 1;
        let over = target.trailing_zeros();
        let beyond = RAY[dir][over as usize];
        let e = line_entry(over, line, self.occ);
        let landings = e.reach & beyond;
        let ahead = e.targets & beyond & free;
        let mut stopped = true;
        //@{
        proof {
            one_way(h, captured, v, line as int, dir as int, ahead);
            entry_one_way_reach(h, e, v, line as int, dir as int, landings);
        }
        //@}
        if ahead != 0 {
            stopped = false;
            //@{
            proof {
                victim_facts(h, true, captured, v, dir as int);
            }
            //@}
            self.king(ahead, dir, captured);
        }
        //@{
        let ghost on = elements(landings);
        proof {
            elements_are(landings);
            if ahead == 0 {
                grown_not(self.from, l0, |x: End| listed(h, captured, v, dir as int, on, 0, x));
            } else {
                grown_as(
                    self.from,
                    l0,
                    self.list@,
                    |x: End| ends_after(h, left(h.enemy, captured), true, captured, dir as int, first(ahead), x),
                    |x: End| listed(h, captured, v, dir as int, on, 0, x),
                );
            }
        }
        //@}
        for sq in /*@*/it: /*@*/Bits(landings)
            //@{
            invariant
                it.seq() == on,
                h == self.hunt(0),
                self.sound(),
                old(self).same(*self),
                dir < 4,
                other == 1 - dir % 2,
                0 <= v < 32,
                free == h.enemy & !captured,
                left(h.enemy, captured) < left(h.enemy, taken),
                forall|s: u32| #[trigger] on.contains(s) <==> s < 32 && contains(landings, s as int),
                grown(self.from, l0, self.list@, |x: End| listed(h, captured, v, dir as int, on, it.index(), x)),
                stopped == (victim(h, true, captured, v, dir as int) is None && forall|j: int| 0 <= j < it.index()
                    ==> !can_turn(h, captured, #[trigger] on[j] as int, 1 - dir % 2)),
            //@}
        {
            //@{
            broadcast use sets;
            let ghost i = it.index();
            let ghost l1 = self.list@;
            let ghost was = |x: End| listed(h, captured, v, dir as int, on, i, x);
            assert(on.contains(sq));
            //@}
            let targets = line_entry(sq, other, self.occ).targets & free;
            //@{
            proof {
                assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(targets, t)
                    == on_line(h, captured, sq as int, other as int, t) by {}
                both_ways(h, captured, sq as int, other as int, targets);
            }
            //@}
            if targets != 0 {
                stopped = false;
                for d in /*@*/it2: /*@*/[other, other + 2]
                    //@{
                    invariant
                        it2.seq() == seq![other, (other + 2) as usize],
                        h == self.hunt(0),
                        self.sound(),
                        old(self).same(*self),
                        sq < 32,
                        other < 2,
                        left(h.enemy, captured) < left(h.enemy, taken),
                        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(targets, t) == on_line(h, captured, sq as int, other as int, t),
                        grown(
                            self.from,
                            l1,
                            self.list@,
                            |x: End| it2.index() >= 1 && goes_on(h, true, captured, sq as int, other as int, x) || it2.index() >= 2
                                && goes_on(h, true, captured, sq as int, other + 2, x),
                        ),
                    //@}
                {
                    //@{
                    broadcast use sets;
                    let ghost k = it2.index();
                    let ghost l2 = self.list@;
                    //@}
                    let t = targets & RAY[d][sq as usize];
                    //@{
                    proof {
                        one_way(h, captured, sq as int, other as int, d as int, t);
                        if t != 0 {
                            victim_facts(h, true, captured, sq as int, d as int);
                        }
                    }
                    //@}
                    if t != 0 {
                        self.king(t, d, captured);
                    }
                    //@{
                    proof {
                        let now = |x: End| goes_on(h, true, captured, sq as int, d as int, x);
                        if t == 0 {
                            grown_not(self.from, l2, now);
                        } else {
                            grown_as(
                                self.from,
                                l2,
                                self.list@,
                                |x: End| ends_after(h, left(h.enemy, captured), true, captured, d as int, first(t), x),
                                now,
                            );
                        }
                        grown_twice(
                            self.from,
                            l1,
                            l2,
                            self.list@,
                            |x: End| k >= 1 && goes_on(h, true, captured, sq as int, other as int, x) || k >= 2
                                && goes_on(h, true, captured, sq as int, other + 2, x),
                            now,
                            |x: End| k + 1 >= 1 && goes_on(h, true, captured, sq as int, other as int, x) || k + 1 >= 2
                                && goes_on(h, true, captured, sq as int, other + 2, x),
                        );
                    }
                    //@}
                }
            }
            //@{
            proof {
                let new = |x: End| turns(h, captured, sq as int, other as int, x);
                if targets == 0 {
                    grown_not(self.from, l1, new);
                } else {
                    grown_as(
                        self.from,
                        l1,
                        self.list@,
                        |x: End| 2 >= 1int && goes_on(h, true, captured, sq as int, other as int, x) || 2 >= 2int
                            && goes_on(h, true, captured, sq as int, other + 2, x),
                        new,
                    );
                }
                let is = |x: End| listed(h, captured, v, dir as int, on, i + 1, x);
                assert forall|x: End| #[trigger] is(x) == (was(x) || new(x)) by {
                    if new(x) {
                        assert(turns(h, captured, on[i] as int, 1 - dir % 2, x));
                    }
                }
                grown_twice(self.from, l0, l1, self.list@, was, new, is);
            }
            //@}
        }
        //@{
        let ghost l3 = self.list@;
        proof {
            all_listed(h, captured, v, dir as int, landings);
        }
        //@}
        if stopped {
            for sq in /*@*/it: /*@*/Bits(landings)
                //@{
                invariant
                    it.seq() == on,
                    self.sound(),
                    old(self).same(*self),
                    forall|s: u32| #[trigger] on.contains(s) <==> s < 32 && contains(landings, s as int),
                    grown(
                        self.from,
                        l3,
                        self.list@,
                        |x: End| stops(captured, on, it.index(), x),
                    ),
                //@}
            {
                //@{
                let ghost i = it.index();
                let ghost l4 = self.list@;
                assert(on.contains(sq));
                //@}
                self.emit(sq, captured, true);
                //@{
                proof {
                    let was = |x: End| stops(captured, on, i, x);
                    let is = |x: End| stops(captured, on, i + 1, x);
                    let new = |x: End| x == (End { to: sq as int, taken: captured, king: true });
                    assert forall|x: End| #[trigger] is(x) == (was(x) || new(x)) by {
                        if new(x) {
                            assert(x == (End { to: on[i] as int, taken: captured, king: true }));
                        }
                    }
                    grown_twice(self.from, l3, l4, self.list@, was, new, is);
                }
                //@}
            }
        }
        //@{
        proof {
            let all = |x: End| ends_after(h, left(h.enemy, taken), true, taken, dir as int, v, x);
            let first_part = |x: End| listed(h, captured, v, dir as int, on, on.len() as int, x);
            if stopped {
                let second = |x: End| stops(captured, on, on.len() as int, x);
                grown_twice(self.from, l0, l3, self.list@, first_part, second, all);
            } else {
                grown_as(self.from, l0, self.list@, first_part, all);
            }
        }
        //@}
    }

    /// A man has just landed on the last rank along `line`: it is a king now.
    /// The line it came from ends here, so only the other one can go on.
    fn promoted(&mut self, at: u32, line: usize, captured: u32)
        //@{
        requires
            old(self).sound(),
            line < 2,
            at == bit(first(at)),
            0 <= first(at) < 32,
            captured != 0,
            line_is_closed(old(self).hunt(0), captured, first(at), line as int),
        ensures
            old(self).found(*final(self), |e: End| finishes(old(self).hunt(0), true, captured, first(at), e)),
        decreases left(old(self).enemy, captured), 1int,
        //@}
    {
        //@{
        hide(step);
        hide(beyond);
        hide(exposed);
        hide(slides);
        hide(ends_after);
        hide(ends);
        hide(victim);
        broadcast use sets;
        let ghost h = self.hunt(0);
        let ghost l1 = self.list@;
        proof {
            assert(line ^ 1 == 1 - line) by (bit_vector)
                requires
                    line < 2,
            ;
            assert forall|e: End| #[trigger] finishes(h, true, captured, first(at), e) == if can_turn(h, captured, first(at), 1 - line) {
                turns(h, captured, first(at), 1 - line, e)
            } else {
                e == End { to: first(at), taken: captured, king: true }
            } by {
                finishes_is(h, true, captured, first(at), e);
            }
        }
        //@}
        let sq = at.trailing_zeros();
        let other = line ^ 1;
        let targets = line_entry(sq, other, self.occ).targets & self.enemy & !captured;
        //@{
        proof {
            assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(targets, t)
                == on_line(h, captured, sq as int, other as int, t) by {}
            both_ways(h, captured, sq as int, other as int, targets);
        }
        //@}
        if targets == 0 {
            return self.emit(sq, captured, true);
        }
        for dir in /*@*/it: /*@*/[other, other + 2]
            //@{
            invariant
                it.seq() == seq![other, (other + 2) as usize],
                h == self.hunt(0),
                self.sound(),
                old(self).same(*self),
                sq < 32,
                other < 2,
                forall|t: int| 0 <= t < 32 ==> #[trigger] contains(targets, t) == on_line(h, captured, sq as int, other as int, t),
                grown(
                    self.from,
                    l1,
                    self.list@,
                    |x: End| it.index() >= 1 && goes_on(h, true, captured, sq as int, other as int, x) || it.index() >= 2
                        && goes_on(h, true, captured, sq as int, other + 2, x),
                ),
            //@}
        {
            //@{
            broadcast use sets;
            let ghost k = it.index();
            let ghost l2 = self.list@;
            //@}
            let target = targets & RAY[dir][sq as usize];
            //@{
            proof {
                one_way(h, captured, sq as int, other as int, dir as int, target);
                if target != 0 {
                    victim_facts(h, true, captured, sq as int, dir as int);
                }
            }
            //@}
            if target != 0 {
                self.king(target, dir, captured);
            }
            //@{
            proof {
                let now = |x: End| goes_on(h, true, captured, sq as int, dir as int, x);
                if target == 0 {
                    grown_not(self.from, l2, now);
                } else {
                    grown_as(
                        self.from,
                        l2,
                        self.list@,
                        |x: End| ends_after(h, left(h.enemy, captured), true, captured, dir as int, first(target), x),
                        now,
                    );
                }
                grown_twice(
                    self.from,
                    l1,
                    l2,
                    self.list@,
                    |x: End| k >= 1 && goes_on(h, true, captured, sq as int, other as int, x) || k >= 2
                        && goes_on(h, true, captured, sq as int, other + 2, x),
                    now,
                    |x: End| k + 1 >= 1 && goes_on(h, true, captured, sq as int, other as int, x) || k + 1 >= 2
                        && goes_on(h, true, captured, sq as int, other + 2, x),
                );
            }
            //@}
        }
    }

    /// Continues a man standing on the single bit `at`.
    fn man<S: Side>(&mut self, at: u32, captured: u32)
        //@{
        requires
            old(self).sound(),
            at == bit(first(at)),
            0 <= first(at) < 32,
            !contains(S::PROMOTION, first(at)),
            captured != 0,
        ensures
            old(self).found(*final(self), |e: End| finishes(old(self).hunt(S::PROMOTION), false, captured, first(at), e)),
        decreases left(old(self).enemy, captured), 2int,
        //@}
    {
        //@{
        hide(step);
        hide(exposed);
        hide(slides);
        hide(ends_after);
        hide(ends);
        hide(victim);
        hide(goes_on);
        hide(finishes);
        let ghost h = self.hunt(S::PROMOTION);
        let ghost s = first(at);
        let ghost l0 = self.list@;
        proof {
            assert forall|t: int| 0 <= t < 32 && #[trigger] contains(h.enemy, t) implies contains(h.occ, t) by {
                assert(contains(self.hunt(0).enemy, t));
            }
            promotion_is_last::<S>();
            jump_facts(h, captured, s, 0);
            jump_facts(h, captured, s, 1);
            jump_facts(h, captured, s, 2);
            jump_facts(h, captured, s, 3);
            grown_not(self.from, l0, |e: End| tried(h, captured, s, 0, e));
        }
        //@}
        let targets = self.enemy & INNER & !captured;
        let empty = !self.occ;
        let mut stopped = true;
        macro_rules! jump {
            ($rotate:ident, $n:literal, $line:literal) => {
                let mid = at.$rotate($n) & targets;
                let land = mid.$rotate($n) & empty;
                if land != 0 {
                    stopped = false;
                    if land & S::PROMOTION != 0 {
                        self.promoted(land, $line, captured | mid);
                    } else {
                        self.man::<S>(land, captured | mid);
                    }
                }
            };
        }
        jump!(rotate_left, 7, 0);
        //@{
        let ghost l1 = self.list@;
        proof {
            let now = |e: End| goes_on(h, false, captured, s, 0, e);
            let land = turned(turned(bit(s), 0) & targets, 0) & empty;
            if land == 0 {
                assert forall|e: End| !#[trigger] now(e) by {
                    reveal(goes_on);
                }
                grown_not(self.from, l0, now);
            } else if land & h.last != 0 {
                grown_as(self.from, l0, l1, |e: End| finishes(plain(h), true, captured | (turned(bit(s), 0) & targets), first(land), e), now);
            } else {
                grown_as(self.from, l0, l1, |e: End| finishes(h, false, captured | (turned(bit(s), 0) & targets), first(land), e), now);
            }
            grown_twice(self.from, l0, l0, l1, |e: End| tried(h, captured, s, 0, e), now, |e: End| tried(h, captured, s, 1, e));
        }
        //@}
        jump!(rotate_left, 1, 1);
        //@{
        let ghost l2 = self.list@;
        proof {
            let now = |e: End| goes_on(h, false, captured, s, 1, e);
            let land = turned(turned(bit(s), 1) & targets, 1) & empty;
            if land == 0 {
                assert forall|e: End| !#[trigger] now(e) by {
                    reveal(goes_on);
                }
                grown_not(self.from, l1, now);
            } else if land & h.last != 0 {
                grown_as(self.from, l1, l2, |e: End| finishes(plain(h), true, captured | (turned(bit(s), 1) & targets), first(land), e), now);
            } else {
                grown_as(self.from, l1, l2, |e: End| finishes(h, false, captured | (turned(bit(s), 1) & targets), first(land), e), now);
            }
            grown_twice(self.from, l0, l1, l2, |e: End| tried(h, captured, s, 1, e), now, |e: End| tried(h, captured, s, 2, e));
        }
        //@}
        jump!(rotate_right, 7, 0);
        //@{
        let ghost l3 = self.list@;
        proof {
            let now = |e: End| goes_on(h, false, captured, s, 2, e);
            let land = turned(turned(bit(s), 2) & targets, 2) & empty;
            if land == 0 {
                assert forall|e: End| !#[trigger] now(e) by {
                    reveal(goes_on);
                }
                grown_not(self.from, l2, now);
            } else if land & h.last != 0 {
                grown_as(self.from, l2, l3, |e: End| finishes(plain(h), true, captured | (turned(bit(s), 2) & targets), first(land), e), now);
            } else {
                grown_as(self.from, l2, l3, |e: End| finishes(h, false, captured | (turned(bit(s), 2) & targets), first(land), e), now);
            }
            grown_twice(self.from, l0, l2, l3, |e: End| tried(h, captured, s, 2, e), now, |e: End| tried(h, captured, s, 3, e));
        }
        //@}
        jump!(rotate_right, 1, 1);
        //@{
        let ghost l4 = self.list@;
        proof {
            let now = |e: End| goes_on(h, false, captured, s, 3, e);
            let land = turned(turned(bit(s), 3) & targets, 3) & empty;
            if land == 0 {
                assert forall|e: End| !#[trigger] now(e) by {
                    reveal(goes_on);
                }
                grown_not(self.from, l3, now);
            } else if land & h.last != 0 {
                grown_as(self.from, l3, l4, |e: End| finishes(plain(h), true, captured | (turned(bit(s), 3) & targets), first(land), e), now);
            } else {
                grown_as(self.from, l3, l4, |e: End| finishes(h, false, captured | (turned(bit(s), 3) & targets), first(land), e), now);
            }
            grown_twice(self.from, l0, l3, l4, |e: End| tried(h, captured, s, 3, e), now, |e: End| tried(h, captured, s, 4, e));
        }
        //@}
        if stopped {
            self.emit(at.trailing_zeros(), captured, false);
        }
        //@{
        proof {
            let all = |e: End| finishes(h, false, captured, s, e);
            assert forall|e: End| #[trigger] all(e) == if stopped {
                e == End { to: s, taken: captured, king: false }
            } else {
                tried(h, captured, s, 4, e)
            } by {
                finishes_is(h, false, captured, s, e);
            }
            let some = |e: End| tried(h, captured, s, 4, e);
            if stopped {
                assert forall|e: End| !#[trigger] some(e) by {
                    reveal(goes_on);
                }
                grown_twice(self.from, l0, l4, self.list@, some, |e: End| e == End { to: s, taken: captured, king: false }, all);
            } else {
                grown_as(self.from, l0, self.list@, some, all);
            }
        }
        //@}
    }
}

/// Squares from which a man could jump, one set per direction (in the order
/// of `bitboard::step`), whether or not a man stands there.
#[inline(always)]
fn jump_origins(enemy: u32, empty: u32) -> /*@*/(r: /*@*/[u32; 4]/*@*/)/*@*/
    //@{
    ensures
        origins_are_right(r, !empty, enemy),
    //@}
{
    //@{
    hide(could_jump);
    broadcast use sets;
    //@}
    let e = enemy & INNER;
    //@{
    proof {
        let (a, b, c, d) = (rotate_right(empty, 7), rotate_right(empty, 1), rotate_left(empty, 7), rotate_left(empty, 1));
        let r = [rotate_right(e & a, 7), rotate_right(e & b, 1), rotate_left(e & c, 7), rotate_left(e & d, 1)];
        assert forall|d0: int, s: int| 0 <= d0 < 4 && 0 <= s < 32 implies #[trigger] contains(r[d0], s) == could_jump(!empty, enemy, d0, s) by {
            rotations_contain(e & a, s);
            rotations_contain(e & b, s);
            rotations_contain(e & c, s);
            rotations_contain(e & d, s);
            rotations_contain(empty, hop(d0, s));
            origin_is_right(!empty, enemy, d0, s, r[d0]);
        }
    }
    //@}
    [
        (e & empty.rotate_right(7)).rotate_right(7),
        (e & empty.rotate_right(1)).rotate_right(1),
        (e & empty.rotate_left(7)).rotate_left(7),
        (e & empty.rotate_left(1)).rotate_left(1),
    ]
}

#[inline(always)]
fn union(sets: [u32; 4]) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
    //@{
    ensures
        r == union_of(sets),
        forall|s: int| 0 <= s < 32 ==> #[trigger] contains(r, s) == (contains(sets[0], s) || contains(sets[1], s) || contains(sets[2], s)
            || contains(sets[3], s)),
    //@}
{
    //@{
    broadcast use crate::lemmas::sets;
    //@}
    sets[0] | sets[1] | sets[2] | sets[3]
}

//@{
/// What `king_targets` finds.
spec fn targets_are_right(x: u32, h: Hunt, s: int) -> bool {
    &&& forall|t: int| 0 <= t < 32 ==> #[trigger] contains(x, t) == (on_line(h, 0, s, 0, t) || on_line(h, 0, s, 1, t))
    &&& (x != 0) == can_jump(h, true, 0, s)
}

proof fn two_entries(x: LineEntry, y: LineEntry, occ: u32, enemy: u32, s: int)
    requires
        0 <= s < 32,
        entry_is_right(x, s, 0, occ),
        entry_is_right(y, s, 1, occ),
    ensures
        targets_are_right((x.targets | y.targets) & enemy, Hunt { occ: occ & !bit(s), enemy, last: 0 }, s),
{
    hide(step);
    hide(exposed);
    hide(slides);
    broadcast use sets;
    self_unseen(occ, 0, s);
    self_unseen(occ, 1, s);
    self_unseen(occ, 2, s);
    self_unseen(occ, 3, s);
    let h = Hunt { occ: occ & !bit(s), enemy, last: 0 };
    let r = (x.targets | y.targets) & enemy;
    both_ways(h, 0, s, 0, x.targets & enemy);
    both_ways(h, 0, s, 1, y.targets & enemy);
    empty_set(r);
    empty_set(x.targets & enemy);
    empty_set(y.targets & enemy);
    assert(forall|t: int| #![trigger contains(r, t)] #![trigger contains(x.targets & enemy, t)] #![trigger contains(y.targets & enemy, t)]
        0 <= t < 32 ==> contains(r, t) == (contains(x.targets & enemy, t) || contains(y.targets & enemy, t)));
}

//@}
/// Enemy pieces a king on `sq` can jump right now.
#[inline(always)]
fn king_targets(sq: u32, occ: u32, enemy: u32) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
    //@{
    requires
        sq < 32,
    ensures
        targets_are_right(r, Hunt { occ: occ & !bit(sq as int), enemy, last: 0 }, sq as int),
    //@}
{
    //@{
    hide(targets_are_right);
    proof {
        assert forall|x: LineEntry, y: LineEntry| #[trigger] entry_is_right(x, sq as int, 0, occ) && #[trigger] entry_is_right(
            y, sq as int, 1, occ) implies targets_are_right((x.targets | y.targets) & enemy, Hunt {
            occ: occ & !bit(sq as int), enemy, last: 0 }, sq as int) by {
            two_entries(x, y, occ, enemy, sq as int);
        }
    }
    //@}
    (line_entry(sq, 0, occ).targets | line_entry(sq, 1, occ).targets) & enemy
}

/// Offsets from the landing square back to the captured piece and to the
/// origin, modulo 32, by direction.
const JUMP_OFFSETS: [(u32, u32); 4] = [(25, 18), (31, 30), (7, 14), (1, 2)];

//@{
/// `m` is the move that ends right after the first jump in direction `d` to `t`.
spec fn single_jump(m: Move, d: int, t: int) -> bool {
    well_formed(m, true) && act(m) == (Act { from: origin(d, t), end: End { to: t, taken: bit(unhop(d, t)), king: false } })
}

spec fn single_jumps(table: [Move; 128], n: int) -> bool {
    forall|i: int| 0 <= i < n ==> single_jump(#[trigger] table[i], i / 32, i % 32)
}

proof fn offsets_lead_back(d: int, t: u32)
    requires
        0 <= d < 4,
        t < 32,
    ensures
        (t + JUMP_OFFSETS[d].0) % 32 == unhop(d, t as int),
        (t + JUMP_OFFSETS[d].1) % 32 == origin(d, t as int),
{
    assert(d == 0 || d == 1 || d == 2 || d == 3);
}

//@}
/// Jumps of men that end at once, by direction and landing square.
/*@*/exec /*@*/static SINGLE_JUMPS: [Move; 128]/*@*/
    ensures
        single_jumps(SINGLE_JUMPS, 128),
/*@*//*+ = */{
    let mut table = [Move::NONE; 128];
    let mut i = 0;
    while i < 128
        //@{
        invariant
            i <= 128,
            single_jumps(table, i as int),
        decreases 128 - i,
        //@}
    {
        //@{
        proof {
            offsets_lead_back(i as int / 32, (i % 32) as u32);
        }
        //@}
        let (to, (over, back)) = (i % 32, JUMP_OFFSETS[i as usize / 32]);
        table[i as usize] = Move::new((to + back) % 32, to, 1 << ((to + over) % 32), false, true);
        //@{
        proof {
            let m = table[i as int];
            let (d, t) = (i as int / 32, i as int % 32);
            assert(well_formed(m, true));
            assert((to + back) % 32 == origin(d, t) && 1u32 << ((to + over) % 32) == bit(unhop(d, t)));
            assert(single_jump(m, d, t));
        }
        //@}
        i += 1;
    }
    table
}/*+;*/

//@{
spec fn ray_is_right(ray: [u32; 32], d: int) -> bool {
    forall|s: int, t: int| 0 <= s < 32 && 0 <= t < 32 ==> #[trigger] contains(ray[s], t) == beyond(d, s, t)
}

//@}
#[inline(never)]
fn king_captures(from: u32, targets: u32, enemy: u32, occ: u32, list: &mut MoveList)
    //@{
    requires
        from < 32,
        targets_are_right(targets, Hunt { occ: occ & !bit(from as int), enemy, last: 0 }, from as int),
        sound(Hunt { occ: occ & !bit(from as int), enemy, last: 0 }),
    ensures
        grown(
            from,
            old(list)@,
            final(list)@,
            |e: End| finishes(Hunt { occ: occ & !bit(from as int), enemy, last: 0 }, true, 0, from as int, e),
        ),
    //@}
{
    //@{
    hide(step);
    hide(beyond);
    hide(exposed);
    hide(slides);
    hide(ends_after);
    hide(ends);
    hide(goes_on);
    let ghost h = Hunt { occ: occ & !bit(from as int), enemy, last: 0 };
    let ghost s = from as int;
    let ghost l0 = list@;
    let ghost so_far = |i: int| |e: End| exists|d: int| 0 <= d < i && #[trigger] goes_on(h, true, 0, s, d, e);
    proof {
        grown_not(from, l0, so_far(0));
    }
    //@}
    let mut seq = Sequence::new(from, occ, enemy, list);
    //@{
    let ghost seq0 = seq;
    //@}
    for (dir, rays) in /*@*/it: /*@*/RAY.iter().enumerate()
        //@{
        invariant
            it.seq().len() == 4,
            forall|i: int| 0 <= i < 4 ==> (#[trigger] it.seq()[i]).0 == i && ray_is_right(*it.seq()[i].1, i),
            seq.sound(),
            seq.hunt(0) == h,
            h.enemy == enemy,
            seq.from == from,
            from < 32,
            s == from,
            targets_are_right(targets, h, s),
            seq0.same(seq),
            grown(from, l0, seq.list@, so_far(it.index())),
            so_far == |i: int| |e: End| exists|d: int| 0 <= d < i && #[trigger] goes_on(h, true, 0, s, d, e),
        //@}
    {
        //@{
        broadcast use sets;
        let ghost l1 = seq.list@;
        let ghost d = dir as int;
        assert(ray_is_right(*rays, d));
        //@}
        let target = targets & rays[from as usize];
        //@{
        proof {
            assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(target, t) == (on_line(h, 0, s, d % 2, t) && beyond(d, s, t)) by {
                if beyond(d, s, t) && on_line(h, 0, s, 1 - d % 2, t) {
                    let x = if exposed(h.occ, 1 - d % 2, s) == Some(t) { 1 - d % 2 } else { 3 - d % 2 };
                    exposed_facts(h.occ, x, s);
                    one_direction(d, x, s, t);
                }
            }
            one_way(h, 0, s, d % 2, d, target);
            if target != 0 {
                victim_facts(h, true, 0, s, d);
            }
        }
        //@}
        if target != 0 {
            seq.king(target, dir, 0);
        }
        //@{
        proof {
            let now = |e: End| goes_on(h, true, 0, s, d, e);
            assert(forall|e: End| #[trigger] now(e) == (target != 0 && ends_after(h, left(enemy, 0), true, 0, d, first(target), e))) by {
                reveal(goes_on);
            }
            if target == 0 {
                grown_not(from, l1, now);
            } else {
                grown_as(from, l1, seq.list@, |e: End| ends_after(h, left(enemy, 0), true, 0, d, first(target), e), now);
            }
            assert forall|e: End| #[trigger] so_far(d + 1)(e) == (so_far(d)(e) || now(e)) by {
                if so_far(d + 1)(e) {
                    let x = choose|x: int| 0 <= x < d + 1 && #[trigger] goes_on(h, true, 0, s, x, e);
                    assert(x == d || x < d);
                }
                if now(e) {
                    assert(goes_on(h, true, 0, s, d, e));
                }
            }
            grown_twice(from, l0, l1, seq.list@, so_far(d), now, so_far(d + 1));
        }
        //@}
    }
    //@{
    proof {
        let all = |e: End| finishes(h, true, 0, s, e);
        assert forall|e: End| #[trigger] all(e) == so_far(4)(e) by {
            finishes_is(h, true, 0, s, e);
            if can_jump(h, true, 0, s) {
                if so_far(4)(e) {
                    let x = choose|x: int| 0 <= x < 4 && #[trigger] goes_on(h, true, 0, s, x, e);
                    assert(x == 0 || x == 1 || x == 2 || x == 3);
                }
            } else {
                assert forall|x: int| 0 <= x < 4 implies !#[trigger] goes_on(h, true, 0, s, x, e) by {
                    reveal(goes_on);
                    assert(x == 0 || x == 1 || x == 2 || x == 3);
                }
            }
        }
        grown_as(from, l0, seq.list@, so_far(4), all);
    }
    //@}
}

//@{
/// A jump that lands on `t` may be more than a single one.
spec fn further(b: Pieces, white: bool, t: int) -> bool {
    ||| could_jump(occupied(b), own(b, !white), 0, t)
    ||| could_jump(occupied(b), own(b, !white), 1, t)
    ||| could_jump(occupied(b), own(b, !white), 2, t)
    ||| could_jump(occupied(b), own(b, !white), 3, t)
    ||| contains(promotion(white), t)
}

/// Captures of men whose first jump goes in one of the first `n` directions; all, or those that single jumps do not cover.
spec fn some_men(b: Pieces, white: bool, all: bool, n: int, a: Act) -> bool {
    exists|d: int, t: int| 0 <= d < n && 0 <= t < 32 && #[trigger] man_move(b, white, d, t, a) && (all || further(b, white, t))
}

/// Captures of men that land first on one of the first `n` squares of `on`.
spec fn some_landings(b: Pieces, white: bool, d: int, on: Seq<u32>, n: int, a: Act) -> bool {
    exists|j: int| 0 <= j < n && man_move(b, white, d, #[trigger] on[j] as int, a)
}

/// The jumps that are in `all` and no longer in `left`, both being sets of 32 squares for each direction.
spec fn some_jumps(b: Pieces, white: bool, all: u128, left: u128, a: Act) -> bool {
    exists|i: int| 0 <= i < 128 && contains128(all, i) && !contains128(left, i) && #[trigger] man_move(b, white, i / 32, i % 32, a)
}

proof fn adds_twice(a: Seq<Move>, b: Seq<Move>, c: Seq<Move>, p: spec_fn(Act) -> bool, q: spec_fn(Act) -> bool, r: spec_fn(Act) -> bool)
    requires
        adds(a, b, true, p),
        adds(b, c, true, q),
        forall|x: Act| #[trigger] r(x) == (p(x) || q(x)),
    ensures
        adds(a, c, true, r),
{
}

proof fn adds_as(a: Seq<Move>, b: Seq<Move>, p: spec_fn(Act) -> bool, q: spec_fn(Act) -> bool)
    requires
        adds(a, b, true, p),
        forall|x: Act| #[trigger] q(x) == p(x),
    ensures
        adds(a, b, true, q),
{
}

proof fn adds_not(a: Seq<Move>, p: spec_fn(Act) -> bool)
    requires
        forall|x: Act| !#[trigger] p(x),
    ensures
        adds(a, a, true, p),
{
}

proof fn adds_one(a: Seq<Move>, m: Move, p: spec_fn(Act) -> bool)
    requires
        well_formed(m, true),
        forall|x: Act| #[trigger] p(x) == (x == act(m)),
    ensures
        adds(a, a.push(m), true, p),
{
    pushed(a, m);
    assert forall|n: Move| #[trigger] a.push(m).contains(n) <==> a.contains(n) || (well_formed(n, true) && p(act(n))) by {
        if well_formed(n, true) && p(act(n)) {
            act_is_one(m, n, true);
        }
    }
}

/// `men_captures` knows where the men can land.
proof fn landings_are(b: Pieces, white: bool, men: u32, origins: [u32; 4])
    requires
        men == own(b, white) & !b.kings,
        origins_are_right(origins, occupied(b), own(b, !white)),
    ensures
        ({
            let l = landing_sets(men, origins);
            forall|d: int, t: int| 0 <= d < 4 && 0 <= t < 32 ==> #[trigger] contains(l[d], t) == jumps_to(b, white, d, t)
        }),
{
    hide(could_jump);
    broadcast use sets;
    let l = landing_sets(men, origins);
    assert forall|d: int, t: int| 0 <= d < 4 && 0 <= t < 32 implies #[trigger] contains(l[d], t) == jumps_to(b, white, d, t) by {
        rotations_contain(men & origins[d], t);
        let s = origin(d, t);
        assert(contains(origins[d], s) == could_jump(occupied(b), own(b, !white), d, s));
        assert(d == 0 || d == 1 || d == 2 || d == 3);
    }
}

spec fn landing_sets(men: u32, origins: [u32; 4]) -> [u32; 4] {
    [
        rotate_left(men & origins[0], 14),
        rotate_left(men & origins[1], 2),
        rotate_right(men & origins[2], 14),
        rotate_right(men & origins[3], 2),
    ]
}

spec fn union_of(sets: [u32; 4]) -> u32 {
    sets[0] | sets[1] | sets[2] | sets[3]
}

/// One direction is done when all its landing squares are.
proof fn one_more_direction(b: Pieces, w: bool, all: bool, d: int, landings: u32, continues: u32, a: Act)
    requires
        0 <= d < 4,
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(landings, t) == jumps_to(b, w, d, t),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(continues, t) == further(b, w, t),
    ensures
        ({
            let short = elements(landings & !continues);
            let long = elements(landings & continues);
            some_men(b, w, all, d + 1, a) == (some_men(b, w, all, d, a) || all && some_landings(b, w, d, short, short.len() as int, a)
                || some_landings(b, w, d, long, long.len() as int, a))
        }),
{
    hide(jumps_to);
    hide(further);
    hide(finishes);
    broadcast use sets;
    let short = elements(landings & !continues);
    let long = elements(landings & continues);
    elements_are(landings & !continues);
    elements_are(landings & continues);
    if some_men(b, w, all, d + 1, a) {
        let (x, t) = choose|x: int, t: int| 0 <= x < d + 1 && 0 <= t < 32 && #[trigger] man_move(b, w, x, t, a) && (all || further(b, w, t));
        if x == d {
            assert(contains(landings, t));
            if further(b, w, t) {
                assert(contains(continues, t));
                assert(long.contains(t as u32));
                let j = choose|j: int| 0 <= j < long.len() && long[j] == t as u32;
                assert(man_move(b, w, d, long[j] as int, a));
            } else {
                assert(!contains(continues, t));
                assert(short.contains(t as u32));
                let j = choose|j: int| 0 <= j < short.len() && short[j] == t as u32;
                assert(man_move(b, w, d, short[j] as int, a));
            }
        }
    }
    if all && some_landings(b, w, d, short, short.len() as int, a) {
        let j = choose|j: int| 0 <= j < short.len() && man_move(b, w, d, #[trigger] short[j] as int, a);
        assert(short.contains(short[j]));
    }
    if some_landings(b, w, d, long, long.len() as int, a) {
        let j = choose|j: int| 0 <= j < long.len() && man_move(b, w, d, #[trigger] long[j] as int, a);
        assert(long.contains(long[j]));
        assert(contains(continues, long[j] as int));
    }
}

/// The four sets put into one number.
proof fn packed(b: Pieces, w: bool, all: [u32; 4], every: u128)
    requires
        every == (((0u128 << 32u32 | all[3] as u128) << 32u32 | all[2] as u128) << 32u32 | all[1] as u128) << 32u32 | all[0] as u128,
        forall|d: int, t: int| 0 <= d < 4 && 0 <= t < 32 ==> #[trigger] contains(all[d], t) == jumps_to(b, w, d, t),
    ensures
        forall|i: int| 0 <= i < 128 ==> #[trigger] contains128(every, i) == jumps_to(b, w, i / 32, i % 32),
{
    hide(jumps_to);
    four_in_one(all[0], all[1], all[2], all[3], every);
    assert forall|i: int| 0 <= i < 128 implies #[trigger] contains128(every, i) == jumps_to(b, w, i / 32, i % 32) by {
        let (d, t) = (i / 32, i % 32);
        assert(d == 0 || d == 1 || d == 2 || d == 3);
        assert(i == 32 * d + t);
        assert(contains(all[0], t) == contains128(every, t) && contains(all[1], t) == contains128(every, 32 + t)
            && contains(all[2], t) == contains128(every, 64 + t) && contains(all[3], t) == contains128(every, 96 + t));
        assert(contains(all[d], t) == contains128(every, i));
    }
}

/// The next single jump.
proof fn one_more_jump(b: Pieces, w: bool, every: u128, before: u128, m: Move, l0: Seq<Move>, l1: Seq<Move>)
    requires
        fine(b),
        before != 0,
        forall|i: int| 0 <= i < 128 ==> #[trigger] contains128(every, i) == jumps_to(b, w, i / 32, i % 32),
        forall|i: int| 0 <= i < 128 && #[trigger] contains128(every, i) ==> !further(b, w, i % 32),
        forall|i: int| 0 <= i < 128 && #[trigger] contains128(before, i) ==> contains128(every, i),
        ({
            let i = u128_trailing_zeros(before) as int;
            i < 128 ==> single_jump(m, i / 32, i % 32)
        }),
        adds(l0, l1, true, |a: Act| some_jumps(b, w, every, before, a)),
    ensures
        ({
            let after = before & (before - 1) as u128;
            &&& u128_trailing_zeros(before) < 128
            &&& after < before
            &&& forall|i: int| 0 <= i < 128 && #[trigger] contains128(after, i) ==> contains128(every, i)
            &&& adds(l0, l1.push(m), true, |a: Act| some_jumps(b, w, every, after, a))
        }),
{
    hide(jumps_to);
    hide(further);
    hide(man_move);
    let after = before & (before - 1) as u128;
    let i = u128_trailing_zeros(before) as int;
    without_first_128(before);
    let (d, t) = (i / 32, i % 32);
    assert(contains128(every, i));
    let was = |a: Act| some_jumps(b, w, every, before, a);
    let new = |a: Act| man_move(b, w, d, t, a);
    let is = |a: Act| some_jumps(b, w, every, after, a);
    assert forall|a: Act| #[trigger] new(a) == (a == act(m)) by {
        reveal(further);
        ends_at_once(b, w, d, t, a);
    }
    adds_one(l1, m, new);
    assert forall|a: Act| #[trigger] is(a) == (was(a) || new(a)) by {}
    adds_twice(l0, l1, l1.push(m), was, new, is);
}

proof fn no_more_jumps(b: Pieces, w: bool, every: u128, l0: Seq<Move>, l1: Seq<Move>)
    requires
        forall|i: int| 0 <= i < 128 ==> #[trigger] contains128(every, i) == jumps_to(b, w, i / 32, i % 32),
        adds(l0, l1, true, |a: Act| some_jumps(b, w, every, 0, a)),
    ensures
        adds(l0, l1, true, |a: Act| some_men(b, w, true, 4, a)),
{
    hide(jumps_to);
    hide(finishes);
    zero_contains_128(0);
    let all_men = |a: Act| some_men(b, w, true, 4, a);
    let found = |a: Act| some_jumps(b, w, every, 0, a);
    assert forall|a: Act| #[trigger] all_men(a) == found(a) by {
        if all_men(a) {
            let (d, t) = choose|d: int, t: int| 0 <= d < 4 && 0 <= t < 32 && #[trigger] man_move(b, w, d, t, a) && (true || further(b, w, t));
            let i = 32 * d + t;
            assert(i / 32 == d && i % 32 == t);
            assert(contains128(every, i));
        }
    }
    adds_as(l0, l1, found, all_men);
}

/// The numbers that `men_captures` calculates from a landing square.
proof fn origin_is(d: int, to: u32)
    requires
        0 <= d < 4,
        to < 32,
    ensures
        ({
            let mid = (to + JUMP_OFFSETS[d].0) as u32;
            let from = (to + JUMP_OFFSETS[d].1) as u32;
            &&& 1u32 << (mid % 32) == bit(unhop(d, to as int))
            &&& from & 31 == origin(d, to as int)
            &&& from & 31 < 32
            &&& 0 <= unhop(d, to as int) < 32
        }),
{
    offsets_lead_back(d, to);
    let from = (to + JUMP_OFFSETS[d].1) as u32;
    assert(from & 31 == from % 32) by (bit_vector);
    assert(d == 0 || d == 1 || d == 2 || d == 3);
}

//@}
/// Captures by men. The first jump is done for all men at once, and so is the
/// question whether it can continue: the only square the jump vacates is the
/// origin, and from the landing square the origin is reachable only over the
/// piece just captured. So `origins` of the unchanged board is exact here, and
/// only real multi-jumps and promotions need the recursive search.
#[inline(never)]
//@{
#[verifier::loop_isolation(false)]
//@}
fn men_captures<S: Side, const LIST: bool>(
    /*@*/Ghost(b): Ghost<Pieces>,/*@*/
    men: u32,
    origins: [u32; 4],
    enemy: u32,
    occ: u32,
    list: &mut MoveList,
) -> u32
    //@{
    requires
        fine(b),
        men == own(b, S::WHITE) & !b.kings,
        enemy == own(b, !S::WHITE),
        occ == occupied(b),
        origins_are_right(origins, occ, enemy),
    ensures
        adds(old(list)@, final(list)@, true, |a: Act| some_men(b, S::WHITE, LIST, 4, a)),
    //@}
{
    //@{
    hide(could_jump);
    hide(finishes);
    hide(step);
    hide(man_move);
    hide(jumps_to);
    hide(further);
    hide(unhop);
    hide(sound);
    hide(line_is_closed);
    broadcast use sets;
    let ghost l0 = list@;
    let ghost w = S::WHITE;
    proof {
        side_is::<S>();
    }
    //@}
    let continues = union(origins) | S::PROMOTION;
    let landings = [
        (men & origins[0]).rotate_left(14),
        (men & origins[1]).rotate_left(2),
        (men & origins[2]).rotate_right(14),
        (men & origins[3]).rotate_right(2),
    ];
    //@{
    let ghost all = landings;
    proof {
        landings_are(b, w, men, origins);
        assert(all =~= landing_sets(men, origins));
        assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(continues, t) == further(b, w, t) by {
            reveal(further);
            assert(contains(origins[0], t) == could_jump(occ, enemy, 0, t));
            assert(contains(origins[1], t) == could_jump(occ, enemy, 1, t));
            assert(contains(origins[2], t) == could_jump(occ, enemy, 2, t));
            assert(contains(origins[3], t) == could_jump(occ, enemy, 3, t));
        }
    }
    //@}
    if LIST && union(landings) & continues == 0 {
        // Single jumps only, and most often a single one: a loop for every
        // direction would mispredict which of them it is.
        let mut jumps = landings.iter().rev().fold(0, |set/*@*/: u128/*@*/, &l/*@*/: &u32/*@*/| /*@*/-> (r: u128)
            ensures
                r == set << 32u32 | l as u128,
        {/*@*/ set << 32 | l as u128 /*@*/}/*@*/);
        //@{
        let ghost every = jumps;
        proof {
            let items = landings@.as_ref().reverse();
            assert(items[0] == all[3] && items[1] == all[2] && items[2] == all[1] && items[3] == all[0]);
            assert(exists|x: Seq<u128>| #![trigger x.len()] x.len() == 5 && x[0] == 0 && x[1] == x[0] << 32u32 | all[3] as u128
                && x[2] == x[1] << 32u32 | all[2] as u128 && x[3] == x[2] << 32u32 | all[1] as u128
                && x[4] == x[3] << 32u32 | all[0] as u128 && x.last() == jumps);
            packed(b, w, all, every);
            empty_set(union_of(all) & continues);
            assert forall|i: int| 0 <= i < 128 && #[trigger] contains128(every, i) implies !further(b, w, i % 32) by {
                let (d, t) = (i / 32, i % 32);
                assert(contains(all[d], t));
                assert(d == 0 || d == 1 || d == 2 || d == 3);
                assert(!contains(union_of(all) & continues, t));
            }
            adds_not(l0, |a: Act| some_jumps(b, w, every, jumps, a));
        }
        //@}
        while jumps != 0
            //@{
            invariant
                forall|i: int| 0 <= i < 128 && #[trigger] contains128(jumps, i) ==> contains128(every, i),
                adds(l0, list@, true, |a: Act| some_jumps(b, w, every, jumps, a)),
            decreases jumps,
            //@}
        {
            //@{
            let ghost before = jumps;
            let ghost l1 = list@;
            proof {
                without_first_128(jumps);
            }
            //@}
            list.push(SINGLE_JUMPS[jumps.trailing_zeros() as usize % 128]);
            jumps &= jumps - 1;
            //@{
            proof {
                one_more_jump(b, w, every, before, list@.last(), l0, l1);
            }
            //@}
        }
        //@{
        proof {
            no_more_jumps(b, w, every, l0, list@);
        }
        //@}
        return 0;
    }
    let mut counted = 0;
    //@{
    proof {
        adds_not(l0, |a: Act| some_men(b, w, LIST, 0, a));
    }
    //@}
    for (dir, (landings, (over, back))) in /*@*/it: /*@*/landings.into_iter().zip(JUMP_OFFSETS).enumerate()
        //@{
        invariant
            it.seq().len() == 4,
            forall|i: int| 0 <= i < 4 ==> #[trigger] it.seq()[i] == (i as usize, (all[i], JUMP_OFFSETS[i])),
            counted <= 32 * it.index(),
            adds(l0, list@, true, |a: Act| some_men(b, w, LIST, it.index(), a)),
        //@}
    {
        //@{
        let ghost d = dir as int;
        let ghost l1 = list@;
        assert(landings == all[d]);
        //@}
        let ends = landings & !continues;
        //@{
        let ghost short = elements(ends);
        proof {
            elements_are(ends);
        }
        //@}
        if LIST {
            //@{
            proof {
                adds_not(l1, |a: Act| some_landings(b, w, d, short, 0, a));
            }
            //@}
            for to in /*@*/it1: /*@*/Bits(ends)
                //@{
                invariant
                    it1.seq() == short,
                    adds(l1, list@, true, |a: Act| some_landings(b, w, d, short, it1.index(), a)),
                //@}
            {
                //@{
                let ghost i = it1.index();
                let ghost l2 = list@;
                proof {
                    assert(short.contains(to));
                    origin_is(d, to);
                    assert(contains(all[d], to as int) && !further(b, w, to as int));
                    assert forall|a: Act| man_move(b, w, d, to as int, a) == (a == Act { from: origin(d, to as int), end: End {
                        to: to as int, taken: bit(unhop(d, to as int)), king: false } }) by {
                        reveal(further);
                        ends_at_once(b, w, d, to as int, a);
                    }
                }
                //@}
                let mid = 1u32.wrapping_shl(to.wrapping_add(over));
                let from = to.wrapping_add(back) & 31;
                list.push(Move::new(from, to, mid, false, true));
                //@{
                proof {
                    let was = |a: Act| some_landings(b, w, d, short, i, a);
                    let new = |a: Act| man_move(b, w, d, to as int, a);
                    let is = |a: Act| some_landings(b, w, d, short, i + 1, a);
                    let m = list@.last();
                    assert(well_formed(m, true));
                    assert(mid == bit(unhop(d, to as int)) && from == origin(d, to as int));
                    assert(act(m) == (Act { from: origin(d, to as int), end: End { to: to as int, taken: bit(unhop(d, to as int)), king: false } }));
                    adds_one(l2, m, new);
                    assert forall|a: Act| #[trigger] is(a) == (was(a) || new(a)) by {
                        if new(a) {
                            assert(man_move(b, w, d, short[i] as int, a));
                        }
                    }
                    adds_twice(l1, l2, list@, was, new, is);
                }
                //@}
            }
        } else {
            counted += ends.count_ones();
        }
        //@{
        let ghost l3 = list@;
        let ghost long = elements(landings & continues);
        proof {
            elements_are(landings & continues);
            adds_not(l3, |a: Act| some_landings(b, w, d, long, 0, a));
            if !LIST {
                adds_not(l1, |a: Act| LIST && some_landings(b, w, d, short, short.len() as int, a));
            } else {
                adds_as(l1, l3, |a: Act| some_landings(b, w, d, short, short.len() as int, a),
                    |a: Act| LIST && some_landings(b, w, d, short, short.len() as int, a));
            }
        }
        //@}
        for to in /*@*/it2: /*@*/Bits(landings & continues)
            //@{
            invariant
                it2.seq() == long,
                adds(l3, list@, true, |a: Act| some_landings(b, w, d, long, it2.index(), a)),
            //@}
        {
            //@{
            let ghost i = it2.index();
            let ghost l4 = list@;
            let ghost t = to as int;
            let ghost h = hunt(b, w, origin(d, t));
            proof {
                assert(long.contains(to));
                origin_is(d, to);
                assert(contains(all[d], t));
                goes_on_well(b, w, d, t);
                first_of_bit(t);
                assert(dir & 1 == dir % 2) by (bit_vector);
            }
            //@}
            let mid = 1u32.wrapping_shl(to.wrapping_add(over));
            let from = to.wrapping_add(back) & 31;
            let mut seq = Sequence::new(from, occ, enemy, list);
            //@{
            assert(seq.hunt(0) == plain(h) && seq.hunt(S::PROMOTION) == h);
            assert(seq.sound()) by {
                reveal(sound);
            }
            proof {
                let x = h.last >> to;
                assert(x & 1 == 0 || x & 1 == 1) by (bit_vector);
                assert(contains(h.last, t) == ((S::PROMOTION >> to) & 1 != 0));
                assert(1u32 << to == bit(t));
                assert((dir & 1) as int == d % 2);
                assert(contains(h.last, t) ==> line_is_closed(seq.hunt(0), mid, t, (dir & 1) as int));
            }
            //@}
            if (S::PROMOTION >> to) & 1 != 0 {
                seq.promoted(1 << to, dir & 1, mid);
            } else {
                seq.man::<S>(1 << to, mid);
            }
            //@{
            proof {
                let was = |a: Act| some_landings(b, w, d, long, i, a);
                let new = |a: Act| man_move(b, w, d, t, a);
                let is = |a: Act| some_landings(b, w, d, long, i + 1, a);
                assert forall|a: Act| #[trigger] new(a) == (a.from == from && finishes(h, contains(h.last, t), mid, t, a.end)) by {
                    reveal(man_move);
                }
                if contains(h.last, t) {
                    adds_as(l4, list@, |a: Act| a.from == from && finishes(plain(h), true, mid, t, a.end), new);
                } else {
                    adds_as(l4, list@, |a: Act| a.from == from && finishes(h, false, mid, t, a.end), new);
                }
                assert forall|a: Act| #[trigger] is(a) == (was(a) || new(a)) by {
                    if new(a) {
                        assert(man_move(b, w, d, long[i] as int, a));
                    }
                }
                adds_twice(l3, l4, list@, was, new, is);
            }
            //@}
        }
        //@{
        proof {
            let was = |a: Act| some_men(b, w, LIST, d, a);
            let p = |a: Act| LIST && some_landings(b, w, d, short, short.len() as int, a);
            let q = |a: Act| some_landings(b, w, d, long, long.len() as int, a);
            let both = |a: Act| p(a) || q(a);
            let is = |a: Act| some_men(b, w, LIST, d + 1, a);
            adds_twice(l1, l3, list@, p, q, both);
            assert forall|a: Act| #[trigger] is(a) == (was(a) || both(a)) by {
                one_more_direction(b, w, LIST, d, all[d], continues, a);
            }
            adds_twice(l0, l1, list@, was, both, is);
        }
        //@}
    }
    counted
}

//@{
/// Captures of kings that stand on the squares `on`.
spec fn some_kings(b: Pieces, white: bool, on: Seq<u32>, n: int, a: Act) -> bool {
    exists|j: int| 0 <= j < n && king_move(b, white, #[trigger] on[j] as int, a)
}

spec fn some_start(b: Pieces, white: bool, on: Seq<u32>, n: int) -> bool {
    exists|j: int| 0 <= j < n && can_start(b, white, #[trigger] on[j] as int)
}

/// What `king_targets` sees is what the rules say.
proof fn king_starts(b: Pieces, w: bool, s: int, targets: u32)
    requires
        fine(b),
        0 <= s < 32,
        contains(own(b, w), s),
        contains(b.kings, s),
        targets_are_right(targets, Hunt { occ: occupied(b) & !bit(s), enemy: own(b, !w), last: 0 }, s),
    ensures
        (targets != 0) == can_start(b, w, s),
        sound(Hunt { occ: occupied(b) & !bit(s), enemy: own(b, !w), last: 0 }),
        forall|a: Act| #[trigger] king_move(b, w, s, a) == (a.from == s && finishes(
            Hunt { occ: occupied(b) & !bit(s), enemy: own(b, !w), last: 0 }, true, 0, s, a.end)),
        targets == 0 ==> forall|a: Act| !#[trigger] king_move(b, w, s, a),
{
    hide(exposed);
    hide(step);
    hide(slides);
    let h = hunt(b, w, s);
    let g = Hunt { occ: occupied(b) & !bit(s), enemy: own(b, !w), last: 0 };
    assert(g == plain(h));
    hunts_are_sound(b, w, s);
    assert(sound(g)) by {
        assert forall|t: int| 0 <= t < 32 && #[trigger] contains(g.enemy, t) implies contains(g.occ, t) by {
            assert(contains(h.enemy, t));
        }
    }
    assert(forall|d: int| #[trigger] victim(h, true, 0, s, d) == victim(g, true, 0, s, d));
    assert(can_jump(h, true, 0, s) == can_jump(g, true, 0, s)) by {
        assert(victim(h, true, 0, s, 0) == victim(g, true, 0, s, 0));
        assert(victim(h, true, 0, s, 1) == victim(g, true, 0, s, 1));
        assert(victim(h, true, 0, s, 2) == victim(g, true, 0, s, 2));
        assert(victim(h, true, 0, s, 3) == victim(g, true, 0, s, 3));
    }
    assert forall|a: Act| #[trigger] king_move(b, w, s, a) == (a.from == s && finishes(g, true, 0, s, a.end)) by {
        kings_need_no_last(h, left(h.enemy, 0), 0, s, a.end);
    }
    if targets == 0 {
        assert forall|a: Act| !#[trigger] king_move(b, w, s, a) by {
            finishes_is(h, true, 0, s, a.end);
        }
    }
}

/// Whether some man can capture.
proof fn men_start(b: Pieces, w: bool, men: u32, origins: [u32; 4], any: u32)
    requires
        fine(b),
        men == own(b, w) & !b.kings,
        origins_are_right(origins, occupied(b), own(b, !w)),
        forall|s: int| 0 <= s < 32 ==> #[trigger] contains(any, s) == (contains(origins[0], s) || contains(origins[1], s)
            || contains(origins[2], s) || contains(origins[3], s)),
    ensures
        (men & any != 0) == exists|s: int| #[trigger] can_start(b, w, s) && !contains(b.kings, s),
        men & any == 0 ==> forall|a: Act| !#[trigger] some_men(b, w, true, 4, a),
{
    hide(could_jump);
    hide(can_jump);
    broadcast use sets;
    let (occ, enemy) = (occupied(b), own(b, !w));
    empty_set(men & any);
    assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(men & any, s) == (can_start(b, w, s) && !contains(b.kings, s)) by {
        assert(contains(origins[0], s) == could_jump(occ, enemy, 0, s));
        assert(contains(origins[1], s) == could_jump(occ, enemy, 1, s));
        assert(contains(origins[2], s) == could_jump(occ, enemy, 2, s));
        assert(contains(origins[3], s) == could_jump(occ, enemy, 3, s));
        if contains(own(b, w), s) && !contains(b.kings, s) {
            can_start_is(b, w, s);
        }
    }
    assert forall|s: int| #[trigger] can_start(b, w, s) && !contains(b.kings, s) implies men & any != 0 by {
        assert(contains(men & any, s));
    }
    if men & any == 0 {
        assert forall|a: Act| !#[trigger] some_men(b, w, true, 4, a) by {
            if some_men(b, w, true, 4, a) {
                let (d, t) = choose|d: int, t: int| 0 <= d < 4 && 0 <= t < 32 && #[trigger] man_move(b, w, d, t, a) && (true || further(b, w, t));
                let s = origin(d, t);
                can_start_is(b, w, s);
                assert(d == 0 || d == 1 || d == 2 || d == 3);
                assert(contains(men & any, s));
            }
        }
    }
}

/// Men and kings together are all.
proof fn all_captures(b: Pieces, w: bool, a: Act)
    requires
        fine(b),
    ensures
        ({
            let on = elements(own(b, w) & b.kings);
            crate::rules::captures(b, w, a) == (some_men(b, w, true, 4, a) || some_kings(b, w, on, on.len() as int, a))
        }),
{
    hide(finishes);
    broadcast use sets;
    let on = elements(own(b, w) & b.kings);
    elements_are(own(b, w) & b.kings);
    men_capture(b, w, a);
    king_capture(b, w, a);
    if crate::rules::captures(b, w, a) {
        if contains(b.kings, a.from) {
            assert(on.contains(a.from as u32));
            let j = choose|j: int| 0 <= j < on.len() && on[j] == a.from as u32;
            assert(king_move(b, w, on[j] as int, a));
        } else {
            let (d, t) = choose|d: int, t: int| 0 <= d < 4 && 0 <= t < 32 && #[trigger] man_move(b, w, d, t, a);
            assert(some_men(b, w, true, 4, a));
        }
    }
    if some_kings(b, w, on, on.len() as int, a) {
        let j = choose|j: int| 0 <= j < on.len() && king_move(b, w, #[trigger] on[j] as int, a);
        assert(on.contains(on[j]));
    }
}

/// The same for whether there are any.
proof fn all_starts(b: Pieces, w: bool)
    ensures
        ({
            let on = elements(own(b, w) & b.kings);
            can_capture(b, w) == ((exists|s: int| #[trigger] can_start(b, w, s) && !contains(b.kings, s)) || some_start(b, w, on, on.len() as int))
        }),
{
    hide(can_jump);
    broadcast use sets;
    let on = elements(own(b, w) & b.kings);
    elements_are(own(b, w) & b.kings);
    if can_capture(b, w) {
        let s = choose|s: int| #[trigger] can_start(b, w, s);
        if contains(b.kings, s) {
            assert(on.contains(s as u32));
            let j = choose|j: int| 0 <= j < on.len() && on[j] == s as u32;
            assert(can_start(b, w, on[j] as int));
        }
    }
}

//@}
/// Lists the captures of `S`. With `LIST` off, single jumps by men are only
/// counted, in the second result.
#[inline(always)]
fn list_or_count_captures<S: Side, const LIST: bool>(b: &Board, list: &mut MoveList) -> /*@*/(r: /*@*/(bool, u32)/*@*/)/*@*/
    //@{
    requires
        fine(b@),
    ensures
        r.0 == can_capture(b@, S::WHITE),
        LIST ==> adds(old(list)@, final(list)@, true, |a: Act| crate::rules::captures(b@, S::WHITE, a)),
        !r.0 ==> final(list)@ == old(list)@,
    //@}
{
    //@{
    hide(can_start);
    hide(finishes);
    hide(targets_are_right);
    broadcast use sets;
    let ghost w = S::WHITE;
    let ghost l0 = list@;
    //@}
    let (own, enemy, occ) = (b.own::<S>(), b.enemy::<S>(), b.occupied());
    let men = own & !b.kings;
    let origins = jump_origins(enemy, !occ);
    //@{
    proof {
        assert(!!occ == occ) by (bit_vector);
    }
    //@}
    let any = union(origins);
    let mut found = false;
    let mut counted = 0;
    //@{
    proof {
        men_start(b@, w, men, origins, any);
        all_starts(b@, w);
        adds_not(l0, |a: Act| LIST && some_men(b@, w, LIST, 0, a));
    }
    //@}

    if men & any != 0 {
        found = true;
        counted = men_captures::<S, LIST>(/*@*/Ghost(b@),/*@*/ men, origins, enemy, occ, list);
    }
    //@{
    let ghost by_men = found;
    let ghost l1 = list@;
    let ghost on = elements(own & b.kings);
    proof {
        elements_are(own & b.kings);
        if LIST {
            let p = |a: Act| some_men(b@, w, true, 4, a);
            if men & any == 0 {
                adds_not(l0, p);
            } else {
                adds_as(l0, l1, |a: Act| some_men(b@, w, LIST, 4, a), p);
            }
        }
        adds_not(l1, |a: Act| some_kings(b@, w, on, 0, a));
    }
    //@}
    for sq in /*@*/it: /*@*/Bits(own & b.kings)
        //@{
        invariant
            it.seq() == on,
            fine(b@),
            w == S::WHITE,
            own == crate::rules::own(b@, w),
            enemy == crate::rules::own(b@, !w),
            occ == occupied(b@),
            forall|s: u32| #[trigger] on.contains(s) <==> s < 32 && contains(own & b.kings, s as int),
            found == (by_men || some_start(b@, w, on, it.index())),
            !found ==> list@ == l1,
            adds(l1, list@, true, |a: Act| some_kings(b@, w, on, it.index(), a)),
        //@}
    {
        //@{
        broadcast use sets;
        let ghost i = it.index();
        let ghost l2 = list@;
        assert(on.contains(sq));
        //@}
        let targets = king_targets(sq, occ, enemy);
        //@{
        proof {
            king_starts(b@, w, sq as int, targets);
        }
        //@}
        if targets != 0 {
            found = true;
            king_captures(sq, targets, enemy, occ, list);
        }
        //@{
        proof {
            let was = |a: Act| some_kings(b@, w, on, i, a);
            let new = |a: Act| king_move(b@, w, sq as int, a);
            let is = |a: Act| some_kings(b@, w, on, i + 1, a);
            if targets == 0 {
                adds_not(l2, new);
            } else {
                let h = Hunt { occ: occ & !bit(sq as int), enemy, last: 0 };
                adds_as(l2, list@, |a: Act| a.from == sq && finishes(h, true, 0, sq as int, a.end), new);
            }
            assert forall|a: Act| #[trigger] is(a) == (was(a) || new(a)) by {
                if new(a) {
                    assert(king_move(b@, w, on[i] as int, a));
                }
            }
            adds_twice(l1, l2, list@, was, new, is);
            assert(some_start(b@, w, on, i + 1) == (some_start(b@, w, on, i) || targets != 0)) by {
                if targets != 0 {
                    assert(can_start(b@, w, on[i] as int));
                }
            }
        }
        //@}
    }
    //@{
    proof {
        if LIST {
            let p = |a: Act| some_men(b@, w, true, 4, a);
            let q = |a: Act| some_kings(b@, w, on, on.len() as int, a);
            let r = |a: Act| crate::rules::captures(b@, w, a);
            assert forall|a: Act| #[trigger] r(a) == (p(a) || q(a)) by {
                all_captures(b@, w, a);
            }
            adds_twice(l0, l1, list@, p, q, r);
        }
    }
    //@}
    (found, counted)
}

/// Appends all captures; returns whether there are any.
#[inline(always)]
pub fn captures<S: Side>(b: &Board, list: &mut MoveList) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    requires
        fine(b@),
    ensures
        r == can_capture(b@, S::WHITE),
        adds(old(list)@, final(list)@, true, |a: Act| crate::rules::captures(b@, S::WHITE, a)),
        !r ==> final(list)@ == old(list)@,
    //@}
{
    list_or_count_captures::<S, true>(b, list).0
}

/// Whether the side `S` has a capture.
#[inline(always)]
pub fn has_capture<S: Side>(b: &Board) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    requires
        fine(b@),
    ensures
        r == can_capture(b@, S::WHITE),
    //@}
{
    //@{
    hide(can_start);
    hide(targets_are_right);
    broadcast use crate::lemmas::sets;
    let ghost w = S::WHITE;
    //@}
    let (own, enemy, occ) = (b.own::<S>(), b.enemy::<S>(), b.occupied());
    //@{
    let ghost on = elements(own & b.kings);
    proof {
        assert(!!occ == occ) by (bit_vector);
        elements_are(own & b.kings);
        all_starts(b@, w);
        assert forall|o: [u32; 4]| #[trigger] origins_are_right(o, occ, enemy) implies (own & !b.kings & union_of(o) != 0)
            == exists|s: int| #[trigger] can_start(b@, w, s) && !contains(b.kings, s) by {
            men_start(b@, w, own & !b.kings, o, union_of(o));
        }
    }
    //@}
    if own & !b.kings & union(jump_origins(enemy, !occ)) != 0 {
        return true;
    }
    //@{
    proof {
        assert forall|s: u32, x: u32| s < 32 && contains(own & b.kings, s as int) && #[trigger] targets_are_right(
            x, Hunt { occ: occ & !bit(s as int), enemy, last: 0 }, s as int) implies (x != 0) == can_start(b@, w, s as int) by {
            king_starts(b@, w, s as int, x);
        }
        assert forall|j: int| 0 <= j < on.len() implies #[trigger] on[j] < 32 && contains(own & b.kings, on[j] as int) by {
            assert(on.contains(on[j]));
        }
    }
    //@}
    Bits(own & b.kings).any(|sq/*@*/: u32/*@*/| /*@*/-> (r: bool)
        requires
            sq < 32 && contains(own & b.kings, sq as int),
        ensures
            r == can_start(b@, w, sq as int),
    {/*@*/ king_targets(sq, occ, enemy) != 0 /*@*/}/*@*/)
}

//@{
pub open spec fn reach_is(x: u32, occ: u32, s: int) -> bool {
    forall|t: int| 0 <= t < 32 ==> #[trigger] contains(x, t) == reaches(occ, s, t)
}

/// There is only one such set.
proof fn one_reach(x: u32, y: u32, occ: u32, s: int)
    requires
        reach_is(x, occ, s),
        reach_is(y, occ, s),
    ensures
        x == y,
{
    assert forall|t: int| 0 <= t < 32 implies contains(x, t) == contains(y, t) by {}
    same_set(x, y);
}

//@}
/// Squares a king on `sq` slides to.
#[inline(always)]
pub fn king_reach(sq: u32, occ: u32) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
    //@{
    requires
        sq < 32,
    ensures
        reach_is(r, occ, sq as int),
        (r != 0) == king_can_step(occ, sq as int),
    //@}
{
    //@{
    hide(slides);
    hide(exposed);
    broadcast use crate::lemmas::sets;
    let ghost s = sq as int;
    proof {
        assert forall|x: LineEntry, y: LineEntry| #[trigger] entry_is_right(x, s, 0, occ) && #[trigger] entry_is_right(y, s, 1, occ)
            implies (x.reach | y.reach != 0) == exists|t: int| #[trigger] reaches(occ, s, t) by {
            empty_set(x.reach | y.reach);
            if exists|t: int| #[trigger] reaches(occ, s, t) {
                let t = choose|t: int| #[trigger] reaches(occ, s, t);
                let d = if slides(occ, 0, s, t) { 0int } else if slides(occ, 1, s, t) { 1 } else if slides(occ, 2, s, t) { 2 } else { 3 };
                slides_facts(occ, d, s, t);
                assert(contains(x.reach | y.reach, t));
            }
            if x.reach | y.reach != 0 {
                let t = choose|t: int| 0 <= t < 32 && contains(x.reach | y.reach, t);
                assert(reaches(occ, s, t));
            }
        }
    }
    //@}
    line_entry(sq, 0, occ).reach | line_entry(sq, 1, occ).reach
}

/// Squares reached by quiet moves of men, as (left step, right step).
#[inline(always)]
fn man_targets<S: Side>(men: u32, empty: u32) -> /*@*/(r: /*@*/(u32, u32)/*@*/)/*@*/
    //@{
    ensures
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(r.0, t) == (contains(men, unhop(ahead(S::WHITE, false), t)) && contains(empty, t)
            && !contains(FILE_H, t)),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(r.1, t) == (contains(men, unhop(ahead(S::WHITE, true), t)) && contains(empty, t)
            && !contains(FILE_A, t)),
    //@}
{
    //@{
    broadcast use crate::lemmas::sets;
    proof {
        assert forall|t: int| 0 <= t < 32 implies {
            &&& #[trigger] contains(rotate_left(men, 7), t) == contains(men, unhop(0, t))
            &&& #[trigger] contains(rotate_left(men, 1), t) == contains(men, unhop(1, t))
            &&& #[trigger] contains(rotate_right(men, 7), t) == contains(men, unhop(2, t))
            &&& #[trigger] contains(rotate_right(men, 1), t) == contains(men, unhop(3, t))
        } by {
            rotations_contain(men, t);
        }
        assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(rotate_left(men, 7), t) == contains(men, unhop(0, t)) by {
            rotations_contain(men, t);
        }
        assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(rotate_left(men, 1), t) == contains(men, unhop(1, t)) by {
            rotations_contain(men, t);
        }
        assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(rotate_right(men, 7), t) == contains(men, unhop(2, t)) by {
            rotations_contain(men, t);
        }
        assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(rotate_right(men, 1), t) == contains(men, unhop(3, t)) by {
            rotations_contain(men, t);
        }
    }
    //@}
    if S::WHITE {
        (men.rotate_left(7) & empty & !FILE_H, men.rotate_left(1) & empty & !FILE_A)
    } else {
        (men.rotate_right(1) & empty & !FILE_H, men.rotate_right(7) & empty & !FILE_A)
    }
}

//@{
proof fn targets_of_men(b: Pieces, w: bool, men: u32, empty: u32, l: u32, r: u32)
    requires
        fine(b),
        men == own(b, w) & !b.kings,
        empty == !occupied(b),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(l, t) == (contains(men, unhop(ahead(w, false), t)) && contains(empty, t)
            && !contains(FILE_H, t)),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(r, t) == (contains(men, unhop(ahead(w, true), t)) && contains(empty, t)
            && !contains(FILE_A, t)),
    ensures
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(l, t) == steps_to(b, w, false, t),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(r, t) == steps_to(b, w, true, t),
        (l | r != 0) == exists|a: Act| #[trigger] quiet(b, w, a) && !contains(b.kings, a.from),
{
    hide(steps_to);
    hide(quiet);
    hide(man_step);
    broadcast use crate::lemmas::sets;
    assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(l, t) == steps_to(b, w, false, t) by {
        steps_are(b, w, false, t, l);
    }
    assert forall|t: int| 0 <= t < 32 implies #[trigger] contains(r, t) == steps_to(b, w, true, t) by {
        steps_are(b, w, true, t, r);
    }
    empty_set(l | r);
    if l | r != 0 {
        let t = choose|t: int| 0 <= t < 32 && contains(l | r, t);
        let right = contains(r, t);
        assert(steps_to(b, w, right, t));
        let a = man_step(w, right, t);
        quiet_men(b, w, a);
        assert(quiet(b, w, a));
    }
    if exists|a: Act| #[trigger] quiet(b, w, a) && !contains(b.kings, a.from) {
        let a = choose|a: Act| #[trigger] quiet(b, w, a) && !contains(b.kings, a.from);
        quiet_men(b, w, a);
        let (right, t) = choose|right: bool, t: int| 0 <= t < 32 && #[trigger] steps_to(b, w, right, t) && a == man_step(w, right, t);
        assert(contains(if right { r } else { l }, t));
        assert(contains(l | r, t));
    }
}

/// The quiet move `m` of a man to square `i % 32`, the left steps coming first.
spec fn is_step(m: Move, white: bool, i: int) -> bool {
    well_formed(m, true) && act(m) == man_step(white, i >= 32, i % 32)
}

spec fn steps_are_right(table: [Move; 64], white: bool, n: int) -> bool {
    forall|i: int| 0 <= i < n ==> is_step(#[trigger] table[i], white, i)
}

//@}
/// Quiet moves of men, by side and destination, steps to the right 32 after
/// those to the left.
/*@*/exec /*@*/static MAN_QUIETS: [[Move; 64]; 2]/*@*/
    ensures
        steps_are_right(MAN_QUIETS[0], true, 64),
        steps_are_right(MAN_QUIETS[1], false, 64),
{
    proof {
        colours();
    }
    /*@*//*+ = */[man_quiet_table::<White>(), man_quiet_table::<Black>()]/*+;*//*@*/}/*@*/

const fn man_quiet_table<S: Side>() -> /*@*/(table: /*@*/[Move; 64]/*@*/)/*@*/
    //@{
    ensures
        steps_are_right(table, S::WHITE, 64),
    //@}
{
    let mut table = [Move::NONE; 64];
    let mut i = 0;
    while i < 64
        //@{
        invariant
            i <= 64,
            steps_are_right(table, S::WHITE, i as int),
        decreases 64 - i,
        //@}
    {
        let to = i % 32;
        let back = if S::WHITE { [7, 1] } else { [31, 25] }[i as usize / 32];
        //@{
        proof {
            side_is::<S>();
            let d = ahead(S::WHITE, i >= 32);
            assert(back == offset(d));
            assert((to + 32 - back) % 32 == unhop(d, to as int));
            let x = S::PROMOTION >> to;
            assert(x & 1 == 0 || x & 1 == 1) by (bit_vector);
        }
        //@}
        table[i as usize] = Move::new((to + 32 - back) % 32, to, 0, S::PROMOTION >> to & 1 != 0, true);
        //@{
        proof {
            let m = table[i as int];
            assert(well_formed(m, true));
            assert(is_step(m, S::WHITE, i as int));
        }
        //@}
        i += 1;
    }
    table
}

//@{
/// The steps that are in `all` and no longer in `left`, both being the squares of steps to the left and to the right.
spec fn some_steps(white: bool, all: u64, left: u64, a: Act) -> bool {
    exists|i: int| 0 <= i < 64 && #[trigger] contains64(all, i) && !contains64(left, i) && a == man_step(white, i >= 32, i % 32)
}

/// The next step.
proof fn one_more_step(w: bool, every: u64, before: u64, m: Move, l0: Seq<Move>, l1: Seq<Move>)
    requires
        before != 0,
        forall|i: int| 0 <= i < 64 && #[trigger] contains64(before, i) ==> contains64(every, i),
        u64_trailing_zeros(before) < 64 ==> is_step(m, w, u64_trailing_zeros(before) as int),
        adds(l0, l1, true, |a: Act| some_steps(w, every, before, a)),
    ensures
        ({
            let after = before & (before - 1) as u64;
            &&& after < before
            &&& forall|i: int| 0 <= i < 64 && #[trigger] contains64(after, i) ==> contains64(every, i)
            &&& adds(l0, l1.push(m), true, |a: Act| some_steps(w, every, after, a))
        }),
{
    hide(man_step);
    let after = before & (before - 1) as u64;
    let i = u64_trailing_zeros(before) as int;
    without_first_64(before);
    let was = |a: Act| some_steps(w, every, before, a);
    let new = |a: Act| a == act(m);
    let is = |a: Act| some_steps(w, every, after, a);
    adds_one(l1, m, new);
    assert(contains64(every, i) && contains64(before, i) && !contains64(after, i));
    assert forall|a: Act| #[trigger] is(a) == (was(a) || new(a)) by {
        if is(a) {
            let j = choose|j: int| 0 <= j < 64 && #[trigger] contains64(every, j) && !contains64(after, j) && a == man_step(w, j >= 32, j % 32);
            assert(contains64(after, j) == (contains64(before, j) && j != i));
        }
        if was(a) {
            let j = choose|j: int| 0 <= j < 64 && #[trigger] contains64(every, j) && !contains64(before, j) && a == man_step(w, j >= 32, j % 32);
            assert(contains64(after, j) == (contains64(before, j) && j != i));
        }
    }
    adds_twice(l0, l1, l1.push(m), was, new, is);
}

proof fn no_more_steps(b: Pieces, w: bool, l: u32, r: u32, every: u64, l0: Seq<Move>, l1: Seq<Move>)
    requires
        every == l as u64 | (r as u64) << 32,
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(l, t) == steps_to(b, w, false, t),
        forall|t: int| 0 <= t < 32 ==> #[trigger] contains(r, t) == steps_to(b, w, true, t),
        adds(l0, l1, true, |a: Act| some_steps(w, every, 0, a)),
    ensures
        adds(l0, l1, true, |a: Act| quiet(b, w, a) && !contains(b.kings, a.from)),
{
    hide(steps_to);
    hide(man_step);
    hide(quiet);
    two_in_one(l, r, every);
    zero_contains_64();
    let found = |a: Act| some_steps(w, every, 0, a);
    let all = |a: Act| quiet(b, w, a) && !contains(b.kings, a.from);
    assert forall|a: Act| #[trigger] all(a) == found(a) by {
        quiet_men(b, w, a);
        if all(a) {
            let (right, t) = choose|right: bool, t: int| 0 <= t < 32 && #[trigger] steps_to(b, w, right, t) && a == man_step(w, right, t);
            let i = if right { t + 32 } else { t };
            assert(contains64(every, i));
            assert((i >= 32) == right && i % 32 == t);
        }
        if found(a) {
            let i = choose|i: int| 0 <= i < 64 && #[trigger] contains64(every, i) && !contains64(0, i) && a == man_step(w, i >= 32, i % 32);
            assert(steps_to(b, w, i >= 32, i % 32));
        }
    }
    adds_as(l0, l1, found, all);
}

//@}
/// The quiet moves of men alone; they come first in `quiets`.
#[inline(always)]
pub fn man_quiets<S: Side>(b: &Board, list: &mut MoveList)
    //@{
    requires
        fine(b@),
        old(list)@.len() == 0,
    ensures
        adds(old(list)@, final(list)@, true, |a: Act| quiet(b@, S::WHITE, a) && !contains(b@.kings, a.from)),
    //@}
{
    //@{
    hide(steps_to);
    hide(quiet);
    hide(man_step);
    broadcast use crate::lemmas::sets;
    let ghost w = S::WHITE;
    let ghost l0 = list@;
    //@}
    assert!(list.is_empty());
    let (left, right) = man_targets::<S>(b.own::<S>() & !b.kings, !b.occupied());
    // One loop for both directions: how often it runs is hard to predict.
    let mut targets = left as u64 | (right as u64) << 32;
    //@{
    let ghost every = targets;
    proof {
        side_is::<S>();
        targets_of_men(b@, w, own(b@, w) & !b.kings, !occupied(b@), left, right);
        adds_not(l0, |a: Act| some_steps(w, every, targets, a));
    }
    //@}
    while targets != 0
        //@{
        invariant
            w == S::WHITE,
            S::COLOR as usize == if w { 0usize } else { 1 },
            forall|i: int| 0 <= i < 64 && #[trigger] contains64(targets, i) ==> contains64(every, i),
            adds(l0, list@, true, |a: Act| some_steps(w, every, targets, a)),
        decreases targets,
        //@}
    {
        //@{
        let ghost before = targets;
        let ghost l1 = list@;
        proof {
            without_first_64(targets);
        }
        //@}
        list.push(MAN_QUIETS[S::COLOR as usize][targets.trailing_zeros() as usize]);
        targets &= targets - 1;
        //@{
        proof {
            one_more_step(w, every, before, list@.last(), l0, l1);
        }
        //@}
    }
    //@{
    proof {
        no_more_steps(b@, w, left, right, every, l0, list@);
    }
    //@}
}

//@{
/// What the loops of `quiets` have listed: the slides of the kings on the first `n` squares of `on`, and those to the
/// first `k` squares of `to` by the king after them.
spec fn some_slides(b: Pieces, white: bool, on: Seq<u32>, n: int, to: Seq<u32>, k: int, m: Move) -> bool {
    let a = act(m);
    &&& well_formed(m, false) && a.end.taken == 0 && a.end.king
    &&& {
        ||| exists|j: int| 0 <= j < n && #[trigger] on[j] == a.from && king_step(b, white, a.from, a.end.to)
        ||| n < on.len() && a.from == on[n] && exists|i: int| 0 <= i < k && #[trigger] to[i] == a.end.to
    }
}

proof fn one_more_king(b: Pieces, w: bool, on: Seq<u32>, n: int, to: Seq<u32>, m: Move)
    requires
        0 <= n < on.len(),
        contains(own(b, w), on[n] as int),
        contains(b.kings, on[n] as int),
        forall|t: u32| #[trigger] to.contains(t) <==> t < 32 && reaches(occupied(b), on[n] as int, t as int),
    ensures
        some_slides(b, w, on, n, to, to.len() as int, m) == some_slides(b, w, on, n + 1, Seq::empty(), 0, m),
{
    hide(reaches);
    let a = act(m);
    let v = m.0;
    let x = (v >> 37) & 31;
    assert((v >> 37) & 31 < 32) by (bit_vector);
    if some_slides(b, w, on, n, to, to.len() as int, m) {
        if exists|j: int| 0 <= j < n && #[trigger] on[j] == a.from && king_step(b, w, a.from, a.end.to) {
        } else {
            let i = choose|i: int| 0 <= i < to.len() && #[trigger] to[i] == a.end.to;
            assert(to.contains(to[i]));
            assert(on[n] == a.from && king_step(b, w, a.from, a.end.to));
        }
    }
    if some_slides(b, w, on, n + 1, Seq::empty(), 0, m) {
        let j = choose|j: int| 0 <= j < n + 1 && #[trigger] on[j] == a.from && king_step(b, w, a.from, a.end.to);
        if j == n {
            assert(to.contains(x as u32));
            let i = choose|i: int| 0 <= i < to.len() && to[i] == x as u32;
            assert(to[i] == a.end.to);
        }
    }
}

proof fn all_kings(b: Pieces, w: bool, on: Seq<u32>, m: Move)
    requires
        forall|s: u32| #[trigger] on.contains(s) <==> s < 32 && contains(own(b, w), s as int) && contains(b.kings, s as int),
    ensures
        some_slides(b, w, on, on.len() as int, Seq::empty(), 0, m) == (quiet(b, w, act(m)) && contains(b.kings, act(m).from)
            && well_formed(m, false)),
{
    hide(quiet);
    hide(reaches);
    let a = act(m);
    quiet_kings(b, w, a);
    let (x, y) = ((m.0 >> 32) & 31, (m.0 >> 37) & 31);
    let v = m.0;
    assert((v >> 32) & 31 < 32 && (v >> 37) & 31 < 32) by (bit_vector);
    if some_slides(b, w, on, on.len() as int, Seq::empty(), 0, m) {
        let j = choose|j: int| 0 <= j < on.len() && #[trigger] on[j] == a.from && king_step(b, w, a.from, a.end.to);
    }
    if quiet(b, w, a) && contains(b.kings, a.from) && well_formed(m, false) {
        assert(on.contains(x as u32));
        let j = choose|j: int| 0 <= j < on.len() && on[j] == x as u32;
        assert(on[j] == a.from);
    }
}

//@}
/// Appends all quiet moves to a list without captures. Only legal when there
/// is no capture.
///
/// The list cannot overflow, whatever the board: `k` own pieces leave at most
/// `32 - k` empty squares, and none reaches more than 13 of them, so there are
/// at most `19 * 13 = 247` moves.
#[inline(always)]
pub fn quiets<S: Side>(b: &Board, list: &mut MoveList)
    //@{
    requires
        fine(b@),
        old(list)@.len() == 0,
    ensures
        forall|m: Move| #[trigger] final(list)@.contains(m) <==> quiet(b@, S::WHITE, act(m)) && well_formed(m, !contains(b@.kings, act(m).from)),
    //@}
{
    //@{
    hide(quiet);
    hide(reaches);
    broadcast use crate::lemmas::sets;
    let ghost w = S::WHITE;
    let ghost l0 = list@;
    //@}
    man_quiets::<S>(b, list);
    let occ = b.occupied();
    //@{
    let ghost l1 = list@;
    let ghost on = elements(own(b@, w) & b.kings);
    proof {
        elements_are(own(b@, w) & b.kings);
    }
    //@}
    for from in /*@*/it: /*@*/Bits(b.own::<S>() & b.kings)
        //@{
        invariant
            it.seq() == on,
            occ == occupied(b@),
            forall|s: u32| #[trigger] on.contains(s) <==> s < 32 && contains(own(b@, w), s as int) && contains(b@.kings, s as int),
            forall|m: Move| #[trigger] list@.contains(m) <==> l1.contains(m) || some_slides(b@, w, on, it.index(), Seq::empty(), 0, m),
        //@}
    {
        //@{
        let ghost n = it.index();
        let ghost reach = choose|x: u32| #[trigger] reach_is(x, occ, from as int);
        assert(on.contains(from));
        proof {
            assert forall|x: u32| #[trigger] reach_is(x, occ, from as int) implies x == reach && reach_is(reach, occ, from as int) by {
                one_reach(x, reach, occ, from as int);
            }
            elements_are(reach);
        }
        let ghost to_all = elements(reach);
        //@}
        for to in /*@*/it2: /*@*/Bits(king_reach(from, occ))
            //@{
            invariant
                it2.seq() == to_all,
                from < 32,
                0 <= n < on.len(),
                on[n] == from,
                forall|t: u32| #[trigger] to_all.contains(t) ==> t < 32,
                forall|m: Move| #[trigger] list@.contains(m) <==> l1.contains(m) || some_slides(b@, w, on, n, to_all, it2.index(), m),
            //@}
        {
            //@{
            let ghost k = it2.index();
            let ghost l2 = list@;
            assert(to_all.contains(to));
            //@}
            list.push(Move::new(from, to, 0, true, false));
            //@{
            proof {
                let last = list@.last();
                pushed(l2, last);
                assert(well_formed(last, false));
                assert(act(last) == (Act { from: from as int, end: End { to: to as int, taken: 0, king: true } }));
                assert forall|m: Move| some_slides(b@, w, on, n, to_all, k + 1, m) == (#[trigger] some_slides(b@, w, on, n, to_all, k, m) || m == last) by {
                    if some_slides(b@, w, on, n, to_all, k + 1, m) && !some_slides(b@, w, on, n, to_all, k, m) {
                        act_is_one(m, last, false);
                    }
                    if m == last {
                        assert(to_all[k] == act(m).end.to);
                    }
                }
            }
            //@}
        }
        //@{
        proof {
            assert forall|m: Move| #[trigger] list@.contains(m) <==> l1.contains(m) || some_slides(b@, w, on, n + 1, Seq::empty(), 0, m) by {
                one_more_king(b@, w, on, n, to_all, m);
            }
        }
        //@}
    }
    //@{
    proof {
        assert forall|m: Move| #[trigger] list@.contains(m) <==> quiet(b@, w, act(m)) && well_formed(m, !contains(b@.kings, act(m).from)) by {
            all_kings(b@, w, on, m);
            assert(!l0.contains(m));
            assert(l1.contains(m) == (well_formed(m, true) && quiet(b@, w, act(m)) && !contains(b@.kings, act(m).from)));
        }
    }
    //@}
}

/// Whether the side `S` could make a quiet move if it had no capture.
#[inline(always)]
pub fn has_quiet<S: Side>(b: &Board) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    requires
        fine(b@),
    ensures
        r == exists|a: Act| #[trigger] quiet(b@, S::WHITE, a),
    //@}
{
    //@{
    hide(quiet);
    hide(reaches);
    hide(reach_is);
    broadcast use crate::lemmas::sets;
    let ghost w = S::WHITE;
    //@}
    let occ = b.occupied();
    let (l, r) = man_targets::<S>(b.own::<S>() & !b.kings, !occ);
    //@{
    let ghost own = own(b@, w);
    let ghost on = elements(own & b.kings);
    proof {
        targets_of_men(b@, w, own & !b.kings, !occ, l, r);
        elements_are(own & b.kings);
        assert forall|j: int| 0 <= j < on.len() implies #[trigger] on[j] < 32 && contains(own & b.kings, on[j] as int) by {
            assert(on.contains(on[j]));
        }
        assert forall|a: Act| #[trigger] quiet(b@, w, a) && contains(b.kings, a.from) implies exists|j: int| 0 <= j < on.len() && king_can_step(
            occ, #[trigger] on[j] as int) by {
            quiet_kings(b@, w, a);
            assert(on.contains(a.from as u32));
            let j = choose|j: int| 0 <= j < on.len() && on[j] == a.from as u32;
            assert(reaches(occ, a.from, a.end.to));
            assert(king_can_step(occ, on[j] as int));
        }
        assert forall|s: int| 0 <= s < 32 && contains(own & b.kings, s) && #[trigger] king_can_step(occ, s) implies exists|a: Act|
            #[trigger] quiet(b@, w, a) by {
            let t = choose|t: int| #[trigger] reaches(occ, s, t);
            reaches_inside(occ, s, t);
            let a = Act { from: s, end: End { to: t, taken: 0, king: true } };
            quiet_kings(b@, w, a);
            assert(quiet(b@, w, a));
        }
    }
    //@}
    l | r != 0
        || Bits(b.own::<S>() & b.kings).any(|sq/*@*/: u32/*@*/| /*@*/-> (r: bool)
            requires
                sq < 32,
            ensures
                r == king_can_step(occ, sq as int),
        {/*@*/ king_reach(sq, occ) != 0 /*@*/}/*@*/)
}

//@{
proof fn some_legal(b: Pieces, w: bool)
    ensures
        (exists|a: Act| #[trigger] legal(b, w, a)) == (can_capture(b, w) || exists|a: Act| #[trigger] quiet(b, w, a)),
{
    hide(quiet);
    hide(can_capture);
    hide(crate::rules::captures);
    can_capture_is(b, w);
    if can_capture(b, w) {
        let c = choose|c: Act| crate::rules::captures(b, w, c);
        assert(legal(b, w, c));
    } else if exists|a: Act| #[trigger] quiet(b, w, a) {
        let a = choose|a: Act| #[trigger] quiet(b, w, a);
        assert(legal(b, w, a));
    }
}

//@}
/// Whether the side `S` has any legal move.
#[inline(always)]
pub fn has_move<S: Side>(b: &Board) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    requires
        fine(b@),
    ensures
        r == exists|a: Act| #[trigger] legal(b@, S::WHITE, a),
    //@}
{
    //@{
    hide(quiet);
    hide(can_capture);
    hide(crate::rules::captures);
    proof {
        let w = S::WHITE;
        some_legal(b@, w);
    }
    //@}
    has_quiet::<S>(b) || has_capture::<S>(b)
}

/// Fills `list` with the legal moves of `S`; returns whether they are captures.
#[inline(always)]
pub fn generate<S: Side>(b: &Board, list: &mut MoveList) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    requires
        fine(b@),
    ensures
        forall|m: Move| #[trigger] final(list)@.contains(m) <==> is_move(b@, S::WHITE, m),
        r == exists|a: Act| crate::rules::captures(b@, S::WHITE, a),
    //@}
{
    //@{
    hide(quiet);
    hide(can_capture);
    hide(crate::rules::captures);
    proof {
        let w = S::WHITE;
        can_capture_is(b@, w);
        assert forall|a: Act| #[trigger] crate::rules::captures(b@, w, a) implies a.end.taken != 0 by {
            captures_take(b@, w, a);
        }
        assert forall|a: Act| #[trigger] quiet(b@, w, a) implies a.end.taken == 0 by {
            reveal(quiet);
        }
    }
    //@}
    list.clear();
    if captures::<S>(b, list) {
        return true;
    }
    quiets::<S>(b, list);
    false
}

/// Legal moves of a position whose side to move is only known at run time.
pub fn legal_moves(p: &Position, list: &mut MoveList) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    requires
        fine(p.board@),
    ensures
        forall|m: Move| #[trigger] final(list)@.contains(m) <==> is_move(p.board@, white_to_move(*p), m),
        r == exists|a: Act| crate::rules::captures(p.board@, white_to_move(*p), a),
    //@}
{
    //@{
    proof {
        colours();
        assert(white_to_move(*p) ==> white_to_move(*p) == <White as Side>::WHITE);
        assert(!white_to_move(*p) ==> white_to_move(*p) == <Black as Side>::WHITE);
        can_capture_is(p.board@, true);
        can_capture_is(p.board@, false);
    }
    //@}
    match p.side {
        Color::White => generate::<White>(&p.board, list),
        Color::Black => generate::<Black>(&p.board, list),
    }
}

} // verus!
