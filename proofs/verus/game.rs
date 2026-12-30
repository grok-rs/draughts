//! The rules of drawn games, 7.2.3 to 7.2.8, as the engine reads them from the history of a game.
//!
//! The rules are stated on the sequence of positions alone, the way an arbiter would count: a window of positions in an
//! ending, the moves of the stronger side in it, the same position three times. `verdict` is proved to give a draw exactly
//! when one of them holds, and to give the right reason. How `quiet_plies` follows from the moves is proved at the end.

use crate::bitboard::MAIN_ROAD;
use crate::board::*;
use crate::legal::fine;
use crate::lemmas::*;
use crate::movegen::legal_moves;
use crate::moves::*;
use crate::once::count_ones_is;
use crate::rules::*;
use vstd::prelude::*;

verus! {

//@{
// ---- The rules ----

pub open spec fn ones(x: u32) -> nat {
    vstd::bits::nat_count_ones(x as nat)
}

pub open spec fn side_pieces(p: Position, white: bool) -> u32 {
    if white { p.board.white } else { p.board.black }
}

pub open spec fn pieces(p: Position, white: bool) -> nat {
    ones(side_pieces(p, white))
}

pub open spec fn kings(p: Position, white: bool) -> nat {
    ones(side_pieces(p, white) & p.board.kings)
}

/// Pieces and kings of each side: what "the relation of forces" means.
pub open spec fn forces(p: Position) -> (nat, nat, nat, nat) {
    (pieces(p, true), pieces(p, false), kings(p, true), kings(p, false))
}

/// A piece of this side stands on the long diagonal a1–h8.
pub open spec fn on_main_road(p: Position, white: bool) -> bool {
    exists|s: int| 0 <= s < 32 && #[trigger] contains(side_pieces(p, white), s) && file(s) == rank(s)
}

/// The other side has one piece, and it is a king.
pub open spec fn against_lone_king(p: Position, white: bool) -> bool {
    pieces(p, !white) == 1 && kings(p, !white) == 1
}

/// 7.2.7 and 7.2.8: two kings, a king and a man, or one king against a lone king, and three pieces with a king among
/// them against a lone king on the long diagonal.
pub open spec fn five_ending(p: Position, white: bool) -> bool {
    &&& against_lone_king(p, white)
    &&& kings(p, white) >= 1
    &&& pieces(p, white) <= 2 || pieces(p, white) == 3 && on_main_road(p, !white)
}

/// 7.2.4: three kings or more against a lone king, wherever it stands.
pub open spec fn three_kings_ending(p: Position, white: bool) -> bool {
    against_lone_king(p, white) && kings(p, white) >= 3
}

pub open spec fn in_ending(p: Position, side: Color, five: bool) -> bool {
    if five { five_ending(p, side == Color::White) } else { three_kings_ending(p, side == Color::White) }
}

pub open spec fn total_pieces(p: Position) -> nat {
    pieces(p, true) + pieces(p, false)
}

/// Position `j` belongs to the ending that the last position is in: a capture begins another one.
pub open spec fn same_ending(h: Seq<Position>, j: int, side: Color, five: bool) -> bool {
    in_ending(h[j], side, five) && total_pieces(h[j]) == total_pieces(h.last())
}

/// Moves of this side from the positions `s` to `e - 1`.
pub open spec fn turns(h: Seq<Position>, side: Color, s: int, e: int) -> nat
    decreases e - s,
{
    if e <= s { 0 } else { (if h[s].side == side { 1nat } else { 0 }) + turns(h, side, s + 1, e) }
}

/// The game is in the ending, and has been from position `s` on, in which this side has made `n` moves.
pub open spec fn lasted(h: Seq<Position>, side: Color, five: bool, n: nat) -> bool {
    &&& h.len() > 0
    &&& in_ending(h.last(), side, five)
    &&& exists|s: int|
        0 <= s < h.len() && (forall|j: int| s <= j < h.len() - 1 ==> #[trigger] same_ending(h, j, side, five))
            && #[trigger] turns(h, side, s, h.len() - 1) >= n
}

pub open spec fn same_position(p: Position, q: Position) -> bool {
    p.side == q.side && p.board == q.board
}

/// 7.2.3: the last position, with the same side to move, has been seen twice before.
pub open spec fn repeated(h: Seq<Position>) -> bool {
    &&& h.len() > 0
    &&& exists|i: int, j: int|
        #![trigger same_position(h[i], h.last()), same_position(h[j], h.last())]
        0 <= i < j < h.len() - 1 && same_position(h[i], h.last()) && same_position(h[j], h.last())
}

/// The forces of the last position have not changed in the `plies` before it.
pub open spec fn kept(h: Seq<Position>, plies: int) -> bool {
    plies < h.len() && forall|j: int| h.len() - 1 - plies <= j < h.len() - 1 ==> #[trigger] forces(h[j]) == forces(h.last())
}

/// 7.2.6: with kings on both sides, 30 moves each in endings of four or five pieces, 60 in endings of six or seven.
pub open spec fn unchanged(h: Seq<Position>) -> bool {
    let (w, b, wk, bk) = forces(h.last());
    &&& h.len() > 0
    &&& wk >= 1 && bk >= 1
    &&& 4 <= w + b <= 5 && kept(h, 60) || 6 <= w + b <= 7 && kept(h, 120)
}

/// This side can capture.
pub open spec fn can_take(b: Pieces, white: bool) -> bool {
    exists|a: Act| captures(b, white, a)
}

/// The side to move has to capture, and whatever it takes, the other side can capture next. The five-move rule counts
/// such a position as a win, see `IDF.md`.
pub open spec fn recaptured(p: Position) -> bool {
    let (b, w) = (p.board@, white_to_move(p));
    &&& can_take(b, w)
    &&& forall|m: Move, after: Pieces|
        #![trigger is_move(b, w, m), plays(b, w, act(m), after)]
        is_move(b, w, m) && plays(b, w, act(m), after) ==> can_take(after, !w)
}

/// The side that made the last move.
pub open spec fn last_mover(h: Seq<Position>) -> Color {
    if h.last().side == Color::White { Color::Black } else { Color::White }
}

/// 7.2.3 to 7.2.8.
pub open spec fn drawn(h: Seq<Position>) -> bool {
    &&& h.len() > 0
    &&& {
        ||| repeated(h)
        ||| h.last().quiet_plies >= 30
        ||| unchanged(h)
        ||| lasted(h, last_mover(h), true, 5) && !recaptured(h.last())
        ||| lasted(h, last_mover(h), false, 15)
    }
}

// ---- Lemmas ----

/// The derived comparison compares the colours.
impl vstd::std_specs::cmp::PartialEqSpecImpl for Color {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &Color) -> bool {
        *self == *other
    }
}

proof fn fewer(a: u32, b: u32, k: nat)
    requires
        k <= 32,
    ensures
        count(a & b, k) <= count(a, k),
    decreases k,
{
    if k > 0 {
        fewer(a, b, (k - 1) as nat);
        let t = (k - 1) as u32;
        assert(t < 32 ==> (((a & b) >> t) & 1 == 1 ==> (a >> t) & 1 == 1)) by (bit_vector);
    }
}

proof fn count_is(x: u32)
    ensures
        x.count_ones() as nat == ones(x),
        ones(x) <= 32,
{
    count_ones_is(x);
    vstd::std_specs::bits::axiom_u32_count_ones(x);
}

proof fn main_road(x: u32)
    ensures
        (x & MAIN_ROAD != 0) == exists|s: int| 0 <= s < 32 && #[trigger] contains(x, s) && file(s) == rank(s),
{
    assert(forall|s: int| 0 <= s < 32 ==> #[trigger] contains(MAIN_ROAD, s) == (file(s) == rank(s))) by {
        assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(MAIN_ROAD, s) == (file(s) == rank(s)) by {
            let t = s as u32;
            assert(contains(MAIN_ROAD, s) == (t < 4 || t >= 28)) by {
                assert(t < 32 ==> (((0xF000_000Fu32 >> t) & 1 == 1) == (t < 4 || t >= 28))) by (bit_vector);
            }
        }
    }
    assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(x & MAIN_ROAD, s) == (contains(x, s) && contains(MAIN_ROAD, s)) by {
        let t = s as u32;
        assert(t < 32 ==> ((((x & 0xF000_000Fu32) >> t) & 1 == 1) == (((x >> t) & 1 == 1) && ((0xF000_000Fu32 >> t) & 1 == 1)))) by (bit_vector);
    }
    if x & MAIN_ROAD == 0 {
        assert forall|s: int| 0 <= s < 32 && #[trigger] contains(x, s) implies file(s) != rank(s) by {
            assert(!contains(0u32, s)) by {
                let t = s as u32;
                assert(t < 32 ==> (0u32 >> t) & 1 != 1) by (bit_vector);
            }
        }
    } else {
        if forall|s: int| 0 <= s < 32 ==> !#[trigger] contains(x & MAIN_ROAD, s) {
            assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(x & MAIN_ROAD, s) == contains(0u32, s) by {
                let t = s as u32;
                assert(t < 32 ==> (0u32 >> t) & 1 != 1) by (bit_vector);
            }
            same_set(x & MAIN_ROAD, 0);
        }
    }
}

