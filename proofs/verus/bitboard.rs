use crate::lemmas::*;
use crate::rules::*;
use vstd::prelude::*;
use vstd::std_specs::bits::*;
use vstd::std_specs::iter::IteratorSpecImpl;

verus! {

/// File a is 0, rank 1 is 0. Only meaningful for dark squares.
pub const fn square(file: u32, rank: u32) -> /*@*/(s: /*@*/u32/*@*/)/*@*/
    //@{
    requires
        file < 8,
        rank < 8,
    ensures
        s == number(file as int, rank as int),
        s < 32,
    //@}
{
    let x = (file + rank) / 2;
    // (rank - file) / 2 up-left steps, kept non-negative modulo 32.
    let y = (rank + 8 - file) / 2; // = real + 4
    //@{
    proof {
        let z = (28 + x + 7 * y + 32 - 28) as u32;
        assert(z & 31 == z % 32) by (bit_vector);
    }
    //@}
    (28 + x + 7 * y + 32 - 28) & 31
}

//@{
pub open spec fn numbers_are_fine(i: nat) -> bool
    decreases i,
{
    i == 0 || numbers_are_fine((i - 1) as nat) && {
        let (f, r) = ((i - 1) % 8, (i - 1) / 8);
        (f + r) % 2 == 0 ==> file(number(f, r)) == f && rank(number(f, r)) == r
    }
}

proof fn numbers_are_fine_at(i: nat, j: int)
    requires
        numbers_are_fine(i),
        0 <= j < i,
        (j % 8 + j / 8) % 2 == 0,
    ensures
        file(number(j % 8, j / 8)) == j % 8,
        rank(number(j % 8, j / 8)) == j / 8,
    decreases i,
{
    if j < i - 1 {
        numbers_are_fine_at((i - 1) as nat, j);
    }
}

/// `number` gives every dark square a number of its own, the one that `file` and `rank` know.
pub proof fn number_fine(f: int, r: int)
    requires
        0 <= f < 8,
        0 <= r < 8,
        (f + r) % 2 == 0,
    ensures
        0 <= number(f, r) < 32,
        file(number(f, r)) == f,
        rank(number(f, r)) == r,
{
    assert(numbers_are_fine(64)) by (compute_only);
    assert((8 * r + f) % 8 == f && (8 * r + f) / 8 == r);
    numbers_are_fine_at(64, 8 * r + f);
}

pub open spec fn squares_are_fine(i: nat) -> bool
    decreases i,
{
    i == 0 || squares_are_fine((i - 1) as nat) && {
        let (f, r) = (file(i - 1), rank(i - 1));
        0 <= f < 8 && 0 <= r < 8 && (f + r) % 2 == 0 && number(f, r) == i - 1
    }
}

proof fn squares_are_fine_at(i: nat, s: int)
    requires
        squares_are_fine(i),
        0 <= s < i,
    ensures
        0 <= file(s) < 8,
        0 <= rank(s) < 8,
        (file(s) + rank(s)) % 2 == 0,
        number(file(s), rank(s)) == s,
    decreases i,
{
    if s < i - 1 {
        squares_are_fine_at((i - 1) as nat, s);
    }
}

pub proof fn square_fine(s: int)
    requires
        0 <= s < 32,
    ensures
        0 <= file(s) < 8,
        0 <= rank(s) < 8,
        (file(s) + rank(s)) % 2 == 0,
        number(file(s), rank(s)) == s,
{
    assert(squares_are_fine(32)) by (compute_only);
    squares_are_fine_at(32, s);
}

pub open spec fn files_ranks_are_right(t: ([u8; 32], [u8; 32])) -> bool {
    forall|s: int| #![trigger t.0[s]] #![trigger t.1[s]] 0 <= s < 32 ==> t.0[s] == file(s) && t.1[s] == rank(s)
}
//@}

const fn build_files_ranks() -> /*@*/(t: /*@*/([u8; 32], [u8; 32])/*@*/)/*@*/
    //@{
    ensures
        files_ranks_are_right(t),
    //@}
{
    let mut files = [0u8; 32];
    let mut ranks = [0u8; 32];
    let mut rank = 0;
    while rank < 8
        //@{
        invariant
            rank <= 8,
            forall|s: int| #![trigger files[s]] #![trigger ranks[s]]
                0 <= s < 32 && crate::rules::rank(s) < rank ==> files[s] == file(s) && ranks[s] == crate::rules::rank(s),
        decreases 8 - rank,
        //@}
    {
        //@{
        assert(rank & 1 == rank % 2) by (bit_vector);
        //@}
        let mut file = rank & 1;
        while file < 8
            //@{
            invariant
                rank < 8,
                file <= 9,
                file % 2 == rank % 2,
                forall|s: int| #![trigger files[s]] #![trigger ranks[s]]
                    0 <= s < 32 && (crate::rules::rank(s) < rank || crate::rules::rank(s) == rank && crate::rules::file(s) < file)
                        ==> files[s] == crate::rules::file(s) && ranks[s] == crate::rules::rank(s),
            decreases 9 - file,
            //@}
        {
            let s = square(file, rank) as usize;
            files[s] = file as u8;
            ranks[s] = rank as u8;
            //@{
            proof {
                number_fine(file as int, rank as int);
                assert forall|s2: int| 0 <= s2 < 32 && crate::rules::rank(s2) == rank && file <= crate::rules::file(s2) < file + 2
                    implies s2 == s by {
                    square_fine(s2);
                }
            }
            //@}
            file += 2;
        }
        //@{
        proof {
            assert forall|s2: int| 0 <= s2 < 32 implies crate::rules::file(s2) < 8 by {
                square_fine(s2);
            }
        }
        //@}
        rank += 1;
    }
    //@{
    proof {
        assert forall|s2: int| 0 <= s2 < 32 implies crate::rules::rank(s2) < 8 by {
            square_fine(s2);
        }
    }
    //@}
    (files, ranks)
}

/*@*/exec /*@*/const FILES_RANKS: ([u8; 32], [u8; 32])/*@*/
    ensures
        files_ranks_are_right(FILES_RANKS),
{/*@*//*+ = */build_files_ranks()/*@*/}/*@*//*+;*/
/// File (0 = a) of every square index.
pub /*@*/exec /*@*/const FILE_OF: [u8; 32]/*@*/
    ensures
        forall|s: int| 0 <= s < 32 ==> #[trigger] FILE_OF[s] == file(s),
{/*@*//*+ = */FILES_RANKS.0/*@*/}/*@*//*+;*/
/// Rank (0 = rank 1) of every square index.
pub /*@*/exec /*@*/const RANK_OF: [u8; 32]/*@*/
    ensures
        forall|s: int| 0 <= s < 32 ==> #[trigger] RANK_OF[s] == rank(s),
{/*@*//*+ = */FILES_RANKS.1/*@*/}/*@*//*+;*/

//@{
/// The squares below `k` on a file.
pub open spec fn file_set(x: int, k: nat) -> u32
    decreases k,
{
    if k == 0 { 0 } else { file_set(x, (k - 1) as nat) | if file(k - 1) == x { bit(k - 1) } else { 0 } }
}

pub proof fn file_set_is(x: int, k: nat)
    requires
        k <= 32,
    ensures
        forall|s: int| 0 <= s < 32 ==> #[trigger] contains(file_set(x, k), s) == (s < k && file(s) == x),
    decreases k,
{
    if k == 0 {
        broadcast use zero_contains;
    } else {
        file_set_is(x, (k - 1) as nat);
        let (prev, new) = (file_set(x, (k - 1) as nat), if file(k - 1) == x { bit(k - 1) } else { 0 });
        assert(file_set(x, k) == prev | new);
        assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(file_set(x, k), s) == (s < k && file(s) == x) by {
            or_contains(prev, new, s);
            zero_contains(s);
            bit_contains(k - 1, s);
        }
    }
}

/// The squares below `k` on a rank.
pub open spec fn rank_set(x: int, k: nat) -> u32
    decreases k,
{
    if k == 0 { 0 } else { rank_set(x, (k - 1) as nat) | if rank(k - 1) == x { bit(k - 1) } else { 0 } }
}

pub proof fn rank_set_is(x: int, k: nat)
    requires
        k <= 32,
    ensures
        forall|s: int| 0 <= s < 32 ==> #[trigger] contains(rank_set(x, k), s) == (s < k && rank(s) == x),
    decreases k,
{
    if k == 0 {
        broadcast use zero_contains;
    } else {
        rank_set_is(x, (k - 1) as nat);
        let (prev, new) = (rank_set(x, (k - 1) as nat), if rank(k - 1) == x { bit(k - 1) } else { 0 });
        assert(rank_set(x, k) == prev | new);
        assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(rank_set(x, k), s) == (s < k && rank(s) == x) by {
            or_contains(prev, new, s);
            zero_contains(s);
            bit_contains(k - 1, s);
        }
    }
}

//@}
const fn file_mask(file: u8) -> /*@*/(m: /*@*/u32/*@*/)/*@*/
    //@{
    ensures
        m == file_set(file as int, 32),
    //@}
{
    let mut m = 0;
    let mut s = 0;
    while s < 32
        //@{
        invariant
            s <= 32,
            m == file_set(file as int, s as nat),
        decreases 32 - s,
        //@}
    {
        //@{
        assert(m | 0 == m) by (bit_vector);
        //@}
        if FILE_OF[s] == file {
            m |= 1 << s;
        }
        s += 1;
    }
    m
}

pub const fn rank_mask(rank: u8) -> /*@*/(m: /*@*/u32/*@*/)/*@*/
    //@{
    ensures
        m == rank_set(rank as int, 32),
    //@}
{
    let mut m = 0;
    let mut s = 0;
    while s < 32
        //@{
        invariant
            s <= 32,
            m == rank_set(rank as int, s as nat),
        decreases 32 - s,
        //@}
    {
        //@{
        assert(m | 0 == m) by (bit_vector);
        //@}
        if RANK_OF[s] == rank {
            m |= 1 << s;
        }
        s += 1;
    }
    m
}

pub const FILE_A: u32 = /*@*/0x10101010/*@*//*+file_mask(0)*/;
pub const FILE_H: u32 = /*@*/0x08080808/*@*//*+file_mask(7)*/;
pub const RANK_1: u32 = /*@*/0x10410400/*@*//*+rank_mask(0)*/;
pub const RANK_8: u32 = /*@*/0x00208208/*@*//*+rank_mask(7)*/;
/// Squares with all four diagonal neighbours: the only ones where a piece can
/// be captured.
pub const INNER: u32 = !(FILE_A | FILE_H | RANK_1 | RANK_8);
/// The long diagonal a1-h8.
pub const MAIN_ROAD: u32 = 0xF000_000F;

/// Twelve white men on ranks 1-3.
pub const WHITE_START: u32 = /*@*/0x71C70C10/*@*//*+rank_mask(0) | rank_mask(1) | rank_mask(2)*/;
/// Twelve black men on ranks 6-8.
pub const BLACK_START: u32 = /*@*/0x0830E38E/*@*//*+rank_mask(5) | rank_mask(6) | rank_mask(7)*/;

//@{
/// The numbers written above are what the engine computes.
fn masks_are_right() {
    let (a, h, one, eight) = (file_mask(0), file_mask(7), rank_mask(0), rank_mask(7));
    assert(a == FILE_A && h == FILE_H && one == RANK_1 && eight == RANK_8) by {
        assert(file_set(0, 32) == FILE_A && file_set(7, 32) == FILE_H) by (compute_only);
        assert(rank_set(0, 32) == RANK_1 && rank_set(7, 32) == RANK_8) by (compute_only);
    }
    let (white, black) = (rank_mask(0) | rank_mask(1) | rank_mask(2), rank_mask(5) | rank_mask(6) | rank_mask(7));
    assert(white == WHITE_START && black == BLACK_START) by {
        assert(rank_set(0, 32) | rank_set(1, 32) | rank_set(2, 32) == WHITE_START) by (compute_only);
        assert(rank_set(5, 32) | rank_set(6, 32) | rank_set(7, 32) == BLACK_START) by (compute_only);
    }
}
//@}

/// Iterates over the set bits of a bitboard, lowest index first.
#[derive(Clone, Copy, Debug)]
pub struct Bits(pub u32);

//@{
pub open spec fn elements(m: u32) -> Seq<u32>
    decreases m,
    via elements_ends
{
    if m == 0 { seq![] } else { seq![u32_trailing_zeros(m)] + elements(m & (m - 1) as u32) }
}

#[via_fn]
proof fn elements_ends(m: u32) {
    let n = (m - 1) as u32;
    assert(m & n <= n) by (bit_vector);
}

pub proof fn without_first(m: u32)
    requires
        m != 0,
    ensures
        forall|s: int| 0 <= s < 32 ==> #[trigger] contains(m & (m - 1) as u32, s) == (contains(m, s) && s != first(m)),
{
    first_is_in(m);
    axiom_u32_trailing_zeros(m);
    let i = first(m) as u32;
    let n = (m - 1) as u32;
    assert forall|s: int| 0 <= s < 32 implies #[trigger] contains(m & n, s) == (contains(m, s) && s != first(m)) by {
        let j = s as u32;
        assert(((m & n) >> j) & 1 == 1 <==> (m >> j) & 1 == 1 && i != j) by (bit_vector)
            requires
                n == sub(m, 1),
                m != 0,
                (m >> i) & 1 == 1,
                m << sub(32, i) == 0,
                i < 32,
                j < 32,
        ;
    }
}

