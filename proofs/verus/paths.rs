use crate::bitboard::*;
use crate::board::*;
use crate::captures::*;
use crate::legal::*;
use crate::lemmas::*;
use crate::moves::*;
use crate::rules::*;
use crate::tables::*;
use vstd::prelude::*;

verus! {

/// A capture whose way is looked for. A square of 32 stands for none.
struct Search {
    /// All pieces but the capturing one. Captured ones stay until the end.
    occ: u32,
    enemy: u32,
    /// Where men become kings.
    last: u32,
    to: u32,
    captured: u32,
    king_after: bool,
}

//@{
impl Search {
    spec fn hunt(&self) -> Hunt {
        Hunt { occ: self.occ, enemy: self.enemy, last: self.last }
    }

    spec fn end(&self) -> End {
        End { to: self.to as int, taken: self.captured, king: self.king_after }
    }
}

/// Whose move it is, as the rules want it.
pub open spec fn is_white(side: Color) -> bool {
    side == Color::White
}

/// Squares of the engine as the rules number them.
pub open spec fn ints(path: Seq<u32>) -> Seq<int> {
    path.map_values(|x: u32| x as int)
}

/// `accept` can answer `r` for this path.
#[verifier::prophetic]
pub open spec fn says<F: Fn(&[u32]) -> bool>(accept: &F, path: Seq<u32>, r: bool) -> bool {
    exists|p: &[u32]| p@ == path && #[trigger] accept.ensures((p,), r)
}

#[verifier::prophetic]
pub open spec fn always_answers<F: Fn(&[u32]) -> bool>(accept: &F) -> bool {
    forall|p: &[u32]| #[trigger] accept.requires((p,))
}

/// The rest of a path once it is decided to take `v` in direction `d`.
spec fn leads_after(h: Hunt, king: bool, taken: u32, d: int, v: int, path: Seq<int>, e: End) -> bool {
    path.len() > 0 && may_land(h, king, taken, d, v, path.first()) && leads(
        h, king || contains(h.last, path.first()), taken | bit(v), path.first(), path.drop_first(), e)
}

/// The paths that start in direction `d`.
spec fn leads_along(h: Hunt, king: bool, taken: u32, s: int, d: int, path: Seq<int>, e: End) -> bool {
    victim(h, king, taken, s, d) is Some && leads_after(h, king, taken, d, victim(h, king, taken, s, d)->0, path, e)
}

proof fn leads_is(h: Hunt, king: bool, taken: u32, s: int, path: Seq<int>, e: End)
    requires
        can_jump(h, king, taken, s),
    ensures
        leads(h, king, taken, s, path, e) == exists|d: int| 0 <= d < 4 && #[trigger] leads_along(h, king, taken, s, d, path, e),
{
    if leads(h, king, taken, s, path, e) {
        let d = choose|d: int| 0 <= d < 4 && #[trigger] victim(h, king, taken, s, d) is Some
            && may_land(h, king, taken, d, victim(h, king, taken, s, d)->0, path.first())
            && leads(h, king || contains(h.last, path.first()), taken | bit(victim(h, king, taken, s, d)->0), path.first(), path.drop_first(), e);
        assert(leads_along(h, king, taken, s, d, path, e));
    }
    if exists|d: int| 0 <= d < 4 && #[trigger] leads_along(h, king, taken, s, d, path, e) {
        let d = choose|d: int| 0 <= d < 4 && #[trigger] leads_along(h, king, taken, s, d, path, e);
        assert(victim(h, king, taken, s, d) is Some);
    }
}

