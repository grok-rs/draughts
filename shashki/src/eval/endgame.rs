//! Endgame principles: hand-written knowledge of endings, by method, not by
//! tables.
//!
//! A principle recognises a material, and for it *replaces* the evaluation with a
//! score that follows a staged plan, so that the search steps from one stage
//! to the next. Only the board and the side to move are seen, never the
//! clock or the ply: `Cached` and the transposition table keep values by
//! board and side alone.
//!
//! Three kings against a lone king, Petrov's triangle, judged by where the lone
//! king can go and not by where it stands:
//!
//! 1. the main road a1-h8 is ours, the lone king is off it; if it holds the
//!    road against three pieces the game is a draw (five-move rule);
//! 2. the double roads a7-g1 and b8-h2 are shut to it: each one that it can
//!    still go to without being taken costs 6 plies;
//! 3. our kings stand on the key squares c5 d6 e3 f4, each worth 3 plies, and
//!    not on d4 or e5 between them;
//! 4. it has two ways to go, then one: 4 and 10 plies. The search sees the catch
//!    from here.
//!
//! The four steps say about how many plies are left (`three`). With 25,000 nodes a
//! move that is 1.9 plies above the shortest win, and with a stage for each road
//! that we hold it was 2.8.
//!
//! Three pieces or more against a lone king, with men and a king: a run to the
//! crown until three kings stand, then Petrov's triangle. Won by method while the
//! lone king cannot stop it:
//!
//! 1. a king of ours keeps the main road and nothing hangs, now and a move
//!    later, whatever the lone king does;
//! 2. a king and two men only: the king does not stand on the main road ahead
//!    of its own man, which shuts it in, and the men are not both on one of
//!    three low lines or under it, where the lone king holds them both.
//!
//! With three pieces the way to the end is then 16 plies and 3 for each row the
//! men have to go, give or take 4, and it hardly matters where the kings stand
//! (shortest wins computed offline, without those of 9 plies or less). So the
//! score is the rows, at a higher price than that, or waiting looks as good as
//! crowning, and a little for the roads that our kings hold meanwhile.
//!
//! Four pieces or more against a lone king, a king among them: won at once,
//! wherever the lone king stands, the main road too (all but 1 in 10,000 of the
//! boards with two kings and two men to move, tables, offline). It takes about
//! 11 plies with three kings and a man and 15 with two kings, where three pieces
//! take 20 to 45, so nothing runs and nothing is given up for less than the
//! catch: `four` counts what is left of it.
//!
//! With at most two squares left to go to the lone king is nearly caught, and the
//! search looks a ply further there (`hemmed`), as it does after a check in chess.
//! Only a search that starts with a lone king does: before, it matters more
//! whether such an ending is reached than how soon it is over.
//!
//! Kings against a lone man: won while the man is far from the crown. Every
//! quiet position is won by the tables when the man has 4 rows to go against
//! one king, 3 against two and 2 against three or more, each one less if the
//! kings move; nearer, it may crown and draw. This is what the catch of a king
//! leaves against a king and a man.
//!
//! Three or more kings against a king and one or two men: not always won, so
//! the network judges it, and two principles guide the kings:
//!
//! 1. push the king off its lines: every diagonal it can still go to safely
//!    counts for it, and every safe square on them;
//! 2. the shot: give a king so that they must take, and take the king or the
//!    men so that what is left is won by a principle above.
//!
//! Two kings and a man, or more, against a king and one or two men: the network
//! judges it, but it hardly knows the main road, and saw no gain in a crown. In
//! 95% of the quiet positions the ending is won when a king of ours is on that road
//! and we move, in 8% when theirs is and we have nothing there (tables, offline).
//! So a guide again (`escorting`):
//!
//! 1. hold the main road, with a king or with the man;
//! 2. their man is harmless as long as it has three rows to go;
//! 3. run the man to the crown.
//!
//! A second judge says whether it is still won (`Evaluator::doubt`).
//!
//! Three kings against a king and a man on h8 (a1 for the other side): the man
//! shuts the main road, so its king can be driven off it. `ladder` has the
//! steps, `locked` the point of them: from f4, h4 and e7 a king is given on f6,
//! and the king that must take it stands on g7 behind its own man, lost to the
//! two that are left. Against any defence the next step is at most 9 plies
//! away, mostly 5 (tables, offline).
//!
//! Two kings and a man on c3 against a king and a man on a3 (f6 and h6 for the
//! other side): the win can take 29 of the 30 plies the rules allow, and the
//! long ones pass through one set-up, `gate`: kings on e5 and on f2 or b6. From
//! there it is at most 14 plies against any king (tables, offline). The search
//! takes the set-up for won when it can be reached in time, once in a game.

use crate::bitboard::{Bits, MAIN_ROAD, RANK_OF, square};
use crate::board::{Black, Board, Side, White};
use crate::eval::Evaluator;
use crate::eval::ends::{END, Ends, SECOND};
use crate::movegen::{captures, has_capture, king_reach, man_quiets, quiets};
use crate::moves::{Move, MoveList};
use crate::score::{EVAL_LIMIT, HURRY, METHOD, per_ply};

/// One square, from its name.
const fn at(name: &[u8; 2]) -> u32 {
    1 << square((name[0] - b'a') as u32, (name[1] - b'1') as u32)
}

const fn set(names: &[&[u8; 2]]) -> u32 {
    let (mut m, mut i) = (0, 0);
    while i < names.len() {
        m |= at(names[i]);
        i += 1;
    }
    m
}