/// A move leads to one position only.
proof fn plays_once(b: Pieces, w: bool, a: Act, x: Pieces, y: Pieces)
    requires
        plays(b, w, a, x),
        plays(b, w, a, y),
    ensures
        x == y,
{
    assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(own(x, w), s) == contains(own(y, w), s) by {
        assert(contains(own(x, w), s) == (s == a.end.to || contains(own(b, w), s) && s != a.from));
        assert(contains(own(y, w), s) == (s == a.end.to || contains(own(b, w), s) && s != a.from));
    }
    let v = !w;
    assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(own(x, v), s) == contains(own(y, v), s) by {
        assert(contains(own(x, v), s) == (contains(own(b, v), s) && !contains(a.end.taken, s)));
        assert(contains(own(y, v), s) == (contains(own(b, v), s) && !contains(a.end.taken, s)));
    }
    assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(x.kings, s) == contains(y.kings, s) by {
        assert(crowned(b.kings, x.kings, a) && crowned(b.kings, y.kings, a));
    }
    same_set(own(x, w), own(y, w));
    same_set(own(x, v), own(y, v));
    same_set(x.kings, y.kings);
}

pub open spec fn times(h: Seq<Position>, p: Position, k: int) -> nat
    decreases k,
{
    if k <= 0 { 0 } else { times(h, p, k - 1) + if same_position(h[k - 1], p) { 1nat } else { 0 } }
}

