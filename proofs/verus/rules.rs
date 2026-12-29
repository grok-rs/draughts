//! The rules of Russian draughts, as in `../Shashki/Rules.lean`, which quotes the sentences they come from.
//!
//! A square is a number below 32; `file` and `rank` say where it is. A set of squares is a `u32`.

use vstd::prelude::*;

verus! {

// ---- The board ----

/// 0 is file a.
pub open spec fn file(s: int) -> int {
    seq![
        4int, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3,
    ][s]
}

/// 0 is rank 1.
pub open spec fn rank(s: int) -> int {
    seq![
        4int, 5, 6, 7, 2, 3, 4, 5, 6, 7, 0, 1, 4, 5, 6, 7, 0, 1, 2, 3, 6, 7, 0, 1, 2, 3, 4, 5, 0, 1, 2, 3,
    ][s]
}

/// The number of the dark square on a file and a rank, see `bitboard.rs`.
pub open spec fn number(f: int, r: int) -> int {
    (28 + (f + r) / 2 + 7 * ((r + 8 - f) / 2) + 32 - 28) % 32
}

/// One diagonal step, if it stays on the board. Directions: 0 up-left, 1 up-right, 2 down-right, 3 down-left.
pub open spec fn step(d: int, s: int) -> Option<int> {
    let f = file(s) + if d == 0 || d == 3 { -1int } else { 1 };
    let r = rank(s) + if d == 0 || d == 1 { 1int } else { -1 };
    if 0 <= f < 8 && 0 <= r < 8 { Some(number(f, r)) } else { None }
}

pub open spec fn contains(set: u32, s: int) -> bool {
    (set >> (s as u32)) & 1 == 1
}

pub open spec fn bit(s: int) -> u32 {
    1u32 << (s as u32)
}

/// Steps to the edge of the board.
pub open spec fn room(d: int, s: int) -> nat {
    let up = if d == 0 || d == 1 { 7 - rank(s) } else { rank(s) };
    let side = if d == 0 || d == 3 { file(s) } else { 7 - file(s) };
    (if up < side { up } else { side }) as nat
}

/// `t` is reached from `s` in direction `d` over empty squares, and is empty itself.
pub open spec fn slides(occ: u32, d: int, s: int, t: int) -> bool
    decreases room(d, s),
    when 0 <= d < 4 && 0 <= s < 32
    via slides_ends
{
    match step(d, s) {
        Some(u) => !contains(occ, u) && (t == u || slides(occ, d, u, t)),
        None => false,
    }
}

/// The first piece from `s` in direction `d`, if the square right behind it is empty.
pub open spec fn exposed(occ: u32, d: int, s: int) -> Option<int>
    decreases room(d, s),
    when 0 <= d < 4 && 0 <= s < 32
    via exposed_ends
{
    match step(d, s) {
        Some(u) => if !contains(occ, u) {
            exposed(occ, d, u)
        } else {
            match step(d, u) {
                Some(l) => if !contains(occ, l) { Some(u) } else { None },
                None => None,
            }
        },
        None => None,
    }
}

/// The same for a piece right next to `s`.
pub open spec fn exposed_next(occ: u32, d: int, s: int) -> Option<int> {
    match step(d, s) {
        Some(u) => match step(d, u) {
            Some(l) => if contains(occ, u) && !contains(occ, l) { Some(u) } else { None },
            None => None,
        },
        None => None,
    }
}

// ---- Captures ----

/// What does not change while one piece captures.
pub struct Hunt {
    /// All pieces but the capturing one. Captured ones stay until the end.
    pub occ: u32,
    pub enemy: u32,
    /// Where men become kings.
    pub last: u32,
}

/// How a capture ends.
#[verifier::ext_equal]
pub struct End {
    pub to: int,
    pub taken: u32,
    pub king: bool,
}

/// The piece that a jump from `s` in direction `d` takes. A man needs the victim next to it, a king need not.
pub open spec fn victim(h: Hunt, king: bool, taken: u32, s: int, d: int) -> Option<int> {
    match if king { exposed(h.occ, d, s) } else { exposed_next(h.occ, d, s) } {
        Some(v) => if contains(h.enemy, v) && !contains(taken, v) { Some(v) } else { None },
        None => None,
    }
}

/// Where the piece may land behind the victim: a man right behind it, a king anywhere up to the next piece.
pub open spec fn lands(h: Hunt, king: bool, d: int, v: int, t: int) -> bool {
    if king { slides(h.occ, d, v, t) } else { step(d, v) == Some(t) && !contains(h.occ, t) }
}

pub open spec fn can_jump(h: Hunt, king: bool, taken: u32, s: int) -> bool {
    ||| victim(h, king, taken, s, 0) is Some
    ||| victim(h, king, taken, s, 1) is Some
    ||| victim(h, king, taken, s, 2) is Some
    ||| victim(h, king, taken, s, 3) is Some
}

/// Taking `v` in direction `d` can be followed by landing on `t`: where some landing squares allow going on, one of
/// those has to be chosen.
pub open spec fn may_land(h: Hunt, king: bool, taken: u32, d: int, v: int, t: int) -> bool {
    &&& lands(h, king, d, v, t)
    &&& {
        ||| can_jump(h, king || contains(h.last, t), taken | bit(v), t)
        ||| forall|u: int| 0 <= u < 32 && #[trigger] lands(h, king, d, v, u)
            ==> !can_jump(h, king || contains(h.last, u), taken | bit(v), u)
    }
}

/// A capture that has come to `s` can end like `e`. `n` bounds the number of jumps.
pub open spec fn ends(h: Hunt, n: nat, king: bool, taken: u32, s: int, e: End) -> bool
    decreases n, 1nat,
{
    if can_jump(h, king, taken, s) {
        exists|d: int| 0 <= d < 4 && #[trigger] victim(h, king, taken, s, d) is Some
            && ends_after(h, n, king, taken, d, victim(h, king, taken, s, d)->0, e)
    } else {
        taken != 0 && e == End { to: s, taken, king }
    }
}

/// The same once it is decided to take `v` in direction `d`.
pub open spec fn ends_after(h: Hunt, n: nat, king: bool, taken: u32, d: int, v: int, e: End) -> bool
    decreases n, 0nat,
{
    n > 0 && exists|t: int| 0 <= t < 32 && #[trigger] may_land(h, king, taken, d, v, t)
        && ends(h, (n - 1) as nat, king || contains(h.last, t), taken | bit(v), t, e)
}

// ---- Moves ----

pub struct Pieces {
    pub white: u32,
    pub black: u32,
    /// Kings of both colours.
    pub kings: u32,
}

/// A move as the rules see it.
#[verifier::ext_equal]
pub struct Act {
    pub from: int,
    pub end: End,
}

pub open spec fn own(b: Pieces, white: bool) -> u32 {
    if white { b.white } else { b.black }
}

/// Where the men of a side become kings.
pub open spec fn last_rank(white: bool) -> int {
    if white { 7 } else { 0 }
}

/// The capturing piece is taken off the board while it moves.
pub open spec fn hunt(b: Pieces, white: bool, from: int) -> Hunt {
    Hunt {
        occ: (b.white | b.black) & !bit(from),
        enemy: own(b, !white),
        last: promotion(white),
    }
}

pub open spec fn promotion(white: bool) -> u32 {
    if white { WHITE_PROMOTES } else { BLACK_PROMOTES }
}

/// Ranks 8 and 1, see `last_ranks`.
pub spec const WHITE_PROMOTES: u32 = 0x00208208;
pub spec const BLACK_PROMOTES: u32 = 0x10410400;

pub open spec fn captures(b: Pieces, white: bool, a: Act) -> bool {
    &&& 0 <= a.from < 32
    &&& contains(own(b, white), a.from)
    &&& ends(hunt(b, white, a.from), 32, contains(b.kings, a.from), 0, a.from, a.end)
}

pub open spec fn quiet(b: Pieces, white: bool, a: Act) -> bool {
    let occ = b.white | b.black;
    let king = contains(b.kings, a.from);
    &&& 0 <= a.from < 32
    &&& contains(own(b, white), a.from)
    &&& a.end.taken == 0
    &&& a.end.king == (king || rank(a.end.to) == last_rank(white))
    &&& if king {
        exists|d: int| 0 <= d < 4 && #[trigger] slides(occ, d, a.from, a.end.to)
    } else {
        !contains(occ, a.end.to) && if white {
            step(0, a.from) == Some(a.end.to) || step(1, a.from) == Some(a.end.to)
        } else {
            step(2, a.from) == Some(a.end.to) || step(3, a.from) == Some(a.end.to)
        }
    }
}

/// Who can capture has to.
pub open spec fn legal(b: Pieces, white: bool, a: Act) -> bool {
    captures(b, white, a) || quiet(b, white, a) && forall|c: Act| !captures(b, white, c)
}

/// The position after a move.
pub open spec fn plays(b: Pieces, white: bool, a: Act, after: Pieces) -> bool {
    &&& moved(own(b, white), own(after, white), a)
    &&& robbed(own(b, !white), own(after, !white), a)
    &&& crowned(b.kings, after.kings, a)
}

pub open spec fn moved(before: u32, after: u32, a: Act) -> bool {
    forall|s: int| 0 <= s < 32 ==> #[trigger] contains(after, s) == (s == a.end.to || contains(before, s) && s != a.from)
}

pub open spec fn robbed(before: u32, after: u32, a: Act) -> bool {
    forall|s: int| 0 <= s < 32 ==> #[trigger] contains(after, s) == (contains(before, s) && !contains(a.end.taken, s))
}

pub open spec fn crowned(before: u32, after: u32, a: Act) -> bool {
    forall|s: int| 0 <= s < 32 ==> #[trigger] contains(after, s) == if s == a.end.to {
        a.end.king
    } else {
        contains(before, s) && s != a.from && !contains(a.end.taken, s)
    }
}