/// What is taken stays taken.
proof fn leads_keeps(h: Hunt, king: bool, taken: u32, s: int, path: Seq<int>, e: End, x: int)
    requires
        leads(h, king, taken, s, path, e),
        contains(taken, x),
        0 <= x < 32,
    ensures
        contains(e.taken, x),
    decreases path.len(),
{
    hide(can_jump);
    hide(victim);
    hide(may_land);
    if can_jump(h, king, taken, s) {
        leads_is(h, king, taken, s, path, e);
        let d = choose|d: int| 0 <= d < 4 && #[trigger] leads_along(h, king, taken, s, d, path, e);
        let v = victim(h, king, taken, s, d)->0;
        or_contains(taken, bit(v), x);
        leads_keeps(h, king || contains(h.last, path.first()), taken | bit(v), path.first(), path.drop_first(), e, x);
    }
}

/// Where a capture lands is on the board.
proof fn lands_on_the_board(h: Hunt, king: bool, d: int, v: int, t: int)
    requires
        0 <= d < 4,
        0 <= v < 32,
        lands(h, king, d, v, t),
    ensures
        0 <= t < 32,
        !contains(h.occ, t),
{
    step_fine(d, v);
    if king {
        slides_facts(h.occ, d, v, t);
    }
}

/// Every capture can be written down.
proof fn a_path_leads(h: Hunt, n: nat, king: bool, taken: u32, s: int, e: End) -> (path: Seq<int>)
    requires
        0 <= s < 32,
        ends(h, n, king, taken, s, e),
    ensures
        leads(h, king, taken, s, path, e),
        forall|i: int| 0 <= i < path.len() ==> 0 <= #[trigger] path[i] < 32,
    decreases n,
{
    hide(can_jump);
    hide(victim);
    hide(may_land);
    reveal_with_fuel(ends, 2);
    if can_jump(h, king, taken, s) {
        let d = choose|d: int| 0 <= d < 4 && #[trigger] victim(h, king, taken, s, d) is Some && ends_after(
            h, n, king, taken, d, victim(h, king, taken, s, d)->0, e);
        let v = victim(h, king, taken, s, d)->0;
        let t = choose|t: int| 0 <= t < 32 && #[trigger] may_land(h, king, taken, d, v, t)
            && ends(h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e);
        let rest = a_path_leads(h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e);
        let path = seq![t] + rest;
        assert(path.drop_first() =~= rest);
        assert(path.first() == t);
        assert(leads_along(h, king, taken, s, d, path, e));
        leads_is(h, king, taken, s, path, e);
        path
    } else {
        Seq::empty()
    }
}

/// **Every legal move has a text.**
pub proof fn a_move_has_a_path(b: Pieces, white: bool, a: Act) -> (path: Seq<u32>)
    requires
        legal(b, white, a),
        0 <= a.end.to < 32,
    ensures
        names(b, white, a, ints(path)),
{
    if a.end.taken == 0 {
        let path = seq![a.end.to as u32];
        assert(ints(path).first() == a.end.to);
        path
    } else {
        let wide = a_path_leads(hunt(b, white, a.from), 32, contains(b.kings, a.from), 0, a.from, a.end);
        let path = wide.map_values(|x: int| x as u32);
        assert(ints(path) =~= wide);
        path
    }
}

/// `t` is a landing square that a walk which has come to `land` has not passed yet.
spec fn to_come(occ: u32, king: bool, d: int, land: u32, t: int) -> bool {
    land < 32 && !contains(occ, land as int) && (t == land || king && slides(occ, d, land as int, t))
}

/// The walk over the landing squares: how it starts and how it goes on.
proof fn walk_starts(h: Hunt, king: bool, d: int, v: int, land: u32)
    requires
        0 <= d < 4,
        0 <= v < 32,
        step(d, v) == if land < 32 { Some(land as int) } else { None },
    ensures
        forall|t: int| #[trigger] lands(h, king, d, v, t) == to_come(h.occ, king, d, land, t),
{
    assert forall|t: int| #[trigger] lands(h, king, d, v, t) == to_come(h.occ, king, d, land, t) by {
        assert(slides(h.occ, d, v, t) == (land < 32 && !contains(h.occ, land as int) && (t == land || slides(h.occ, d, land as int, t))));
    }
}