proof fn seen_once(h: Seq<Position>, p: Position, k: int)
    requires
        0 <= k <= h.len(),
    ensures
        (times(h, p, k) >= 1) == exists|i: int| 0 <= i < k && #[trigger] same_position(h[i], p),
    decreases k,
{
    if k > 0 {
        seen_once(h, p, k - 1);
        if same_position(h[k - 1], p) {
            assert(same_position(h[k - 1], p));
        }
    }
}

proof fn seen_twice(h: Seq<Position>, p: Position, k: int)
    requires
        0 <= k <= h.len(),
    ensures
        (times(h, p, k) >= 2) == exists|i: int, j: int|
            #![trigger same_position(h[i], p), same_position(h[j], p)]
            0 <= i < j < k && same_position(h[i], p) && same_position(h[j], p),
    decreases k,
{
    if k > 0 {
        seen_twice(h, p, k - 1);
        seen_once(h, p, k - 1);
        if same_position(h[k - 1], p) && times(h, p, k - 1) >= 1 {
            let i = choose|i: int| 0 <= i < k - 1 && #[trigger] same_position(h[i], p);
            assert(same_position(h[i], p) && same_position(h[k - 1], p));
        }
        if exists|i: int, j: int|
            #![trigger same_position(h[i], p), same_position(h[j], p)]
            0 <= i < j < k && same_position(h[i], p) && same_position(h[j], p) {
            let (i, j) = choose|i: int, j: int|
                #![trigger same_position(h[i], p), same_position(h[j], p)]
                0 <= i < j < k && same_position(h[i], p) && same_position(h[j], p);
            if j < k - 1 {
                assert(same_position(h[i], p) && same_position(h[j], p));
            } else {
                assert(same_position(h[i], p));
            }
        }
    }
}