pub const DOUBLE_A7G1: u32 = set(&[b"a7", b"b6", b"c5", b"d4", b"e3", b"f2", b"g1"]);
pub const DOUBLE_B8H2: u32 = set(&[b"b8", b"c7", b"d6", b"e5", b"f4", b"g3", b"h2"]);
pub const TRIPLE_A3F8: u32 = set(&[b"a3", b"b4", b"c5", b"d6", b"e7", b"f8"]);
pub const TRIPLE_C1H6: u32 = set(&[b"c1", b"d2", b"e3", b"f4", b"g5", b"h6"]);
pub const KOSYAK: u32 = set(&[b"a5", b"b6", b"c7", b"d8", b"e1", b"f2", b"g3", b"h4", b"b4", b"c3", b"d2", b"e7", b"f6", b"g5"]);
/// All diagonals of two squares or more: the five roads, the four sides of the
/// kosyak, the short sides of the triple roads and the two at the corners.
const LINES: [u32; 13] = [
    MAIN_ROAD,
    DOUBLE_A7G1,
    DOUBLE_B8H2,
    TRIPLE_A3F8,
    TRIPLE_C1H6,
    set(&[b"a5", b"b6", b"c7", b"d8"]),
    set(&[b"e1", b"f2", b"g3", b"h4"]),
    set(&[b"a5", b"b4", b"c3", b"d2", b"e1"]),
    set(&[b"d8", b"e7", b"f6", b"g5", b"h4"]),
    set(&[b"a3", b"b2", b"c1"]),
    set(&[b"f8", b"g7", b"h6"]),
    set(&[b"a7", b"b8"]),
    set(&[b"g1", b"h2"]),
];
/// The only squares off the five roads.
pub const CORNERS: u32 = set(&[b"a5", b"d8", b"e1", b"h4"]);
/// Where a double road crosses a triple road.
pub const KEY: u32 = set(&[b"c5", b"d6", b"e3", b"f4"]);
/// Between the key squares. With three kings one of ours stands in the way there,
/// with a fourth piece it stands well.
const CENTRE: u32 = set(&[b"d4", b"e5"]);
/// Three kings or more against a lone king that they beat are worth this or more.
pub const WON: i32 = 5000;
/// For every square the lone king can go to without being taken at once, of
/// at most `MOST_ROOM`.
const ROOM: i32 = 8;
const MOST_ROOM: i32 = 13;
/// The lone king is to move and every move of it is taken.
const CAUGHT: i32 = 6400;
/// A draw by principle: what `search::drawn_score` gives three kings against one.
pub const DRAWN: i32 = 18;
/// The same for two kings against one.
const PAIR_DRAWN: i32 = 9;
/// The half-moves of a run to the crown: at the end of it, and for every row to go
/// until three kings stand. More than it takes, so that crowning is never put off.
const RUN: i32 = 30;
const ROW: i32 = 6;
/// The low lines, each with what lies under it: a5-e1, e1-h4, and d2-f4.
const LOW: [u32; 3] = [
    set(&[b"a5", b"b4", b"c3", b"d2", b"e1", b"a3", b"b2", b"c1", b"a1"]),
    set(&[b"e1", b"f2", b"g3", b"h4", b"g1", b"h2"]),
    set(&[b"d2", b"e3", b"f4", b"f2", b"g3"]),
];
/// Kings against a man far from the crown: as sure as a caught king, and the
/// man must move, so the search finds its capture.
const RUN_DOWN: i32 = CAUGHT;
/// The shot is there: three plies from such an ending, and less than having it.
const SHOT: i32 = CAUGHT - 200;
// Two men have at most 14 rows to go.
const _: () = assert!(within(RUN + 14 * ROW) - ROOM * MOST_ROOM > METHOD + 60 * per_ply(WON));
const _: () = assert!(CAUGHT < EVAL_LIMIT && within(MOST) >= WON);

/// An evaluator that plays some endings by method, or by a network of their own.
#[derive(Debug)]
pub struct Endgame<E> {
    eval: E,
    /// Whether the principles are used.
    on: bool,
    ends: Option<Box<Ends>>,
    /// The boards of at most so many pieces are for `ends`: 0 without it.
    most: u32,
    /// The same in this search: 0 if it is one by Petrov's triangle.
    few: u32,
    /// Which searches ask `ends`.
    who: Who,
    /// Whether this search is about the catch of a lone king.
    chase: bool,
    /// The boards of at most so many pieces are shown to `ends` as a second
    /// judge in this search: 0 if there is none.
    seconded: u32,
}

/// Which searches ask the network for endings.
#[derive(Clone, Copy, Debug)]
pub struct Who {
    /// Not that of a side with three kings against a lone king: it plays by the
    /// triangle.
    pub by_triangle: bool,
    /// Only those of the weaker side of an ending,
    pub weaker: bool,
    /// and those of the stronger side, once the root has few enough pieces.
    pub stronger: bool,
}

impl Who {
    /// Whether a search of `S` from `root` asks a network for boards of at most
    /// `most` pieces.
    pub fn asks<S: Side>(self, root: &Board, most: u32) -> bool {
        let stronger = || self.stronger && root.piece_count() <= most && weaker::<S::Opp>(root);
        !(self.by_triangle && triangle::<S>(root)) && (!self.weaker || weaker::<S>(root) || stronger())
    }
}

impl<E> Endgame<E> {
    pub fn new(eval: E, on: bool) -> Endgame<E> {
        let who = Who { by_triangle: false, weaker: false, stronger: false };
        Endgame { eval, on, ends: None, most: 0, few: 0, who, chase: false, seconded: 0 }
    }

    #[cfg(feature = "visited")]
    pub(crate) fn inner(&mut self) -> &mut E {
        &mut self.eval
    }

    /// With a network for the endings of at most `most` pieces, which then need
    /// no principle, in the searches that `who` says.
    pub fn with_ends(self, ends: Ends, most: u32, who: Who) -> Endgame<E> {
        let who = Who { by_triangle: who.by_triangle && self.on, ..who };
        Endgame { ends: Some(Box::new(ends)), most, few: most, who, ..self }
    }
}

impl<E: Evaluator> Evaluator for Endgame<E> {
    #[inline(always)]
    fn evaluate<S: Side>(&mut self, b: &Board, ply: usize) -> i32 {
        if self.measured(b)
            && let Some(ends) = &mut self.ends
        {
            return ends.evaluate::<S>(b, ply);
        }
        if !self.on {
            return self.eval.evaluate::<S>(b, ply);
        }
        // In here, so that `Cached` keeps what the principles say: they try many
        // moves, and were an eighth of the time in endings.
        let guided = |score| if hunted(b) || escorting(b) { score + guide::<S>(b) } else { score };
        self.eval.judged::<S>(b, ply, || principle::<S>(b), guided)
    }

    #[inline(always)]
    fn note<S: Side>(&mut self, b: &Board) {
        self.eval.note::<S>(b);
    }

    #[inline(always)]
    fn prepare<S: Side>(&self, b: &Board) {
        match &self.ends {
            Some(ends) if self.measured(b) => ends.prepare::<S>(b),
            _ => self.eval.prepare::<S>(b),
        }
    }

    fn begin<S: Side>(&mut self, root: &Board) {
        let asked = self.who.asks::<S>(root, self.most);
        self.few = if asked { self.most } else { 0 };
        self.chase = self.on && (lone::<S>(root) || lone::<S::Opp>(root));
        // The exchanges that lead to fewer pieces would gain what it adds.
        let judged = self.on && !asked && root.piece_count() <= self.most && weaker::<S::Opp>(root);
        self.seconded = if judged { self.most } else { 0 };
    }

    #[inline(always)]
    fn measured(&self, b: &Board) -> bool {
        b.piece_count() <= self.few
    }