proof fn walk_goes_on(occ: u32, king: bool, d: int, land: u32, next: u32)
    requires
        0 <= d < 4,
        land < 32,
        !contains(occ, land as int),
        next == 32 || king,
        king ==> step(d, land as int) == if next < 32 { Some(next as int) } else { None },
    ensures
        forall|t: int|
            #![trigger to_come(occ, king, d, land, t)]
            #![trigger to_come(occ, king, d, next, t)]
            to_come(occ, king, d, land, t) == (t == land || to_come(occ, king, d, next, t)),
        next < 32 ==> room(d, next as int) < room(d, land as int),
{
    step_fine(d, land as int);
    assert forall|t: int|
        #![trigger to_come(occ, king, d, land, t)]
        #![trigger to_come(occ, king, d, next, t)]
        to_come(occ, king, d, land, t) == (t == land || to_come(occ, king, d, next, t)) by {
        if king {
            assert(slides(occ, d, land as int, t) == (next < 32 && !contains(occ, next as int) && (t == next || slides(
                occ, d, next as int, t))));
        }
    }
}

//@}
impl Search {
    /// The piece that a jump from `at` in direction `dir` takes.
    fn victim(&self, king: bool, taken: u32, at: u32, dir: usize) -> /*@*/(v: /*@*/u32/*@*/)/*@*/
        //@{
        requires
            sound(self.hunt()),
            at < 32,
            dir < 4,
        ensures
            v <= 32,
            victim(self.hunt(), king, taken, at as int, dir as int) == if v < 32 { Some(v as int) } else { None },
        //@}
    {
        //@{
        broadcast use sets;
        proof {
            squares_one_by_one(self.occ);
            squares_one_by_one(self.enemy & !taken);
        }
        //@}
        let mut over = neighbour(at, dir);
        while king && over < 32 && self.occ & (1 << over) == 0
            //@{
            invariant
                at < 32,
                dir < 4,
                over <= 32,
                tested(self.occ),
                !king ==> step(dir as int, at as int) == if over < 32 { Some(over as int) } else { None },
                king ==> exposed(self.occ, dir as int, at as int) == if over == 32 { None } else { exposed_from(self.occ, dir as int, over as int) },
            decreases if over < 32 { 1 + room(dir as int, over as int) } else { 0 },
            //@}
        {
            //@{
            proof {
                step_fine(dir as int, over as int);
            }
            //@}
            over = neighbour(over, dir);
        }
        if over == 32 || self.enemy & !taken & (1 << over) == 0 {
            return 32;
        }
        let behind = neighbour(over, dir);
        if behind < 32 && self.occ & (1 << behind) == 0 { over } else { 32 }
    }

    fn can_jump(&self, king: bool, taken: u32, at: u32) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
        //@{
        requires
            sound(self.hunt()),
            at < 32,
        ensures
            r == can_jump(self.hunt(), king, taken, at as int),
        //@}
    {
        self.victim(king, taken, at, 0) < 32
            || self.victim(king, taken, at, 1) < 32
            || self.victim(king, taken, at, 2) < 32
            || self.victim(king, taken, at, 3) < 32
    }