proof fn turns_grow(h: Seq<Position>, side: Color, s: int, t: int, e: int)
    requires
        s <= t,
    ensures
        turns(h, side, s, e) >= turns(h, side, t, e),
    decreases t - s,
{
    if s < t {
        turns_grow(h, side, s + 1, t, e);
    }
}

// ---- 7.2.5 from the moves ----

/// Each position follows from the one before by a legal move, as `Position::make` plays it.
pub open spec fn game(h: Seq<Position>, moves: Seq<Move>) -> bool {
    &&& h.len() == moves.len() + 1
    &&& forall|i: int| 0 <= i < moves.len() ==> #[trigger] follows(h[i], moves[i], h[i + 1])
}

pub open spec fn follows(p: Position, m: Move, q: Position) -> bool {
    &&& is_move(p.board@, white_to_move(p), m)
    &&& plays(p.board@, white_to_move(p), act(m), q.board@)
    &&& white_to_move(q) == !white_to_move(p)
    &&& q.quiet_plies as int == if (m.0 >> 43) & 1 == 1 { 0 } else { p.quiet_plies as int + 1 }
}

/// A king moved, and took nothing.
pub open spec fn king_move(p: Position, m: Move) -> bool {
    act(m).end.taken == 0 && contains(p.board.kings, act(m).from)
}

/// The moves from `i - k` to `i - 1` were king moves.
pub open spec fn kings_only(h: Seq<Position>, moves: Seq<Move>, i: int, k: int) -> bool {
    k <= i && forall|j: int| i - k <= j < i ==> #[trigger] king_move(h[j], moves[j])
}

proof fn counted(h: Seq<Position>, moves: Seq<Move>, i: int)
    requires
        game(h, moves),
        h[0].quiet_plies == 0,
        0 <= i < h.len(),
    ensures
        forall|k: int| 0 <= k ==> (h[i].quiet_plies >= k) == #[trigger] kings_only(h, moves, i, k),
    decreases i,
{
    if i > 0 {
        counted(h, moves, i - 1);
        let (p, m) = (h[i - 1], moves[i - 1]);
        assert(follows(h[i - 1], moves[i - 1], h[(i - 1) + 1]));
        assert(follows(p, m, h[i]));
        let x = m.0;
        assert(x >> 43 == 1u64 || x >> 43 == 0u64 ==> (((x >> 43) & 1 == 1) == (x >> 43 == 1u64))) by (bit_vector);
        assert forall|k: int| 0 <= k implies (h[i].quiet_plies >= k) == #[trigger] kings_only(h, moves, i, k) by {
            if k > 0 {
                if king_move(p, m) {
                    assert(kings_only(h, moves, i, k) == kings_only(h, moves, i - 1, k - 1));
                } else {
                    assert(!kings_only(h, moves, i, k));
                }
            }
        }
    }
}

/// In a game from a position with a fresh clock, `quiet_plies >= 30` says that the last 30 moves, 15 by each side, were
/// moves of kings that took nothing.
pub proof fn fifteen_moves_of_kings(h: Seq<Position>, moves: Seq<Move>)
    requires
        game(h, moves),
        h[0].quiet_plies == 0,
    ensures
        (h.last().quiet_plies >= 30) == kings_only(h, moves, h.len() - 1, 30),
{
    counted(h, moves, h.len() - 1);
    assert((h.last().quiet_plies >= 30) == kings_only(h, moves, h.len() - 1, 30));
}

/// `Position::make` plays a game in this sense.
pub proof fn make_follows(p: Position, m: Move, q: Position)
    requires
        is_move(p.board@, white_to_move(p), m),
        plays(p.board@, white_to_move(p), act(m), q.board@),
        white_to_move(q) == !white_to_move(p),
        q.quiet_plies == if (m.0 >> 43) & 1 == 1 { 0 } else { (p.quiet_plies + 1) as u32 },
        p.quiet_plies < u32::MAX,
    ensures
        follows(p, m, q),
{
}