    #[inline(always)]
    fn fades(&self) -> bool {
        self.on
    }

    #[inline(always)]
    fn careful<S: Side>(&self, b: &Board) -> bool {
        self.on && (known(b) || escorted(b))
    }

    #[inline(always)]
    fn hemmed<S: Side>(&self, b: &Board) -> bool {
        self.chase && !self.measured(b) && lone::<S>(b) && few_ways::<S>(b)
    }

    #[inline(always)]
    fn stubborn<S: Side>(&self, root: &Board) -> bool {
        self.on && weaker::<S>(root)
    }

    #[inline(always)]
    fn thorough<S: Side>(&self, root: &Board) -> bool {
        let kings = root.own::<S>() & root.kings != 0;
        self.on && self.few == 0 && kings && root.piece_count() <= ANSWERED && weaker::<S::Opp>(root)
    }

    #[inline(always)]
    fn doubt(&self, b: &Board, ply: usize, score: i32) -> i32 {
        // The side at the root wants to win. It moves at even plies.
        let own = ply.is_multiple_of(2);
        let kings = (b.white & b.kings != 0) & (b.black & b.kings != 0);
        // Where the first judge sees little for it, the second is not worth its price.
        let open = (if own { LITTLE..=METHOD } else { -METHOD..=-LITTLE }).contains(&score);
        // A principle knows the way to the win; chances only blur its stages.
        if b.piece_count() > self.seconded || !kings || !open || known(b) || escorted(b) {
            return 0;
        }
        if own { SECOND } else { -SECOND }
    }

    #[inline(always)]
    fn second<S: Side>(&mut self, b: &Board, ply: usize) -> i32 {
        let own = ply.is_multiple_of(2);
        let more = self.ends.as_mut().map_or(0, |ends| ends.chance::<S>(b, ply, own));
        if own { more } else { -more }
    }

    #[inline(always)]
    fn proved<S: Side>(&self, b: &Board) -> Option<i32> {
        (self.on && !self.measured(b) && locked::<S>(b)).then_some(SHOT)
    }

    #[inline(always)]
    fn goal<S: Side>(&self, b: &Board) -> bool {
        self.on && !self.measured(b) && gate::<S>(b)
    }
}

/// Whether a principle knows the material: two kings or more against a lone
/// king, or kings against a lone man. A few bit operations, as it is asked at
/// every node.
#[inline(always)]
fn known(b: &Board) -> bool {
    let (white, black) = (b.white.count_ones(), b.black.count_ones());
    let kings = |p: u32| p & !b.kings == 0;
    if white == 1 && black == 1 {
        return b.kings.count_ones() == 1;
    }
    white.min(black) == 1 && white.max(black) >= 2 && if white == 1 { kings(b.black) } else { kings(b.white) }
}

/// Whether `S` has three kings or more against a lone king, and no man.
pub fn triangle<S: Side>(b: &Board) -> bool {
    b.occupied() == b.kings && b.own::<S>().count_ones() >= 3 && b.enemy::<S>().count_ones() == 1
}

/// Up to so many pieces the weaker side of an ending is `stubborn`: as many as
/// the tables of the examiner have.
const FEW: u32 = 6;

/// Up to so many pieces the stronger side of an ending is `thorough`: as many as
/// were tried.
const ANSWERED: u32 = 5;

/// Below this score there is no `doubt`: an ending that is hardly better.
const LITTLE: i32 = 30;

/// Whether `S` is the weaker side of an ending, a king counted as three men.
pub fn weaker<S: Side>(b: &Board) -> bool {
    let worth = |p: u32| p.count_ones() + 2 * (p & b.kings).count_ones();
    b.piece_count() <= FEW && worth(b.own::<S>()) < worth(b.enemy::<S>())
}

/// Men and a king, three pieces or more, against a lone king.
#[inline(always)]
fn escorted(b: &Board) -> bool {
    let (white, black) = (b.white.count_ones(), b.black.count_ones());
    let (many, lone) = if white == 1 { (b.black, b.white) } else { (b.white, b.black) };
    white.min(black) == 1 && white.max(black) >= 3 && lone & b.kings != 0 && many & b.kings != 0 && many & !b.kings != 0
}

/// Whether `S` has a king and nothing else, against three pieces or more with a
/// king.
#[inline(always)]
fn lone<S: Side>(b: &Board) -> bool {
    let (own, enemy) = (b.own::<S>(), b.enemy::<S>());
    own.count_ones() == 1 && own & b.kings != 0 && enemy.count_ones() >= 3 && enemy & b.kings != 0
}

/// Whether the lone king of `S` has at most two squares to go to where it is not
/// taken at once: the catch is near, and hangs on every move.
#[inline(never)]
fn few_ways<S: Side>(b: &Board) -> bool {
    let b = if S::WHITE { b.flipped() } else { *b };
    let mut safe =
        Bits(king_reach(b.black.trailing_zeros(), b.occupied())).filter(|&to| !has_capture::<White>(&with_king(&b, to)));
    safe.nth(2).is_none()
}

/// Three kings or more against a king and one or two men: not always won, as
/// a man can run to the crown or shield its king, so the network judges it,
/// and the guide shows the way to the catch.
#[inline(always)]
fn hunted(b: &Board) -> bool {
    let kings = |p: u32| p & !b.kings == 0 && p.count_ones() >= 3;
    let king_and_men = |p: u32| (p & b.kings).count_ones() == 1 && (2..=3).contains(&p.count_ones());
    (kings(b.white) && king_and_men(b.black)) || (kings(b.black) && king_and_men(b.white))
}

/// Two kings or more and a man or more against a king and one or two men, and
/// more pieces than they have: the network judges it, with a guide.
#[inline(always)]
fn escorting(b: &Board) -> bool {
    let leads = |many: u32, few: u32| {
        (many & b.kings).count_ones() >= 2
            && many & !b.kings != 0
            && (few & b.kings).count_ones() == 1
            && (2..=3).contains(&few.count_ones())
            && many.count_ones() >= few.count_ones()
    };
    b.piece_count() <= FEW && (leads(b.white, b.black) || leads(b.black, b.white))
}

/// The guide for the side to move `S` in a `hunted` ending or one with `escorting`
/// kings. The other side has a single king in both.
#[inline(never)]
fn guide<S: Side>(b: &Board) -> i32 {
    if (b.enemy::<S>() & b.kings).count_ones() == 1 && (b.own::<S>() & b.kings).count_ones() >= 2 {
        guidance::<S>(b, true)
    } else {
        -guidance::<S::Opp>(b, false)
    }
}