pub proof fn elements_are(m: u32)
    ensures
        forall|s: u32| #[trigger] elements(m).contains(s) <==> s < 32 && contains(m, s as int),
    decreases m,
{
    broadcast use sets;

    if m == 0 {
        assert forall|s: u32| #[trigger] elements(m).contains(s) <==> s < 32 && contains(m, s as int) by {
            if s < 32 {
                zero_contains(s as int);
            }
        }
    } else {
        let n = (m - 1) as u32;
        assert(m & n <= n) by (bit_vector);
        let rest = m & (m - 1) as u32;
        elements_are(rest);
        without_first(m);
        first_is_in(m);
        let f = u32_trailing_zeros(m);
        assert(elements(m) == seq![f] + elements(rest));
        assert forall|s: u32| #[trigger] elements(m).contains(s) <==> s < 32 && contains(m, s as int) by {
            if elements(m).contains(s) {
                let k = choose|k: int| 0 <= k < elements(m).len() && elements(m)[k] == s;
                if k > 0 {
                    assert(elements(rest)[k - 1] == s);
                    assert(elements(rest).contains(s));
                }
            }
            if s < 32 && contains(m, s as int) {
                if s == f {
                    assert(elements(m)[0] == s);
                } else {
                    assert(elements(rest).contains(s));
                    let k = choose|k: int| 0 <= k < elements(rest).len() && elements(rest)[k] == s;
                    assert(elements(m)[k + 1] == s);
                }
            }
        }
    }
}