//@}
/// Why a game is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Draw {
    Repetition,
    Quiet,
    Unchanged,
    FiveMoves,
    ThreeKings,
}

/// White and black pieces, then white and black kings.
fn material(p: &Position) -> /*@*/(r: /*@*/(u32, u32, u32, u32)/*@*/)/*@*/
    //@{
    ensures
        r.0 as nat == pieces(*p, true),
        r.1 as nat == pieces(*p, false),
        r.2 as nat == kings(*p, true),
        r.3 as nat == kings(*p, false),
        r.0 <= 32 && r.1 <= 32,
        r.2 <= r.0 && r.3 <= r.1,
    //@}
{
    let b = p.board;
    //@{
    proof {
        count_is(b.white);
        count_is(b.black);
        count_is(b.white & b.kings);
        count_is(b.black & b.kings);
        count_ones_is(b.white);
        count_ones_is(b.black);
        count_ones_is(b.white & b.kings);
        count_ones_is(b.black & b.kings);
        fewer(b.white, b.kings, 32);
        fewer(b.black, b.kings, 32);
    }
    //@}
    (b.white.count_ones(), b.black.count_ones(), (b.white & b.kings).count_ones(), (b.black & b.kings).count_ones())
}

/// The moves `side` has against a lone king, or 0.
fn limit(p: &Position, side: Color) -> /*@*/(n: /*@*/u32/*@*/)/*@*/
    //@{
    ensures
        (n == 5) == five_ending(*p, side == Color::White),
    //@}
{
    let (w, b, wk, bk) = material(p);
    //@{
    proof {
        main_road(p.board.black);
        main_road(p.board.white);
    }
    //@}
    if side == Color::White {
        lone_limit(w, b, wk, bk, p.board.black & MAIN_ROAD != 0)
    } else {
        lone_limit(b, w, bk, wk, p.board.white & MAIN_ROAD != 0)
    }
}

fn lone_limit(own:u32,other:u32,k:u32,enemy_k:u32,road:bool) -> /*@*/(n: /*@*/u32/*@*/)/*@*/
    //@{
    requires k <= own, enemy_k <= other,
    ensures
        n == 0 || n == 5 || n == 15,
        (n == 5) == (other == 1 && enemy_k == 1 && k > 0 && (own <= 2 || (own == 3 && road))),
        (n == 15) == (other == 1 && enemy_k == 1 && k >= 3 && (own > 3 || !road)),
    //@}
{
    if other != 1 || enemy_k != 1 || k == 0 {0}
    else if own <= 2 || (own == 3 && road) {5}
    else if k >= 3 {15}
    else {0}
}

/// Three kings or more against a lone king, wherever it stands.
fn three_kings(p: &Position, side: Color) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    ensures
        r == three_kings_ending(*p, side == Color::White),
    //@}
{
    let (w, b, wk, bk) = material(p);
    if side == Color::White {
        wk >= 3 && b == 1 && bk == 1
    } else {
        bk >= 3 && w == 1 && wk == 1
    }
}

fn unchanged_limit(total:u32, plies:usize) -> /*@*/(draw: /*@*/bool/*@*/)/*@*/
    //@{
    ensures draw == ((4 <= total && total <= 5 && plies / 2 >= 30)
                 || (6 <= total && total <= 7 && plies / 2 >= 60)),
    //@}
{
    ((total == 4 || total == 5) && plies >= 60) ||
    ((total == 6 || total == 7) && plies >= 120)
}

fn same(p: &Position, q: &Position) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    ensures
        r == same_position(*p, *q),
    //@}
{
    p.side == q.side && p.board.white == q.board.white && p.board.black == q.board.black && p.board.kings == q.board.kings
}