/// For the side `T` with the kings: how far the enemy king is pushed off its
/// lines, the men left where they stand, or how far our man has come.
fn guidance<T: Side>(b: &Board, to_move: bool) -> i32 {
    let (own, enemy) = (b.own::<T>(), b.enemy::<T>());
    let alone = own & !b.kings == 0;
    if alone && let Some(step) = ladder::<T>(b) {
        return RUNG * step;
    }
    let lone = enemy & b.kings;
    let safe = |to: u32| {
        let here = 1 << to;
        let (theirs, kings) = (here | (enemy & !lone), b.kings ^ lone | here);
        let after =
            if T::WHITE { Board { white: own, black: theirs, kings } } else { Board { white: theirs, black: own, kings } };
        !has_capture::<T>(&after)
    };
    let free = Bits(king_reach(lone.trailing_zeros(), b.occupied())).filter(|&to| safe(to)).fold(0, |m, to| m | 1u32 << to);
    let harmless = rows::<T::Opp>(enemy & !lone).min(HARMLESS);
    if alone {
        let hemmed = (MOST_ROOM - free.count_ones() as i32).max(0);
        let lines = LINES.iter().filter(|&&line| line & free != 0).count() as i32;
        return GUIDE + GUIDE_FAR * harmless - GUIDE_LINE * lines + GUIDE_ROOM * hemmed;
    }
    let road = if own & MAIN_ROAD != 0 {
        (lone & MAIN_ROAD == 0) as i32
    } else {
        // It is theirs too if the king can go there.
        -(((lone | if to_move { 0 } else { free }) & MAIN_ROAD != 0) as i32)
    };
    LEAD_ROAD * road + LEAD_FAR * harmless - LEAD_ROW * rows::<T>(own & !b.kings)
}

/// The rows that the first of these men of `T` has to go to the crown.
fn rows<T: Side>(men: u32) -> i32 {
    let to_go = |man: u32| if T::WHITE { 7 - RANK_OF[man as usize] as i32 } else { RANK_OF[man as usize] as i32 };
    Bits(men).map(to_go).min().unwrap_or(0)
}

/// The key set-up of `T` with two kings and a man on c3 against a king and a
/// man on a3: the kings on e5 and on f2 or b6.
#[inline(always)]
pub fn gate<T: Side>(b: &Board) -> bool {
    b.piece_count() == 5 && b.kings.count_ones() == 3 && gated::<T>(b)
}

#[inline(never)]
fn gated<T: Side>(b: &Board) -> bool {
    let b = if T::WHITE { *b } else { b.flipped() };
    let kings = b.white & b.kings;
    b.white & !b.kings == at(b"c3")
        && b.black & !b.kings == at(b"a3")
        && (kings == const { set(&[b"e5", b"f2"]) } || kings == const { set(&[b"e5", b"b6"]) })
}

/// For every step of the `ladder`.
const RUNG: i32 = 60;
const CORNER: u32 = at(b"h8");
/// The squares next to the man in the corner, on the lines that cross the road.
const BESIDE: u32 = set(&[b"h6", b"f8"]);

/// The steps against a king and a single man on h8, for the side `T` with the
/// kings: the gate, the full gate, the press, the main road, a king beside the
/// man, the clamp with f6. `None` for any other man.
fn ladder<T: Side>(b: &Board) -> Option<i32> {
    let b = if T::WHITE { *b } else { b.flipped() };
    if b.black & !b.kings != CORNER {
        return None;
    }
    let (kings, lone) = (b.white, b.black & b.kings);
    let any = |squares: u32| kings & squares != 0;
    let all = |squares: u32| kings & squares == squares;
    let beside = any(BESIDE);
    Some(if lone & MAIN_ROAD == 0 && any(MAIN_ROAD) {
        4 + beside as i32 + (beside && any(at(b"f6"))) as i32
    } else if beside {
        0
    } else if all(const { set(&[b"f4", b"h4", b"e7"]) }) || all(const { set(&[b"d6", b"d8", b"g5"]) }) {
        3
    } else if all(const { set(&[b"f4", b"h4"]) }) && any(const { set(&[b"a3", b"b4", b"c5", b"d6"]) })
        || all(const { set(&[b"d6", b"d8"]) }) && any(const { set(&[b"c1", b"d2", b"e3", b"f4"]) })
    {
        2
    } else {
        (any(const { set(&[b"d8", b"h4"]) }) && any(DOUBLE_B8H2 & !MAIN_ROAD)) as i32
    })
}

/// Two kings, to move, against a king on g7 behind its own man on h8: won with
/// a king on e7 and one on c1-f4, or on g5 and a3-d6 (tables, offline, no
/// exception). It takes nine plies to see, so the search takes it as decided.
#[inline(always)]
fn locked<S: Side>(b: &Board) -> bool {
    if b.piece_count() != 4 {
        return false;
    }
    let b = if S::WHITE { *b } else { b.flipped() };
    let pair = |guard: u32, line: u32| b.white & guard != 0 && b.white & line != 0;
    b.white & !b.kings == 0
        && b.black == at(b"g7") | CORNER
        && b.black & b.kings == at(b"g7")
        && (pair(at(b"e7"), const { set(&[b"c1", b"d2", b"e3", b"f4"]) })
            || pair(at(b"g5"), const { set(&[b"a3", b"b4", b"c5", b"d6"]) }))
}

/// A line the enemy king has lost, and a square of room. In the men exam (three
/// kings against king and man, hard starts, 25k nodes) no guide won 60%,
/// Petrov's roads and the room 65%, the lines and the room 75%, and with the
/// shot 87%; roads on top of that did worse.
const GUIDE_LINE: i32 = 32;
const GUIDE_ROOM: i32 = 4;
/// Keeps a won ending above a drawn one however many lines are left, and a crown
/// above the ending with the man: with 120 for all this a safe crown looked worse than
/// another waiting move in two positions of three.
const GUIDE: i32 = 180;
/// A man with so many rows to go or more cannot save the game by itself.
const HARMLESS: i32 = 3;
/// For every row up to `HARMLESS` that their man has to go.
const GUIDE_FAR: i32 = 40;
/// The guide of `escorting` kings: the main road held, or theirs; a row that their
/// man has to go, up to `HARMLESS`; a row that ours has to go.
const LEAD_ROAD: i32 = 40;
const LEAD_FAR: i32 = 20;
const LEAD_ROW: i32 = 16;