impl IteratorSpecImpl for Bits {
    open spec fn obeys_prophetic_iter_laws(&self) -> bool {
        true
    }

    open spec fn remaining(&self) -> Seq<u32> {
        elements(self.0)
    }

    open spec fn produces(&self) -> Seq<bool> {
        Seq::new(elements(self.0).len(), |i: int| true)
    }

    open spec fn decrease(&self) -> Option<nat> {
        Some(elements(self.0).len())
    }

    open spec fn peek(&self, index: int) -> Option<u32> {
        None
    }
}

//@}
impl Iterator for Bits {
    type Item = u32;
    #[inline(always)]
    fn next(&mut self) -> Option<u32> {
        if self.0 == 0 {
            return None;
        }
        //@{
        proof {
            first_is_in(self.0);
            assert(elements(self.0).drop_first() =~= elements(self.0 & (self.0 - 1) as u32));
            assert(Seq::new(elements(self.0).len(), |i: int| true).drop_first()
                =~= Seq::new(elements(self.0 & (self.0 - 1) as u32).len(), |i: int| true));
        }
        //@}
        let s = self.0.trailing_zeros();
        self.0 &= self.0 - 1;
        Some(s)
    }
}

/// Step from a square as coordinates, `None`-like 32 off the board. Slow; used
/// to build tables.
pub const fn neighbour(sq: u32, dir: usize) -> /*@*/(t: /*@*/u32/*@*/)/*@*/
    //@{
    requires
        sq < 32,
        dir < 4,
    ensures
        step(dir as int, sq as int) == if t < 32 { Some(t as int) } else { None },
        t <= 32,
    //@}
{
    //@{
    proof {
        square_fine(sq as int);
    }
    //@}
    let f = FILE_OF[sq as usize] as i32;
    let r = RANK_OF[sq as usize] as i32;
    let (df, dr) = match dir {
        UP_LEFT => (-1, 1),
        UP_RIGHT => (1, 1),
        DOWN_RIGHT => (1, -1),
        _ => (-1, -1),
    };
    let (f, r) = (f + df, r + dr);
    if f < 0 || f > 7 || r < 0 || r > 7 { 32 } else { square(f as u32, r as u32) }
}

