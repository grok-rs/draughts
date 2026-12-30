use crate::rules::*;
use core::mem::MaybeUninit;
use vstd::prelude::*;
use vstd::std_specs::cmp::*;
use vstd::std_specs::maybe_uninit::*;

verus! {

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Move(pub u64);

const KING_AFTER: u32 = 42;
const IRREVERSIBLE: u32 = 43;

//@{
/// What a move says.
pub open spec fn act(m: Move) -> Act {
    Act {
        from: ((m.0 >> 32) & 31) as int,
        end: End { to: ((m.0 >> 37) & 31) as int, taken: m.0 as u32, king: (m.0 >> 42) & 1 == 1 },
    }
}

/// Bit 43 is as stated, and those above it are zero.
pub open spec fn well_formed(m: Move, irreversible: bool) -> bool {
    m.0 >> 43 == if irreversible { 1u64 } else { 0 }
}

/// A legal move as the engine writes it down: bit 43 is set for captures and moves by men.
pub open spec fn is_move(b: Pieces, white: bool, m: Move) -> bool {
    let a = act(m);
    legal(b, white, a) && well_formed(m, a.end.taken != 0 || !contains(b.kings, a.from))
}

/// The new list has the moves of the old one, and those with the property `p`.
pub open spec fn adds(old: Seq<Move>, new: Seq<Move>, irreversible: bool, p: spec_fn(Act) -> bool) -> bool {
    forall|m: Move| #[trigger] new.contains(m) <==> old.contains(m) || (well_formed(m, irreversible) && p(act(m)))
}

//@}
impl Move {
    pub const NONE: Move = Move(0);

    #[inline(always)]
    pub const fn new(from: u32, to: u32, captured: u32, king_after: bool, irreversible: bool) -> /*@*/(m: /*@*/Move/*@*/)/*@*/
        //@{
        requires
            from < 32,
            to < 32,
        ensures
            forall|n: Move| n == m <==> #[trigger] well_formed(n, irreversible)
                && act(n) == (Act { from: from as int, end: End { to: to as int, taken: captured, king: king_after } }),
        //@}
    {
        //@{
        proof {
            let k = king_after as u64;
            let i = irreversible as u64;
            let (f, t, c) = (from as u64, to as u64, captured as u64);
            let m = c | f << 32 | t << 37 | k << 42 | i << 43;
            assert forall|n: Move| n == Move(m) <==> #[trigger] well_formed(n, irreversible)
                && act(n) == (Act { from: from as int, end: End { to: to as int, taken: captured, king: king_after } }) by {
                let n = n.0;
                assert(n == m <==> n >> 43 == i && (n >> 32) & 31 == f && (n >> 37) & 31 == t && n as u32 == captured
                    && (n >> 42) & 1 == k) by (bit_vector)
                    requires
                        m == c | f << 32 | t << 37 | k << 42 | i << 43,
                        c == captured as u64,
                        f < 32,
                        t < 32,
                        k < 2,
                        i < 2,
                ;
                assert((n >> 42) & 1 == 0 || (n >> 42) & 1 == 1) by (bit_vector);
            }
        }
        //@}
        Move(
            captured as u64
                | (from as u64) << 32
                | (to as u64) << 37
                | (king_after as u64) << KING_AFTER
                | (irreversible as u64) << IRREVERSIBLE,
        )
    }

    #[inline(always)]
    pub const fn from(self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == act(self).from,
            r < 32,
        //@}
    {
        //@{
        proof {
            let m = self.0;
            assert((m >> 32) as u32 & 31 == (m >> 32) & 31 && (m >> 32) & 31 < 32) by (bit_vector);
        }
        //@}
        (self.0 >> 32) as u32 & 31
    }
    #[inline(always)]
    pub const fn to(self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == act(self).end.to,
            r < 32,
        //@}
    {
        //@{
        proof {
            let m = self.0;
            assert((m >> 37) as u32 & 31 == (m >> 37) & 31 && (m >> 37) & 31 < 32) by (bit_vector);
        }
        //@}
        (self.0 >> 37) as u32 & 31
    }
    #[inline(always)]
    pub const fn from_bit(self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == bit(act(self).from),
            0 <= act(self).from < 32,
        //@}
    {
        //@{
        proof {
            let m = self.0;
            assert((m >> 32) as u32 % 32 == (m >> 32) & 31 && (m >> 32) & 31 < 32) by (bit_vector);
        }
        //@}
        1u32.wrapping_shl((self.0 >> 32) as u32)
    }
    #[inline(always)]
    pub const fn to_bit(self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == bit(act(self).end.to),
            0 <= act(self).end.to < 32,
        //@}
    {
        //@{
        proof {
            let m = self.0;
            assert((m >> 37) as u32 % 32 == (m >> 37) & 31 && (m >> 37) & 31 < 32) by (bit_vector);
        }
        //@}
        1u32.wrapping_shl((self.0 >> 37) as u32)
    }
    #[inline(always)]
    pub const fn captured(self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == act(self).end.taken,
        //@}
    {
        self.0 as u32
    }
    /// 1 when the piece is a king after the move.
    #[inline(always)]
    pub const fn king_after(self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == if act(self).end.king { 1u32 } else { 0 },
        //@}
    {
        //@{
        proof {
            let m = self.0;
            assert((m >> 42) as u32 & 1 == (m >> 42) & 1 && ((m >> 42) & 1 == 0 || (m >> 42) & 1 == 1)) by (bit_vector);
        }
        //@}
        (self.0 >> KING_AFTER) as u32 & 1
    }
    #[inline(always)]
    pub const fn is_irreversible(self) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
        //@{
        ensures
            r == ((self.0 >> 43) & 1 == 1),
        //@}
    {
        //@{
        proof {
            let m = self.0;
            assert((m >> 43) & 1 == 0 || (m >> 43) & 1 == 1) by (bit_vector);
        }
        //@}
        (self.0 >> IRREVERSIBLE) & 1 != 0
    }
}

//@{
/// There is only one move that says this.
pub proof fn act_is_one(m: Move, n: Move, irreversible: bool)
    requires
        well_formed(m, irreversible),
        well_formed(n, irreversible),
        act(m) == act(n),
    ensures
        m == n,
{
    let (x, y) = (m.0, n.0);
    assert((x >> 42) & 1 == 0 || (x >> 42) & 1 == 1) by (bit_vector);
    assert((y >> 42) & 1 == 0 || (y >> 42) & 1 == 1) by (bit_vector);
    assert(x == y) by (bit_vector)
        requires
            x >> 43 == y >> 43,
            (x >> 32) & 31 == (y >> 32) & 31,
            (x >> 37) & 31 == (y >> 37) & 31,
            (x >> 42) & 1 == (y >> 42) & 1,
            x as u32 == y as u32,
    ;
}

/// The move that says this, as `Move::new` writes it.
pub open spec fn written(from: int, to: int, taken: u32, king: bool, irreversible: bool) -> Move {
    Move(taken as u64 | (from as u64) << 32 | ((to as u64)) << 37 | (king as u64) << 42 | (irreversible as u64) << 43)
}

pub proof fn written_is(from: int, to: int, taken: u32, king: bool, irreversible: bool)
    requires
        0 <= from < 32,
        0 <= to < 32,
    ensures
        well_formed(written(from, to, taken, king, irreversible), irreversible),
        act(written(from, to, taken, king, irreversible)) == (Act { from, end: End { to, taken, king } }),
{
    let (k, i) = (king as u64, irreversible as u64);
    let (f, t, c) = (from as u64, to as u64, taken as u64);
    let n = c | f << 32 | t << 37 | k << 42 | i << 43;
    assert(n >> 43 == i && (n >> 32) & 31 == f && (n >> 37) & 31 == t && n as u32 == taken && (n >> 42) & 1 == k) by (bit_vector)
        requires
            n == c | f << 32 | t << 37 | k << 42 | i << 43,
            c == taken as u64,
            f < 32,
            t < 32,
            k < 2,
            i < 2,
    ;
}

/// Two lists without doubles that hold the same moves are equally long.
pub proof fn same_length(a: Seq<Move>, b: Seq<Move>)
    requires
        a.no_duplicates(),
        b.no_duplicates(),
        forall|m: Move| #[trigger] a.contains(m) <==> b.contains(m),
    ensures
        a.len() == b.len(),
{
    assert(a.to_set() =~= b.to_set());
    a.unique_seq_to_set();
    b.unique_seq_to_set();
}

/// What a list and a ghost list hold together.
pub proof fn joined(a: Seq<Move>, b: Seq<Move>)
    ensures
        forall|m: Move| #[trigger] (a + b).contains(m) <==> a.contains(m) || b.contains(m),
        a.no_duplicates() && b.no_duplicates() && (forall|m: Move| #[trigger] a.contains(m) ==> !b.contains(m)) ==> (a + b).no_duplicates(),
        (a + b).no_duplicates() ==> forall|m: Move| #[trigger] a.contains(m) ==> !b.contains(m),
        (a + b).no_duplicates() ==> a.no_duplicates() && b.no_duplicates(),
{
    assert forall|m: Move| #[trigger] (a + b).contains(m) <==> a.contains(m) || b.contains(m) by {
        if (a + b).contains(m) {
            let i = choose|i: int| 0 <= i < (a + b).len() && (a + b)[i] == m;
            if i >= a.len() {
                assert(b[i - a.len()] == m);
            }
        }
        if a.contains(m) {
            let i = choose|i: int| 0 <= i < a.len() && a[i] == m;
            assert((a + b)[i] == m);
        }
        if b.contains(m) {
            let i = choose|i: int| 0 <= i < b.len() && b[i] == m;
            assert((a + b)[a.len() + i] == m);
        }
    }
    if (a + b).no_duplicates() {
        assert forall|i: int, j: int| 0 <= i < a.len() && 0 <= j < a.len() && i != j implies a[i] != a[j] by {
            assert((a + b)[i] == a[i] && (a + b)[j] == a[j]);
        }
        assert forall|i: int, j: int| 0 <= i < b.len() && 0 <= j < b.len() && i != j implies b[i] != b[j] by {
            assert((a + b)[a.len() + i] == b[i] && (a + b)[a.len() + j] == b[j]);
        }
        assert forall|m: Move| #[trigger] a.contains(m) implies !b.contains(m) by {
            if a.contains(m) && b.contains(m) {
                let i = choose|i: int| 0 <= i < a.len() && a[i] == m;
                let j = choose|j: int| 0 <= j < b.len() && b[j] == m;
                assert((a + b)[i] == (a + b)[a.len() + j]);
            }
        }
    }
    if a.no_duplicates() && b.no_duplicates() && (forall|m: Move| #[trigger] a.contains(m) ==> !b.contains(m)) {
        assert forall|i: int, j: int| 0 <= i < (a + b).len() && 0 <= j < (a + b).len() && i != j implies (a + b)[i] != (a + b)[j] by {
            if i < a.len() && j >= a.len() {
                assert(a.contains(a[i]) && b.contains(b[j - a.len()]));
            }
            if j < a.len() && i >= a.len() {
                assert(a.contains(a[j]) && b.contains(b[i - a.len()]));
            }
        }
    }
}

pub proof fn pushed(old: Seq<Move>, m: Move)
    ensures
        forall|n: Move| #[trigger] old.push(m).contains(n) <==> old.contains(n) || n == m,
{
    assert forall|n: Move| #[trigger] old.push(m).contains(n) <==> old.contains(n) || n == m by {
        if old.contains(n) {
            let i = choose|i: int| 0 <= i < old.len() && old[i] == n;
            assert(old.push(m)[i] == n);
        }
        assert(old.push(m)[old.len() as int] == m);
    }
}
//@}

/// Capacity of a move list. Quiet moves cannot exceed it (see
/// `movegen::quiets`). The largest counts a hill climb over valid boards found
/// are 68 of either kind.
pub const MAX_MOVES: usize = 256;

pub struct MoveList {
    len: usize,
    moves: [MaybeUninit<Move>; MAX_MOVES],
}

//@{
/// The derived comparison compares the number in a move.
impl PartialEqSpecImpl for Move {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &Move) -> bool {
        *self == *other
    }
}

/// The standard library's function for slices, like those that Verus specifies for single values.
pub assume_specification<T>[ <[MaybeUninit<T>]>::assume_init_ref ](s: &[MaybeUninit<T>]) -> (r: &[T])
    requires
        forall|i: int| 0 <= i < s@.len() ==> (#[trigger] s@[i]).mem_contents().is_init(),
    ensures
        r@.len() == s@.len(),
        forall|i: int| 0 <= i < s@.len() ==> #[trigger] r@[i] == s@[i].mem_contents().value(),
;

/// A full list stops the program: `push` indexes an array of `MAX_MOVES`, and Rust checks the index. What is proved about
/// the lists therefore holds whenever the generator returns.
#[verifier::external_body]
fn a_full_list_stops_here()
    ensures
        false,
{
    panic!()
}

impl View for MoveList {
    type V = Seq<Move>;

    closed spec fn view(&self) -> Seq<Move> {
        Seq::new(self.len as nat, |i: int| self.moves[i].mem_contents().value())
    }
}

//@}
impl MoveList {
    //@{
    #[verifier::type_invariant]
    spec fn first_ones_are_written(self) -> bool {
        self.len <= MAX_MOVES && forall|i: int| 0 <= i < self.len ==> (#[trigger] self.moves[i]).mem_contents().is_init()
    }

    //@}
    #[inline(always)]
    pub const fn new() -> /*@*/(r: /*@*/MoveList/*@*/)/*@*/
        //@{
        ensures
            r@.len() == 0,
        //@}
    {
        MoveList { len: 0, moves: [MaybeUninit::uninit(); MAX_MOVES] }
    }

    #[inline(always)]
    pub fn clear(&mut self)
        //@{
        ensures
            final(self)@.len() == 0,
        //@}
    {
        self.len = 0;
    }

    #[inline(always)]
    pub fn push(&mut self, m: Move)
        //@{
        ensures
            final(self)@ == old(self)@.push(m),
        //@}
    {
        //@{
        proof {
            use_type_invariant(&*self);
        }
        if self.len >= MAX_MOVES {
            a_full_list_stops_here();
        }
        //@}
        self.moves[self.len].write(m);
        self.len += 1;
        //@{
        assert(self@ =~= old(self)@.push(m));
        //@}
    }
}

impl core::ops::Deref for MoveList {
    type Target = [Move];
    #[inline(always)]
    fn deref(&self) -> /*@*/(r: /*@*/&[Move]/*@*/)/*@*/
        //@{
        ensures
            r@ == self@,
            r@.len() <= MAX_MOVES,
        //@}
    {
        //@{
        proof {
            use_type_invariant(self);
        }
        //@}
        // SAFETY: `push` initialised the first `len` slots.
        unsafe { self.moves.get_unchecked(..self.len).assume_init_ref() }
    }
}

} // verus!