    /// Whether the capture can go on from some landing square behind `over`, which is among `taken`.
    fn goes_on(&self, king: bool, taken: u32, over: u32, dir: usize) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
        //@{
        requires
            sound(self.hunt()),
            over < 32,
            dir < 4,
        ensures
            r == exists|t: int| 0 <= t < 32 && #[trigger] lands(self.hunt(), king, dir as int, over as int, t)
                && can_jump(self.hunt(), king || contains(self.last, t), taken, t),
        //@}
    {
        //@{
        hide(step);
        hide(slides);
        hide(exposed);
        hide(can_jump);
        hide(victim);
        hide(room);
        hide(lands);
        let ghost (h, d, v) = (self.hunt(), dir as int, over as int);
        proof {
            squares_one_by_one(self.occ);
            squares_one_by_one(self.last);
        }
        //@}
        let mut land = neighbour(over, dir);
        //@{
        proof {
            walk_starts(h, king, d, v, land);
        }
        //@}
        while land < 32 && self.occ & (1 << land) == 0
            //@{
            invariant
                sound(h),
                h == self.hunt(),
                d == dir,
                v == over,
                over < 32,
                dir < 4,
                land <= 32,
                tested(self.occ),
                tested(self.last),
                forall|t: int| #[trigger] to_come(h.occ, king, d, land, t) ==> lands(h, king, d, v, t),
                forall|t: int| 0 <= t < 32 && #[trigger] lands(h, king, d, v, t) && !to_come(h.occ, king, d, land, t)
                    ==> !can_jump(h, king || contains(h.last, t), taken, t),
            decreases if land < 32 { 1 + room(d, land as int) } else { 0 },
            //@}
        {
            //@{
            proof {
                assert(to_come(h.occ, king, d, land, land as int));
            }
            let ghost here = land;
            //@}
            if self.can_jump(king || self.last & (1 << land) != 0, taken, land) {
                return true;
            }
            land = if king { neighbour(land, dir) } else { 32 };
            //@{
            proof {
                walk_goes_on(h.occ, king, d, here, land);
            }
            //@}
        }
        false
    }