const fn build_rays() -> /*@*/(rays: /*@*/[[u32; 32]; 4]/*@*/)/*@*/
    //@{
    ensures
        rays_are_right(rays),
    //@}
{
    let mut rays = [[0u32; 32]; 4];
    let mut dir = 0;
    //@{
    broadcast use sets;
    //@}
    while dir < 4
        //@{
        invariant
            dir <= 4,
            forall|d: int, s: int, t: int| 0 <= d < 4 && 0 <= s < 32 && 0 <= t < 32
                ==> #[trigger] contains(rays[d][s], t) == (d < dir && beyond(d, s, t)),
        decreases 4 - dir,
        //@}
    {
        let mut s = 0;
        while s < 32
            //@{
            invariant
                dir < 4,
                s <= 32,
                forall|d: int, s2: int, t: int| 0 <= d < 4 && 0 <= s2 < 32 && 0 <= t < 32
                    ==> #[trigger] contains(rays[d][s2], t) == ((d < dir || d == dir && s2 < s) && beyond(d, s2, t)),
            decreases 32 - s,
            //@}
        {
            let mut t = neighbour(s, dir);
            while t < 32
                //@{
                invariant
                    dir < 4,
                    s < 32,
                    t <= 32,
                    t < 32 ==> beyond(dir as int, s as int, t as int),
                    forall|x: int| 0 <= x < 32 && t < 32 && beyond(dir as int, t as int, x) ==> beyond(dir as int, s as int, x),
                    forall|d: int, s2: int, x: int| 0 <= d < 4 && 0 <= s2 < 32 && 0 <= x < 32
                        ==> #[trigger] contains(rays[d][s2], x) == ((d < dir || d == dir && s2 < s) && beyond(d, s2, x)
                            || d == dir && s2 == s && beyond(d, s2, x) && !(t < 32 && (x == t || beyond(d, t as int, x)))),
                decreases if t < 32 { 1 + room(dir as int, t as int) } else { 0 },
                //@}
            {
                //@{
                broadcast use sets;
                proof {
                    step_fine(dir as int, t as int);
                    assert(1u32 << t == bit(t as int));
                    if beyond(dir as int, t as int, t as int) {
                        beyond_climbs(dir as int, t as int, t as int);
                    }
                }
                //@}
                rays[dir][s as usize] |= 1 << t;
                t = neighbour(t, dir);
            }
            s += 1;
        }
        dir += 1;
    }
    rays
}

/// All squares strictly beyond a square in a direction.
pub /*@*/exec /*@*/static RAY: [[u32; 32]; 4]/*@*/
    ensures
        rays_are_right(RAY),
{/*@*//*+ = */build_rays()/*@*/}/*@*//*+;*/

//@{
pub open spec fn rays_are_right(ray: [[u32; 32]; 4]) -> bool {
    forall|d: int, s: int, t: int| 0 <= d < 4 && 0 <= s < 32 && 0 <= t < 32
        ==> #[trigger] contains(ray[d][s], t) == beyond(d, s, t)
}
//@}

/// Directions. `d & 1` is the line the direction runs along.
pub const UP_LEFT: usize = 0;
pub const UP_RIGHT: usize = 1;
pub const DOWN_RIGHT: usize = 2;
pub const DOWN_LEFT: usize = 3;

} // verus!