/// The shot in a `hunted` ending, for the side to move `S`: it has one, or it
/// has the lone king and every move of it loses at once.
#[inline(never)]
fn shooting<S: Side>(b: &Board) -> Option<i32> {
    let mut list = MoveList::new();
    quiets::<S>(b, &mut list);
    if b.own::<S>() & !b.kings == 0 && b.own::<S>().count_ones() >= 3 {
        let hit = |&m: &Move| {
            let after = b.make::<S>(m);
            if !has_capture::<S::Opp>(&after) {
                return false;
            }
            let mut replies = MoveList::new();
            captures::<S::Opp>(&after, &mut replies);
            replies.iter().all(|&r| takes_and_wins::<S>(&after.make::<S::Opp>(r)))
        };
        list.iter().any(hit).then_some(SHOT)
    } else {
        list.iter().all(|&m| takes_and_wins::<S::Opp>(&b.make::<S>(m))).then_some(-SHOT)
    }
}

/// Whether `T` can take so that nothing is left, or an ending won by principle
/// in which nothing of ours hangs.
fn takes_and_wins<T: Side>(b: &Board) -> bool {
    if !has_capture::<T>(b) {
        return false;
    }
    let mut list = MoveList::new();
    captures::<T>(b, &mut list);
    list.iter().any(|&m| {
        let left = b.make::<T>(m);
        left.enemy::<T>() == 0
            || known(&left) && !has_capture::<T::Opp>(&left) && recognise::<T::Opp>(&left).is_some_and(|score| score <= -WON)
    })
}

/// The score by principle for the side to move `S`, `None` for any other
/// material.
#[inline(always)]
pub fn principle<S: Side>(b: &Board) -> Option<i32> {
    if locked::<S>(b) {
        Some(SHOT)
    } else if known(b) {
        recognise::<S>(b)
    } else if hunted(b) {
        shooting::<S>(b)
    } else if escorted(b) {
        let strong = b.enemy::<S>().count_ones() == 1;
        // White is the side with the men.
        let score = if strong == S::WHITE { run(b, strong) } else { run(&b.flipped(), strong) };
        if strong { score } else { score.map(|s| -s) }
    } else {
        None
    }
}

#[inline(never)]
fn recognise<S: Side>(b: &Board) -> Option<i32> {
    let (own, enemy) = (b.own::<S>(), b.enemy::<S>());
    let lone_king = |p: u32| p.count_ones() == 1 && p & b.kings == p;
    let lone_man = |p: u32| p.count_ones() == 1 && p & b.kings == 0;
    let kings = |p: u32, n: u32| p & !b.kings == 0 && p.count_ones() >= n;
    if lone_man(enemy) && kings(own, 1) {
        far::<S>(b, true).then_some(RUN_DOWN)
    } else if lone_man(own) && kings(enemy, 1) {
        far::<S::Opp>(b, false).then_some(-RUN_DOWN)
    } else if lone_king(enemy) && kings(own, 3) {
        petrov::<S>(b, true)
    } else if lone_king(own) && kings(enemy, 3) {
        petrov::<S::Opp>(b, false).map(|s| -s)
    } else if lone_king(enemy) && kings(own, 2) {
        Some(pair::<S>(b, true))
    } else if lone_king(own) && kings(enemy, 2) {
        Some(-pair::<S::Opp>(b, false))
    } else {
        None
    }
}

/// Whether the lone man of the side against `T` is too far from the crown to
/// save the game (see the module's note: tables, offline, no exception).
fn far<T: Side>(b: &Board, kings_to_move: bool) -> bool {
    let rank = RANK_OF[b.enemy::<T>().trailing_zeros() as usize] as u32;
    // Black men crown on the first row, White men on the eighth.
    let rows = if T::WHITE { rank } else { 7 - rank };
    let need = match b.own::<T>().count_ones() {
        1 => 4,
        2 => 3,
        _ => 2,
    };
    rows >= need - kings_to_move as u32
}

/// The catch: a quiet move of `T` after which the lone king must take, and is
/// taken wherever it lands.
fn shot<T: Side>(b: &Board) -> bool {
    let mut list = MoveList::new();
    quiets::<T>(b, &mut list);
    list.iter().any(|&m| {
        let after = b.make::<T>(m);
        let mut replies = MoveList::new();
        captures::<T::Opp>(&after, &mut replies) && replies.iter().all(|&r| has_capture::<T>(&after.make::<T::Opp>(r)))
    })
}

/// Whether every move of the lone king lands where it is taken.
fn cornered<T: Side>(b: &Board) -> bool {
    let (kings, lone) = (b.own::<T>(), b.enemy::<T>());
    Bits(king_reach(lone.trailing_zeros(), b.occupied())).all(|to| {
        let here = 1 << to;
        let after = if T::WHITE {
            Board { white: kings, black: here, kings: kings | here }
        } else {
            Board { white: here, black: kings, kings: kings | here }
        };
        has_capture::<T>(&after)
    })
}

/// Two kings against one: a draw (five-move rule) unless it is caught now.
fn pair<T: Side>(b: &Board, strong_to_move: bool) -> i32 {
    let caught = if strong_to_move { shot::<T>(b) } else { cornered::<T>(b) };
    if caught { CAUGHT } else { PAIR_DRAWN }
}

/// What a win by method is worth that takes so many half-moves, as in `ends`.
const fn within(plies: i32) -> i32 {
    END - HURRY * plies
}

/// The half-moves that `three` says at most.
const MOST: i32 = 34;

/// Three kings against a lone king that can go to the squares `free`: the
/// half-moves to the end, about.
fn three(kings: u32, lone: u32, free: u32) -> i32 {
    if kings & MAIN_ROAD == 0 || lone & MAIN_ROAD != 0 {
        return 26;
    }
    let ways = match free.count_ones() {
        1 => 10,
        2 => 4,
        _ => 0,
    };
    20 + 6 * crossed(free) - 3 * (kings & KEY).count_ones() as i32 + 2 * (kings & CENTRE != 0) as i32 - ways
}

/// How many double roads the lone king can go to.
fn crossed(free: u32) -> i32 {
    (free & DOUBLE_A7G1 != 0) as i32 + (free & DOUBLE_B8H2 != 0) as i32
}

/// Four pieces or more, a king among them, against a lone king that can go to
/// the squares `free`: a win by method, by the half-moves to the end, about.
fn four(kings: u32, men: u32, lone: u32, free: u32) -> i32 {
    let held = |line: u32| (kings & line != 0 && lone & line == 0) as i32;
    let ways = (free.count_ones() as i32).min(3);
    let road = (lone & MAIN_ROAD != 0) as i32 - 2 * held(MAIN_ROAD);
    let net = 4 * ways + crossed(free) + road - 3 * held(DOUBLE_A7G1) * held(DOUBLE_B8H2) - 2 * (kings & CENTRE != 0) as i32;
    // A crown is worth more the fewer kings there are.
    let (first, second) = leading(men);
    let crown = match kings.count_ones() {
        1 => 6 * first + 2,
        2 => 2 * first,
        3 => first - 2,
        _ => 0,
    };
    // Half a half-move for each row of the second man: he comes when nothing else is better.
    within((net + crown).max(4)) - if men.count_ones() > 1 { HURRY / 2 * second } else { 0 }
}