// The lone king must take, and every landing allows immediate recapture.
// Both captures reset the clocks. No search score is needed.
fn forced_recapture(p: &Position) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
    //@{
    requires
        fine(p.board@),
        p.quiet_plies < u32::MAX,
    ensures
        r == recaptured(*p),
    //@}
{
    let mut replies = MoveList::new();
    if !legal_moves(p, &mut replies) {
        return false;
    }
    let mut answers = MoveList::new();
    let mut i = 0;
    //@{
    let ghost (b, w) = (p.board@, white_to_move(*p));
    let ghost list = replies@;
    //@}
    while i < replies.len()
        //@{
        invariant
            replies@ == list,
            forall|m: Move| #[trigger] list.contains(m) <==> is_move(b, w, m),
            can_take(b, w),
            i <= list.len(),
            forall|k: int, after: Pieces| 0 <= k < i && #[trigger] plays(b, w, act(list[k]), after)
                ==> can_take(after, !w),
            fine(b),
            b == p.board@,
            w == white_to_move(*p),
            p.quiet_plies < u32::MAX,
        decreases list.len() - i,
        //@}
    {
        //@{
        proof {
            assert(list.contains(list[i as int]));
        }
        //@}
        let q = p.make(replies[i]);
        if !legal_moves(&q, &mut answers) {
            //@{
            proof {
                assert(is_move(b, w, list[i as int]) && plays(b, w, act(list[i as int]), q.board@));
            }
            //@}
            return false;
        }
        //@{
        proof {
            assert forall|k: int, after: Pieces| 0 <= k < i + 1 && #[trigger] plays(b, w, act(list[k]), after)
                implies can_take(after, !w) by {
                if k == i {
                    plays_once(b, w, act(list[k]), after, q.board@);
                }
            }
        }
        //@}
        i += 1;
    }
    //@{
    proof {
        assert forall|m: Move, after: Pieces| is_move(b, w, m) && plays(b, w, act(m), after)
            implies can_take(after, !w) by {
            assert(list.contains(m));
            let k = choose|k: int| 0 <= k < list.len() && list[k] == m;
            assert(plays(b, w, act(list[k]), after));
        }
    }
    //@}
    true
}

fn total(p: &Position) -> /*@*/(n: /*@*/u32/*@*/)/*@*/
    //@{
    ensures
        n == total_pieces(*p),
    //@}
{
    let (w, b, _, _) = material(p);
    w + b
}

