use crate::bitboard::*;
use crate::legal::*;
use crate::lemmas::*;
use crate::moves::*;
use crate::play::*;
use crate::rules::*;
use vstd::prelude::*;

verus! {

/// Quiet king plies after which the game is drawn (15 moves by each side).
pub const DRAW_PLIES: u32 = 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum Color {
    White = 0,
    Black = 1,
}

impl Color {
    #[inline(always)]
    pub const fn flip(self) -> /*@*/(r: /*@*/Color/*@*/)/*@*/
        //@{
        ensures
            (r == Color::White) == (self != Color::White),
        //@}
    {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
}

/// The side to move as a type, so the hot code is compiled once per colour
/// and never branches on it.
pub trait Side: Copy + 'static {
    /*+type Opp: Side<Opp = Self>;*/
    const COLOR: Color;
    const WHITE: bool;
    /// The rank where this side's men become kings.
    const PROMOTION: u32;
    //@{
    /// The two constants fit together.
    proof fn promotes()
        ensures
            Self::PROMOTION == if Self::WHITE { RANK_8 } else { RANK_1 },
            Self::COLOR == if Self::WHITE { Color::White } else { Color::Black },
    ;
    //@}
}

#[derive(Clone, Copy, Debug)]
pub struct White;
#[derive(Clone, Copy, Debug)]
pub struct Black;

impl Side for White {
    /*+type Opp = Black;*/
    const COLOR: Color = Color::White;
    const WHITE: bool = true;
    const PROMOTION: u32 = RANK_8;
    //@{
    proof fn promotes() {}
    //@}
}

impl Side for Black {
    /*+type Opp = White;*/
    const COLOR: Color = Color::Black;
    const WHITE: bool = false;
    const PROMOTION: u32 = RANK_1;
    //@{
    proof fn promotes() {}
    //@}
}

/// The pieces, without the side to move: 12 bytes, `Copy`, the only thing the
/// search passes down the tree.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(C)]
pub struct Board {
    pub white: u32,
    pub black: u32,
    /// Kings of both colours.
    pub kings: u32,
}

//@{
impl View for Board {
    type V = Pieces;

    open spec fn view(&self) -> Pieces {
        Pieces { white: self.white, black: self.black, kings: self.kings }
    }
}

pub proof fn colours()
    ensures
        <White as Side>::WHITE,
        !<Black as Side>::WHITE,
{
}

/// The constants of a side in terms of the rules.
pub proof fn side_is<S: Side>()
    ensures
        S::PROMOTION == promotion(S::WHITE),
        S::COLOR as usize == if S::WHITE { 0usize } else { 1 },
{
    S::promotes();
}
//@}

impl Board {
    pub const START: Board = Board { white: WHITE_START, black: BLACK_START, kings: 0 };

    #[inline(always)]
    pub fn own<S: Side>(&self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == own(self@, S::WHITE),
        //@}
    {
        if S::WHITE { self.white } else { self.black }
    }

    #[inline(always)]
    pub fn enemy<S: Side>(&self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == own(self@, !S::WHITE),
        //@}
    {
        if S::WHITE { self.black } else { self.white }
    }

    #[inline(always)]
    pub fn occupied(&self) -> /*@*/(r: /*@*/u32/*@*/)/*@*/
        //@{
        ensures
            r == self@.white | self@.black,
        //@}
    {
        self.white | self.black
    }

    /// Plays a move generated for `S` on this board.
    #[inline(always)]
    #[must_use]
    pub fn make<S: Side>(&self, m: Move) -> /*@*/(r: /*@*/Board/*@*/)/*@*/
        //@{
        requires
            fine(self@),
            legal(self@, S::WHITE, act(m)),
        ensures
            plays(self@, S::WHITE, act(m), r@),
            fine(r@),
        //@}
    {
        let from = m.from_bit();
        let to = m.to_bit();
        let keep = !m.captured();
        let own = self.own::<S>() ^ from ^ to;
        let enemy = self.enemy::<S>() & keep;
        let kings = (self.kings & keep & !from) | (m.king_after() << m.to());
        //@{
        proof {
            played(self@, S::WHITE, act(m), own, enemy, kings);
        }
        //@}
        if S::WHITE {
            Board { white: own, black: enemy, kings }
        } else {
            Board { white: enemy, black: own, kings }
        }
    }

    /// Well-formed: no square holds two pieces, no man stands on its
    /// promotion rank, at most 12 pieces a side. The move generator's bounds
    /// rely on this.
    pub fn is_valid(&self) -> /*@*/(r: /*@*/bool/*@*/)/*@*/
        //@{
        ensures
            r ==> fine(self@),
        //@}
    {
        self.white & self.black == 0
            && self.kings & !(self.white | self.black) == 0
            && self.white & !self.kings & RANK_8 == 0
            && self.black & !self.kings & RANK_1 == 0
            && self.white.count_ones() <= 12
            && self.black.count_ones() <= 12
    }
}

/// A complete game position: what FEN describes plus the draw counter.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Position {
    pub board: Board,
    pub side: Color,
    /// Consecutive plies in which only kings moved and nothing was captured.
    pub quiet_plies: u32,
}

//@{
pub open spec fn white_to_move(p: Position) -> bool {
    p.side == Color::White
}

/// The game starts from a well-formed position, so it never leaves them.
proof fn the_start_is_fine()
    ensures
        fine(Board::START@),
        white_to_move(Position::START),
{
    assert(fine(Board::START@)) by (compute);
}

//@}
impl Position {
    pub const START: Position = Position { board: Board::START, side: Color::White, quiet_plies: 0 };

    #[must_use]
    pub fn make(&self, m: Move) -> /*@*/(r: /*@*/Position/*@*/)/*@*/
        //@{
        requires
            fine(self.board@),
            legal(self.board@, white_to_move(*self), act(m)),
            self.quiet_plies < u32::MAX,
        ensures
            plays(self.board@, white_to_move(*self), act(m), r.board@),
            fine(r.board@),
            white_to_move(r) == !white_to_move(*self),
            r.quiet_plies == if (m.0 >> 43) & 1 == 1 { 0 } else { (self.quiet_plies + 1) as u32 },
        //@}
    {
        //@{
        proof {
            colours();
            assert(white_to_move(*self) ==> white_to_move(*self) == <White as Side>::WHITE);
            assert(!white_to_move(*self) ==> white_to_move(*self) == <Black as Side>::WHITE);
        }
        //@}
        let board = match self.side {
            Color::White => self.board.make::<White>(m),
            Color::Black => self.board.make::<Black>(m),
        };
        let quiet_plies = if m.is_irreversible() { 0 } else { self.quiet_plies + 1 };
        Position { board, side: self.side.flip(), quiet_plies }
    }
}

} // verus!