    /// Adds landing squares to `path` until the capture is complete and `accept` takes the whole path. If there are none, `path`
    /// is as before.
    fn find<F: Fn(&[u32]) -> bool>(&self, king: bool, taken: u32, at: u32, path: &mut Vec<u32>, accept: &F) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
        //@{
        requires
            sound(self.hunt()),
            at < 32,
            self.captured != 0,
            always_answers(accept),
        ensures
            r ==> exists|q: Seq<u32>| final(path)@ == old(path)@ + q && #[trigger] leads(self.hunt(), king, taken, at as int, ints(q), self.end())
                && says(accept, final(path)@, true),
            !r ==> final(path)@ == old(path)@,
            !r ==> forall|q: Seq<u32>| #[trigger] leads(self.hunt(), king, taken, at as int, ints(q), self.end())
                ==> says(accept, old(path)@ + q, false),
        decreases left(self.enemy, taken),
        //@}
    {
        //@{
        hide(step);
        hide(slides);
        hide(exposed);
        hide(can_jump);
        hide(victim);
        hide(room);
        hide(lands);
        hide(leads);
        let ghost (h, s, e, before) = (self.hunt(), at as int, self.end(), path@);
        //@}
        if !self.can_jump(king, taken, at) {
            //@{
            proof {
                reveal(leads);
                let none = Seq::<u32>::empty();
                assert(ints(none) =~= Seq::<int>::empty());
                assert(before + none =~= before);
                assert(at == self.to && taken == self.captured && king == self.king_after ==> leads(h, king, taken, s, ints(none), e));
                assert forall|q: Seq<u32>| #[trigger] leads(h, king, taken, s, ints(q), e) implies q =~= Seq::<u32>::empty() by {
                    assert(ints(q).len() == q.len());
                }
            }
            //@}
            return at == self.to && taken == self.captured && king == self.king_after && accept(path);
        }
        for dir in 0..4
            //@{
            invariant
                sound(h),
                h == self.hunt(),
                s == at,
                e == self.end(),
                at < 32,
                self.captured != 0,
                always_answers(accept),
                can_jump(h, king, taken, s),
                before == old(path)@,
                path@ == before,
                forall|d: int, q: Seq<u32>| 0 <= d < dir && #[trigger] leads_along(h, king, taken, s, d, ints(q), e)
                    ==> says(accept, before + q, false),
            //@}
        {
            let over = self.victim(king, taken, at, dir);
            //@{
            let ghost (d, v) = (dir as int, over as int);
            proof {
                squares_one_by_one(self.captured);
                squares_one_by_one(self.occ);
                squares_one_by_one(self.last);
            }
            //@}
            if over == 32 || self.captured & (1 << over) == 0 {
                //@{
                proof {
                    assert forall|q: Seq<u32>| !(#[trigger] leads_along(h, king, taken, s, d, ints(q), e)) by {
                        if leads_along(h, king, taken, s, d, ints(q), e) {
                            or_contains(taken, bit(v), v);
                            bit_contains(v, v);
                            let p = ints(q);
                            leads_keeps(h, king || contains(h.last, p.first()), taken | bit(v), p.first(), p.drop_first(), e, v);
                        }
                    }
                }
                //@}
                continue;
            }
            let after = taken | (1 << over);
            //@{
            proof {
                victim_facts(h, king, taken, s, d);
                assert(after == taken | bit(v));
            }
            //@}
            let must_go_on = self.goes_on(king, after, over, dir);
            let mut land = neighbour(over, dir);
            //@{
            proof {
                walk_starts(h, king, d, v, land);
            }
            //@}
            while land < 32 && self.occ & (1 << land) == 0
                //@{
                invariant
                    sound(h),
                    h == self.hunt(),
                    s == at,
                    e == self.end(),
                    d == dir,
                    v == over,
                    at < 32,
                    over < 32,
                    dir < 4,
                    land <= 32,
                    self.captured != 0,
                    always_answers(accept),
                    can_jump(h, king, taken, s),
                    victim(h, king, taken, s, d) == Some(v),
                    after == taken | bit(v),
                    left(h.enemy, after) < left(h.enemy, taken),
                    must_go_on == exists|t: int| 0 <= t < 32 && #[trigger] lands(h, king, d, v, t)
                        && can_jump(h, king || contains(h.last, t), after, t),
                    tested(self.occ),
                    tested(self.last),
                    before == old(path)@,
                    path@ == before,
                    forall|t: int| #[trigger] to_come(h.occ, king, d, land, t) ==> lands(h, king, d, v, t),
                    forall|q: Seq<u32>| #[trigger] leads_after(h, king, taken, d, v, ints(q), e) && !to_come(h.occ, king, d, land, q.first() as int)
                        ==> says(accept, before + q, false),
                decreases if land < 32 { 1 + room(d, land as int) } else { 0 },
                //@}
            {
                let crowned = king || self.last & (1 << land) != 0;
                //@{
                let ghost here = land;
                let ghost t = land as int;
                proof {
                    assert(to_come(h.occ, king, d, land, t));
                    assert(crowned == (king || contains(h.last, t)));
                    assert(may_land(h, king, taken, d, v, t) == (!must_go_on || can_jump(h, crowned, after, t)));
                }
                //@}
                if !must_go_on || self.can_jump(crowned, after, land) {
                    path.push(land);
                    if self.find(crowned, after, land, path, accept) {
                        //@{
                        proof {
                            let rest = choose|q: Seq<u32>| path@ == before.push(land) + q && #[trigger] leads(h, crowned, after, t, ints(q), e);
                            let q = seq![land] + rest;
                            assert(before + q =~= before.push(land) + rest);
                            assert(ints(q).drop_first() =~= ints(rest));
                            assert(ints(q).first() == t);
                            assert(leads_along(h, king, taken, s, d, ints(q), e));
                            leads_is(h, king, taken, s, ints(q), e);
                        }
                        //@}
                        return true;
                    }
                    path.pop();
                    //@{
                    proof {
                        assert(path@ =~= before);
                        assert forall|q: Seq<u32>| #[trigger] leads_after(h, king, taken, d, v, ints(q), e) && q.first() == here implies says(
                            accept, before + q, false) by {
                            let rest = q.drop_first();
                            assert(ints(q).len() == q.len());
                            assert(ints(q).drop_first() =~= ints(rest));
                            assert(leads(h, crowned, after, t, ints(rest), e));
                            assert(before + q =~= before.push(here) + rest);
                        }
                    }
                    //@}
                }
                land = if king { neighbour(land, dir) } else { 32 };
                //@{
                proof {
                    walk_goes_on(h.occ, king, d, here, land);
                    assert forall|q: Seq<u32>| #[trigger] leads_after(h, king, taken, d, v, ints(q), e) && !to_come(
                        h.occ, king, d, land, q.first() as int) implies says(accept, before + q, false) by {
                        assert(ints(q).len() == q.len());
                        assert(ints(q).first() == q.first() as int);
                        assert(to_come(h.occ, king, d, here, q.first() as int) == (q.first() == here || to_come(h.occ, king, d, land, q.first() as int)));
                    }
                }
                //@}
            }
            //@{
            proof {
                assert forall|q: Seq<u32>| #[trigger] leads_along(h, king, taken, s, d, ints(q), e) implies says(accept, before + q, false) by {
                    assert(leads_after(h, king, taken, d, v, ints(q), e));
                }
            }
            //@}
        }
        //@{
        proof {
            assert forall|q: Seq<u32>| #[trigger] leads(h, king, taken, s, ints(q), e) implies says(accept, before + q, false) by {
                leads_is(h, king, taken, s, ints(q), e);
            }
        }
        //@}
        false
    }
}