/// The rows that the two leading men have to go, 7 for one that is not there.
fn leading(men: u32) -> (i32, i32) {
    Bits(men)
        .map(|man| 7 - RANK_OF[man as usize] as i32)
        .fold((7, 7), |(first, second), rows| if rows < first { (rows, first) } else { (first, second.min(rows)) })
}

/// The run of White's men to the crown against a lone king, from White's point
/// of view: a win by method, or `None` if the lone king may stop it.
#[inline(never)]
fn run(b: &Board, strong_to_move: bool) -> Option<i32> {
    let (kings, men) = (b.white & b.kings, b.white & !b.kings);
    let reach = king_reach(b.black.trailing_zeros(), b.occupied());
    let free = Bits(reach).filter(|&to| !has_capture::<White>(&with_king(b, to))).fold(0, |m, to| m | 1u32 << to);
    let room = free.count_ones() as i32;
    if if strong_to_move { shot::<White>(b) } else { room == 0 } {
        return Some(CAUGHT);
    }
    // The one set of three men that a king cannot free from a lone king on the
    // main road (tables, offline, all sets tried).
    if kings.count_ones() == 1 && men == const { set(&[b"h4", b"g5", b"h6"]) } {
        return None;
    }
    if b.white.count_ones() >= 4 {
        return Some(four(kings, men, b.black, free));
    }
    if kings.count_ones() == 1 && men.count_ones() == 2 {
        let ahead = |man: u32| Bits(kings & MAIN_ROAD).any(|king| RANK_OF[king as usize] > RANK_OF[man as usize]);
        if Bits(men & MAIN_ROAD).any(ahead) || LOW.iter().any(|&low| men & !low == 0) {
            return None;
        }
    }
    if !if strong_to_move { keeps(b, true) } else { lasts(b, true) } {
        return None;
    }
    let (first, second) = leading(men);
    let rows = if kings.count_ones() == 1 { first + second } else { first };
    // The kings do not wait for it: they take the roads.
    let held = |line: u32| (kings & line != 0 && b.black & line == 0) as i32;
    let roads = 2 * (held(DOUBLE_A7G1) + held(DOUBLE_B8H2)) + held(TRIPLE_A3F8) + held(TRIPLE_C1H6);
    Some(within(RUN + ROW * rows - roads) - ROOM * room.min(MOST_ROOM))
}

/// The board with Black's lone king on another square.
fn with_king(b: &Board, to: u32) -> Board {
    Board { white: b.white, black: 1 << to, kings: b.white & b.kings | 1 << to }
}

/// Whether White, to move, has a quiet move that leaves a king of it on the
/// main road and nothing hanging, and if `again`, for one round more.
fn keeps(b: &Board, again: bool) -> bool {
    let firm = |b: &Board| b.white & b.kings & MAIN_ROAD != 0 && !has_capture::<Black>(b);
    // It hardly ever has no such move then.
    if !again && firm(b) {
        return true;
    }
    let suits = |after: &Board| firm(after) && (!again || lasts(after, false));
    // Mostly one of the first moves will do, so the kings' are not listed.
    let mut men = MoveList::new();
    man_quiets::<White>(b, &mut men);
    let kings = b.white & b.kings;
    men.iter().any(|&m| suits(&b.make::<White>(m)))
        || Bits(kings).any(|from| {
            let left = 1u32 << from;
            let road = if kings & !left & MAIN_ROAD != 0 { !0 } else { MAIN_ROAD };
            Bits(king_reach(from, b.occupied()) & road)
                .any(|to| suits(&Board { white: b.white ^ left | 1 << to, black: b.black, kings: b.kings ^ left | 1 << to }))
        })
}

/// The same with the lone king to move.
fn lasts(b: &Board, again: bool) -> bool {
    Bits(king_reach(b.black.trailing_zeros(), b.occupied())).all(|to| {
        let after = with_king(b, to);
        has_capture::<White>(&after) || keeps(&after, again)
    })
}