// ---- The way of a move, for its text ----

/// `path` holds the landing squares of a capture that has come to `s` and ends like `e`.
pub open spec fn leads(h: Hunt, king: bool, taken: u32, s: int, path: Seq<int>, e: End) -> bool
    decreases path.len(),
{
    if can_jump(h, king, taken, s) {
        path.len() > 0 && exists|d: int| 0 <= d < 4 && #[trigger] victim(h, king, taken, s, d) is Some
            && may_land(h, king, taken, d, victim(h, king, taken, s, d)->0, path.first())
            && leads(h, king || contains(h.last, path.first()), taken | bit(victim(h, king, taken, s, d)->0), path.first(), path.drop_first(), e)
    } else {
        path.len() == 0 && taken != 0 && e == End { to: s, taken, king }
    }
}

/// The squares that the text of a move names after the one it starts from: every landing square of a capture.
pub open spec fn names(b: Pieces, white: bool, a: Act, path: Seq<int>) -> bool {
    if a.end.taken == 0 {
        path.len() == 1 && path.first() == a.end.to
    } else {
        leads(hunt(b, white, a.from), contains(b.kings, a.from), 0, a.from, path, a.end)
    }
}

// ---- The recursions above end ----

/// Every step is on the board, can be taken back and comes nearer to the edge.
pub open spec fn step_is_fine(d: int, s: int) -> bool {
    match step(d, s) {
        Some(t) => 0 <= t < 32 && t != s && step((d + 2) % 4, t) == Some(s) && room(d, t) < room(d, s),
        None => true,
    }
}

pub open spec fn steps_are_fine(i: nat) -> bool
    decreases i,
{
    i == 0 || step_is_fine((i - 1) % 4, (i - 1) / 4) && steps_are_fine((i - 1) as nat)
}

proof fn steps_are_fine_at(i: nat, j: int)
    requires
        steps_are_fine(i),
        0 <= j < i,
    ensures
        step_is_fine(j % 4, j / 4),
    decreases i,
{
    if j < i - 1 {
        steps_are_fine_at((i - 1) as nat, j);
    }
}

pub proof fn step_fine(d: int, s: int)
    requires
        0 <= d < 4,
        0 <= s < 32,
    ensures
        step_is_fine(d, s),
{
    assert(steps_are_fine(128)) by (compute_only);
    steps_are_fine_at(128, 4 * s + d);
    assert((4 * s + d) % 4 == d && (4 * s + d) / 4 == s) by (nonlinear_arith)
        requires
            0 <= d < 4,
    ;
}

#[via_fn]
proof fn slides_ends(occ: u32, d: int, s: int, t: int) {
    step_fine(d, s);
}

#[via_fn]
proof fn exposed_ends(occ: u32, d: int, s: int) {
    step_fine(d, s);
}

} // verus!