/// The first way to play the legal move `m` that `accept` takes: all landing squares of a capture, or the one square of a move
/// that takes nothing.
pub fn find_path<F: Fn(&[u32]) -> bool>(b: &Board, side: Color, m: Move, accept: &F) -> /*@*/(r: /*@*/Option<Vec<u32>>/*@*/)/*@*/
    //@{
    requires
        fine(b@),
        legal(b@, is_white(side), act(m)),
        always_answers(accept),
    ensures
        r is Some ==> names(b@, is_white(side), act(m), ints(r->0@)) && says(accept, r->0@, true),
        r is None ==> forall|q: Seq<u32>| #[trigger] names(b@, is_white(side), act(m), ints(q)) ==> says(accept, q, false),
    //@}
{
    //@{
    let ghost white = is_white(side);
    let ghost a = act(m);
    //@}
    let mut path = Vec::new();
    if m.captured() == 0 {
        path.push(m.to());
        //@{
        proof {
            assert(ints(path@).first() == a.end.to);
            assert forall|q: Seq<u32>| #[trigger] names(b@, white, a, ints(q)) implies q =~= path@ by {
                assert(ints(q).len() == q.len());
                assert(ints(q)[0] == q[0]);
            }
        }
        //@}
        return if accept(&path) { Some(path) } else { None };
    }
    let (enemy, last) = match side {
        Color::White => (b.black, RANK_8),
        Color::Black => (b.white, RANK_1),
    };
    let occ = b.occupied() & !m.from_bit();
    let search = Search { occ, enemy, last, to: m.to(), captured: m.captured(), king_after: m.king_after() != 0 };
    //@{
    proof {
        assert(search.hunt() == hunt(b@, white, a.from));
        assert(search.end() == a.end);
        hunts_are_sound(b@, white, a.from);
        squares_one_by_one(b.kings);
        assert(forall|q: Seq<u32>| Seq::<u32>::empty() + q =~= q);
    }
    //@}
    if search.find(b.kings & m.from_bit() != 0, 0, m.from(), &mut path, accept) { Some(path) } else { None }
}

/// A way to play the legal move `m`.
pub fn path(b: &Board, side: Color, m: Move) -> /*@*/(r: /*@*/Vec<u32>/*@*/)/*@*/
    //@{
    requires
        fine(b@),
        legal(b@, is_white(side), act(m)),
    ensures
        names(b@, is_white(side), act(m), ints(r@)),
    //@}
{
    //@{
    proof {
        let m0 = m.0;
        assert((m0 >> 37) & 31 < 32) by (bit_vector);
        let q = a_move_has_a_path(b@, is_white(side), act(m));
        assert(names(b@, is_white(side), act(m), ints(q)));
    }
    //@}
    find_path(b, side, m, &|_: &[u32]| /*@*/-> (r: bool) ensures r {/*@*/true/*@*/}/*@*/).unwrap_or_default()
}

} // verus!