/// Petrov's triangle for the side `T` with the kings, from its point of view.
fn petrov<T: Side>(b: &Board, strong_to_move: bool) -> Option<i32> {
    let (kings, lone) = (b.own::<T>(), b.enemy::<T>());
    let occ = b.occupied();
    let from = lone.trailing_zeros();
    // Whether the lone king could stand on `to` without being taken at once.
    let safe = |to: u32| {
        let here = 1 << to;
        let after = if T::WHITE {
            Board { white: kings, black: here, kings: kings | here }
        } else {
            Board { white: here, black: kings, kings: kings | here }
        };
        !has_capture::<T>(&after)
    };
    let reach = king_reach(from, occ);
    // The catch comes before every other principle.
    let free = Bits(reach).filter(|&to| safe(to)).fold(0, |m, to| m | 1u32 << to);
    let room = free.count_ones() as i32;
    if if strong_to_move { shot::<T>(b) } else { room == 0 } {
        return Some(CAUGHT);
    }
    // A lone king holds the main road against three pieces (five-move rule)
    // while no king of ours stands on it and it can go to a safe square of
    // it; when we are to move, it must already stand there. One that must
    // leave the road is lost. Four kings take it off the road in at most
    // nine plies (tables, offline).
    if kings.count_ones() > 3 {
        return Some(four(kings, 0, lone, free));
    }
    let ours = kings & MAIN_ROAD != 0;
    let holds = !ours && (!strong_to_move || lone & MAIN_ROAD != 0) && Bits(reach & MAIN_ROAD).any(safe);
    if holds {
        return Some(DRAWN);
    }
    Some(within(three(kings, lone, free)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Position;

    /// Only the winner with a king is `thorough`, and its second judge speaks only
    /// where the first sees something for it and no principle knows the way.
    #[test]
    fn the_winner_has_a_second_judge() {
        let file = crate::eval::nnue::tests::random_file(&mut 1, 128);
        let network = crate::eval::nnue::Network::from_bytes(&file).unwrap();
        let ends = Ends::new(std::sync::Arc::new(network), crate::Scale::default());
        let mut e = Endgame::new(crate::eval::hce::Handcrafted, true).with_ends(
            ends,
            5,
            Who { by_triangle: true, weaker: true, stronger: false },
        );
        let board = |fen: &str| fen.parse::<Position>().unwrap().board;
        let kings = board("W:WKa1,Kc1,c3:BKh8,h6");
        e.begin::<White>(&kings);
        assert!(e.thorough::<White>(&kings) && !e.thorough::<White>(&board("W:Wa1,c1,e1:Bf8,h8")));
        assert_eq!((e.doubt(&kings, 0, 100), e.doubt(&kings, 1, -100)), (SECOND, -SECOND));
        for (ply, score) in [(0, LITTLE - 1), (0, -100), (1, 100), (0, METHOD + 1)] {
            assert_eq!(e.doubt(&kings, ply, score), 0, "{ply} {score}");
        }
        // A lone king: by principle.
        assert_eq!(e.doubt(&board("W:WKa1,Kc1,c3:BKh8"), 0, 100), 0);
        // The weaker side has one judge, and no second.
        e.begin::<Black>(&kings);
        assert!(!e.thorough::<Black>(&kings));
        assert_eq!(e.doubt(&kings, 0, 100), 0);
    }

    #[test]
    fn masks() {
        assert_eq!(DOUBLE_A7G1, 0x8112_2440);
        assert_eq!(DOUBLE_B8H2, 0x0224_4881);
        assert_eq!(TRIPLE_A3F8, 0x0000_03F0);
        assert_eq!(TRIPLE_C1H6, 0x0FC0_0000);
        assert_eq!(KOSYAK, 0x448F_F122);
        assert_eq!(CORNERS, 0x0009_9000);
        assert_eq!(KEY, 0x0300_00C0);
        assert_eq!(!(MAIN_ROAD | DOUBLE_A7G1 | DOUBLE_B8H2 | TRIPLE_A3F8 | TRIPLE_C1H6), CORNERS);
    }

    /// Won by method whenever a king of ours stands on the main road, also
    /// before it does; found wrong by the tables, offline.
    #[test]
    fn the_road_is_ours_or_held() {
        let score = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            if p.side == crate::Color::White { principle::<White>(&p.board) } else { principle::<Black>(&p.board) }.unwrap()
        };
        for fen in ["W:WKf6,Kg7,Kd4:BKe5", "W:WKe5,Kf6,Kg7:BKh8", "W:WKc5,Kf4,Kd2:BKa5", "W:WKh8,Ka1,Kd2:BKd8"] {
            assert!(score(fen) >= WON, "{fen}");
        }
        for fen in ["B:WKe5,Ka1,Kc3:BKa3", "B:WKf6,Kg7,Kh8:BKe5"] {
            assert!(score(fen) <= -WON, "{fen}");
        }
        // Nothing of ours on the road, and the lone king on it or going there.
        assert_eq!(score("W:WKc5,Kf4,Kd2:BKd4"), DRAWN);
        assert_eq!(score("B:WKc5,Kf4,Kd2:BKd4"), -DRAWN);
    }

    #[test]
    fn only_the_weaker_side_of_an_ending_is_stubborn() {
        let stubborn = |on: bool, fen: &str| {
            let p: Position = fen.parse().unwrap();
            let e = Endgame::new(crate::eval::hce::Handcrafted, on);
            (e.stubborn::<White>(&p.board), e.stubborn::<Black>(&p.board))
        };
        assert_eq!(stubborn(true, "B:WKa1,Kc1,c3:BKh4,h6"), (false, true));
        assert_eq!(stubborn(true, "B:WKa1,c3:BKh4,Kd8,h6"), (true, false));
        assert_eq!(stubborn(true, "B:WKa1,c3:BKh4,h6"), (false, false));
        assert_eq!(stubborn(false, "B:WKa1,Kc1,c3:BKh4,h6"), (false, false));
        // Seven pieces are too many.
        assert_eq!(stubborn(true, "B:WKa1,Kc1,c3,e3:BKh4,h6,f8"), (false, false));
    }

    #[test]
    fn colours_are_symmetric() {
        for fen in ["W:WKh8,Ka1,Kd2:BKd8", "B:WKc3,Kc5,Kf4:BKh4", "W:WKb2,Kc5,Kf4:BKg7"] {
            let p: Position = fen.parse().unwrap();
            let f = p.board.flipped();
            assert_eq!(principle::<White>(&p.board), principle::<Black>(&f), "{fen}");
            assert_eq!(principle::<Black>(&p.board), principle::<White>(&f), "{fen}");
        }
    }

    #[test]
    fn kings_run_a_far_man_down() {
        let score = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            if p.side == crate::Color::White { principle::<White>(&p.board) } else { principle::<Black>(&p.board) }
        };
        // Two kings: 2 rows to go are enough if they move, 3 if the man moves.
        assert_eq!(score("W:WKa1,Kh8:Bd4"), Some(RUN_DOWN)); // d4: 3 rows from the crown
        assert_eq!(score("B:WKa1,Kh8:Bd4"), Some(-RUN_DOWN));
        assert_eq!(score("W:WKa1,Kh8:Bc3"), Some(RUN_DOWN));
        assert_eq!(score("B:WKa1,Kh8:Bc3"), None);
        assert_eq!(score("W:WKa1,Kh8:Bd2"), None);
        // Three kings: 1 row if they move, 2 if the man moves.
        assert_eq!(score("W:WKa1,Kh8,Ka7:Bd2"), Some(RUN_DOWN));
        assert_eq!(score("B:WKa1,Kh8,Ka7:Bd2"), None);
        assert_eq!(score("B:WKa1,Kh8,Ka7:Bc3"), Some(-RUN_DOWN));
        // White's man runs the other way.
        assert_eq!(score("B:We5:BKa1,Kh8"), Some(RUN_DOWN)); // e5: 3 rows from White's crown
        assert_eq!(score("B:We7:BKa1,Kh8"), None);
        // With a king beside the men, no principle: the network judges, guided.
        assert_eq!(score("W:WKa1,Kh8,Kc7:BKa5,a7"), None);
    }

    #[test]
    fn every_line_is_a_diagonal() {
        // Every square is on two lines, but a1 and h8 on one.
        for (sq, rank) in RANK_OF.iter().enumerate() {
            let lines = LINES.iter().filter(|&&l| l & 1 << sq != 0).count();
            assert_eq!(lines, if MAIN_ROAD & 1 << sq != 0 && [0, 7].contains(rank) { 1 } else { 2 }, "{sq}");
        }
    }

    #[test]
    fn the_guide_pushes_the_king_off_its_lines() {
        let guided = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            assert!(hunted(&p.board), "{fen}");
            assert_eq!(guide::<Black>(&p.board), -guide::<White>(&p.board), "{fen}");
            assert_eq!(guide::<Black>(&p.board.flipped()), guide::<White>(&p.board), "{fen}");
            guide::<White>(&p.board)
        };
        // From W:WKa3,Kd6,Ke3:BKa5,a7: the black king is kept in the corner d8, or it is let out to e1.
        let held = guided("B:WKb2,Ka5,Kd6:BKd8,a7");
        let loose = guided("B:WKe3,Ke5,Ke7:BKe1,a7");
        assert!(held > loose, "{held} {loose}");
    }

    #[test]
    fn the_shot_is_seen() {
        let score = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            let f = p.board.flipped();
            let (ours, theirs) = if p.side == crate::Color::White {
                (principle::<White>(&p.board), principle::<Black>(&f))
            } else {
                (principle::<Black>(&p.board), principle::<White>(&f))
            };
            assert_eq!(ours, theirs, "{fen}");
            ours
        };
        // 1. d6-c7! d8:b6 2. a5:c7, and the man alone is run down.
        assert_eq!(score("W:WKb2,Ka5,Kd6:BKd8,a7"), Some(SHOT));
        // The man b4 can be taken, but then the king takes b2.
        assert_eq!(score("B:WKb2,Kc3,Kd4:BKa1,a5"), None);
        // The same as the first without the king on a5.
        assert_eq!(score("W:WKb2,Kd2,Kd6:BKa5,a7"), None);
    }

    #[test]
    fn the_men_run_while_the_road_is_ours() {
        let score = |fen: &str| {
            let p: Position = fen.parse().unwrap();
            let f = p.board.flipped();
            let (ours, theirs) = if p.side == crate::Color::White {
                (principle::<White>(&p.board), principle::<Black>(&f))
            } else {
                (principle::<Black>(&p.board).map(|s| -s), principle::<White>(&f).map(|s| -s))
            };
            assert_eq!(ours, theirs, "{fen}");
            ours
        };
        // A won ending in which the score did not move for 15 moves: every row
        // gone is a step up, and so is each crown.
        let way = [
            "B:Wh2,Ka1,a3:BKf8", "B:Wg3,Ka1,a3:BKf8", "B:Wg3,Ka1,a5:BKf8", "B:Wg3,Ka1,b6:BKf8", "B:Wg3,Ka1,a7:BKf8",
            "B:Wg3,Ka1,Kb8:BKf8", "B:Wh4,Ka1,Kb8:BKf8", "B:Wh6,Ka1,Kb8:BKc1", "B:Wg7,Ka1,Kb8:BKc1", "B:WKh8,Ka1,Kb8:BKc1",
        ];
        for (fen, next) in way.iter().zip(&way[1..]) {
            let (before, after) = (score(fen).unwrap(), score(next).unwrap());
            assert!(METHOD < before && before < after && after < CAUGHT, "{fen} {before}, {next} {after}");
        }
        assert!(WON <= score(way[9]).unwrap());
        // Drawn by the tables: both men held on e1-h4, the king shut in by its
        // man, the road lost, a man lost.
        for fen in ["B:WKa1,g1,h2:BKd8", "B:Wf6,Kh8,d2:BKf8", "B:WKb8,a3,f4:BKa1", "B:WKg7,c5,d4:BKc1"] {
            assert_eq!(score(fen), None, "{fen}");
        }
    }

    #[test]
    fn one_king_stops_a_man_with_four_rows_to_go() {
        let score = |fen: &str| {
            let p: crate::board::Position = fen.parse().unwrap();
            if p.side == crate::board::Color::White { principle::<White>(&p.board) } else { principle::<Black>(&p.board) }
        };
        assert_eq!(score("W:WKa1:Bh4"), Some(RUN_DOWN));
        assert_eq!(score("W:WKa1:Bg3"), None);
        assert_eq!(score("B:WKa1:Bg5"), Some(-RUN_DOWN));
        assert_eq!(score("B:WKa1:Bh4"), None);
        assert_eq!(score("B:Wa5:BKh8"), Some(RUN_DOWN));
    }

    #[test]
    fn the_gate_is_the_set_up_of_either_side() {
        let gate = |fen: &str| {
            let b = fen.parse::<crate::board::Position>().unwrap().board;
            (super::gate::<White>(&b), super::gate::<Black>(&b))
        };
        assert_eq!(gate("B:WKe5,Kf2,c3:BKh8,a3"), (true, false));
        assert_eq!(gate("B:WKe5,Kb6,c3:BKd8,a3"), (true, false));
        assert_eq!(gate("W:WKa1,h6:BKd4,Kc7,f6"), (false, true));
        for fen in ["B:WKe5,Kg1,c3:BKh8,a3", "B:WKe5,Kf2,c3:BKh8,a5", "B:WKe5,Kf2,c3:Bh8,a3", "B:WKe5,Kf2,c3:BKh8,Kd8,a3"] {
            assert_eq!(gate(fen), (false, false), "{fen}");
        }
    }

    #[test]
    fn a_king_behind_its_own_man_in_the_corner_is_locked_in() {
        let locked = |fen: &str| {
            let p: crate::board::Position = fen.parse().unwrap();
            if p.side == crate::board::Color::White { super::locked::<White>(&p.board) } else { super::locked::<Black>(&p.board) }
        };
        for fen in ["W:WKf4,Ke7:BKg7,h8", "W:WKc1,Ke7:BKg7,h8", "W:WKg5,Ka3:BKg7,h8", "B:WKb2,a1:BKc5,Kd2"] {
            assert!(locked(fen), "{fen}");
        }
        for fen in ["B:WKf4,Ke7:BKg7,h8", "W:WKf4,Kd8:BKg7,h8", "W:WKf4,Ke7:BKf6,h8", "W:WKf4,Ke7,Ka1:BKg7,h8"] {
            assert!(!locked(fen), "{fen}");
        }
    }

    #[test]
    fn the_ladder_drives_the_king_off_the_road_its_own_man_shuts() {
        let step = |fen: &str| ladder::<White>(&fen.parse::<crate::board::Position>().unwrap().board);
        assert_eq!(step("W:WKa1,Kc1,Ke1:BKb4,h6"), None);
        let steps = [
            "Kf4,Ke1,Kc1:BKa1", "Kg3,Kh4,Ka7:BKa1", "Kf4,Kh4,Kd6:BKa1", "Kf4,Kh4,Ke7:BKa1", "Ka1,Kc1,Ke1:BKb8",
            "Ka1,Kh6,Ke1:BKb8", "Kf6,Kh6,Ke1:BKb8",
        ];
        for (i, men) in steps.iter().enumerate() {
            assert_eq!(step(&format!("B:W{men},h8")), Some(i as i32), "{men}");
        }
    }
}