/// The moves `side` made in the ending the last position is in: the five-move ending if `five`, else three kings
/// against one. A capture begins another ending, with moves of its own.
fn moves_in(history: &[Position], side: Color, five: bool) -> /*@*/(r: /*@*/usize/*@*/)/*@*/
    //@{
    requires
        history.len() > 0,
    ensures
        exists|s: int|
            0 <= s < history.len() && (forall|j: int| s <= j < history.len() - 1 ==> #[trigger] same_ending(history@, j, side, five))
                && (s == 0 || !same_ending(history@, s - 1, side, five))
                && r == #[trigger] turns(history@, side, s, history.len() - 1),
        in_ending(history@.last(), side, five) ==> forall|n: nat| #[trigger] lasted(history@, side, five, n) == (r >= n),
    //@}
{
    let n = history.len();
    let pieces = total(&history[n - 1]);
    let mut k = 1;
    let mut moves = 0;
    //@{
    let ghost h = history@;
    //@}
    while k < n
        && total(&history[n - 1 - k]) == pieces
        && if five { limit(&history[n - 1 - k], side) == 5 } else { three_kings(&history[n - 1 - k], side) }
        //@{
        invariant
            1 <= k <= n,
            n == history.len(),
            h == history@,
            pieces == total_pieces(h.last()),
            moves <= k,
            forall|j: int| n - k <= j < n - 1 ==> #[trigger] same_ending(h, j, side, five),
            moves == turns(h, side, n - k, n - 1),
        decreases n - k,
        //@}
    {
        //@{
        proof {
            assert(same_ending(h, n - 1 - k, side, five));
        }
        //@}
        if history[n - 1 - k].side == side {
            moves += 1;
        }
        //@{
        proof {
            assert(turns(h, side, n - 1 - k, n - 1) == (if h[n - 1 - k].side == side { 1nat } else { 0 }) + turns(h, side, n - k, n - 1));
        }
        //@}
        k += 1;
    }
    //@{
    proof {
        let s0 = n - k;
        if s0 > 0 {
            assert(!same_ending(h, s0 - 1, side, five));
        }
        if in_ending(h.last(), side, five) {
            assert forall|m: nat| #[trigger] lasted(h, side, five, m) == (moves >= m) by {
                if lasted(h, side, five, m) {
                    let s = choose|s: int|
                        0 <= s < h.len() && (forall|j: int| s <= j < h.len() - 1 ==> #[trigger] same_ending(h, j, side, five))
                            && #[trigger] turns(h, side, s, h.len() - 1) >= m;
                    if s < s0 {
                        assert(same_ending(h, s0 - 1, side, five));
                    }
                    turns_grow(h, side, s0, s, n - 1);
                }
                if moves >= m {
                    assert(turns(h, side, s0, h.len() - 1) >= m);
                }
            }
        }
    }
    //@}
    moves
}

/// Why the game is drawn after a legal turn. The caller first awards a win for no legal reply.
/// The five-move rule recognizes a forced recapture as a winning position.
/// More distant winning positions still require adjudication.
pub fn verdict(history: &[Position]) -> /*@*/(r: /*@*/Option<Draw>/*@*/)/*@*/
    //@{
    requires
        history.len() > 0 ==> fine(history@.last().board@),
    ensures
        r.is_some() == drawn(history@),
        r == Some(Draw::Repetition) ==> repeated(history@),
        r == Some(Draw::Quiet) ==> history@.last().quiet_plies >= 30,
        r == Some(Draw::Unchanged) ==> unchanged(history@),
        r == Some(Draw::FiveMoves) ==> lasted(history@, last_mover(history@), true, 5) && !recaptured(history@.last()),
        r == Some(Draw::ThreeKings) ==> lasted(history@, last_mover(history@), false, 15),
    //@}
{
    let n = history.len();
    if n == 0 {
        return None;
    }
    let p = history[n - 1];
    //@{
    let ghost h = history@;
    assert(p == h.last());
    //@}
    let mut seen: usize = 0;
    let mut i = 0;
    while i < n
        //@{
        invariant
            i <= n,
            n == history.len(),
            h == history@,
            seen <= i,
            seen == times(h, p, i as int),
        decreases n - i,
        //@}
    {
        if same(&history[i], &p) {
            seen += 1;
        }
        i += 1;
    }
    //@{
    proof {
        seen_twice(h, p, n - 1);
        assert(times(h, p, n as int) == times(h, p, n - 1) + 1);
    }
    //@}
    if seen >= 3 {
        return Some(Draw::Repetition);
    }
    if p.quiet_plies >= DRAW_PLIES {
        return Some(Draw::Quiet);
    }
    let (w, b, wk, bk) = material(&p);
    if wk == 0 || bk == 0 {
        return None;
    }
    let mut unchanged = 0;
    while unchanged + 1 < n && material(&history[n - 2 - unchanged]) == (w, b, wk, bk)
        //@{
        invariant
            unchanged + 1 <= n,
            n == history.len(),
            h == history@,
            (w as nat, b as nat, wk as nat, bk as nat) == forces(p),
            forall|j: int| n - 1 - unchanged <= j < n - 1 ==> #[trigger] forces(h[j]) == forces(p),
        decreases n - unchanged,
        //@}
    {
        unchanged += 1;
    }
    //@{
    proof {
        if unchanged + 1 < n {
            assert(forces(h[n - 2 - unchanged]) != forces(p));
        }
        assert(kept(h, 60) == (unchanged >= 60));
        assert(kept(h, 120) == (unchanged >= 120));
    }
    //@}
    if unchanged_limit(w + b, unchanged) {
        return Some(Draw::Unchanged);
    }
    let mover = p.side.flip();
    //@{
    proof {
        assert(mover == last_mover(h));
    }
    //@}
    if limit(&p, mover) == 5 && moves_in(history, mover, true) >= 5 && !forced_recapture(&p) {
        return Some(Draw::FiveMoves);
    }
    // Leaving the long diagonal ends the five-move ending, not the three kings against one.
    if three_kings(&p, mover) && moves_in(history, mover, false) >= 15 {
        return Some(Draw::ThreeKings);
    }
    None
}

} // verus!
