//! Solves endings in which White is the stronger side: how long the game lasts if both play their best.
//!
//! The endgame tables know the plies to the next capture or man move. Here every position has the plies to the end of the
//! game, by the rules of `game.rs`: captures are forced, 30 plies without a capture or man move are a draw, and so are five
//! moves against a lone king with at most two pieces, or with three while it stands on the long diagonal, unless it has to
//! take and is taken back. Left out: threefold repetition, as best play never repeats; the draw after 60 plies of unchanged
//! material; the fifteen moves of three kings, where a man moves in between; the five moves with Black as the stronger side.
//!
//! The men of both sides stand still inside a *group*, so all moves inside it are quiet king moves. With `c` quiet plies
//! left a value follows from those with `c - 1` left, and 30 sweeps give all of them. Captures and man moves start the clock
//! again and lead to groups that are solved before.
use shashki::bitboard::{Bits, MAIN_ROAD, RANK_1, RANK_8, RANK_OF};
use shashki::board::DRAW_PLIES;
use shashki::egdb::Outcome;
use shashki::movegen::legal_moves;
use shashki::moves::MoveList;
use shashki::{Board, Color, Move, Position, Tables};
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// White cannot force the win.
pub const NEVER: u8 = 255;
/// States of the five-move count: 0 to 4 moves made, and 5, where only a forced recapture still wins.
const LEVELS: usize = 6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Value {
    /// Plies until Black has no move.
    pub win: u8,
    /// Plies until White crowns a man or has won. White only makes moves that keep the win, Black delays.
    pub crown: u8,
    /// Of a draw, if White is a person who slips, see `Book::tables`.
    pub chance: f32,
}

/// How often a person slips.
const SLIP: f32 = 0.2;

const DRAWN: Value = Value { win: NEVER, crown: NEVER, chance: 1.0 };
const WON: Value = Value { win: 0, crown: 0, chance: 0.0 };

fn plus(plies: u8) -> u8 {
    assert!(plies == NEVER || plies < NEVER - 1, "more plies than a byte holds");
    plies.saturating_add(1)
}

/// `work(0)` to `work(n - 1)` on all processors, in this order.
pub fn parallel<T: Send>(n: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::with_capacity(n)));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()).min(n) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Relaxed);
                    if i >= n {
                        return;
                    }
                    let x = work(i);
                    done.lock().unwrap().push((i, x));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|x| x.0);
    done.into_iter().map(|x| x.1).collect()
}

fn choose(k: usize, n: usize) -> usize {
    (0..k).fold(1, |c, i| c * n.saturating_sub(i) / (i + 1))
}

/// Place of a set of squares among the `subsets` of its size.
fn rank(set: u32, within: u32) -> usize {
    Bits(set).enumerate().map(|(i, s)| choose(i + 1, (within & ((1 << s) - 1)).count_ones() as usize)).sum()
}

/// All sets of `k` of the squares, ordered as numbers of a board that has no other squares.
pub fn subsets(k: usize, squares: u32) -> Vec<u32> {
    if k == 0 {
        return vec![0];
    }
    let highest = Bits(squares).map(|s| 1 << s);
    highest.flat_map(|top: u32| subsets(k - 1, squares & (top - 1)).into_iter().map(move |rest| rest | top)).collect()
}

/// Men and kings of White and of Black.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Material {
    pub wm: usize,
    pub wk: usize,
    pub bm: usize,
    pub bk: usize,
}

impl Material {
    /// From a text like `KMM-KM`, White first.
    pub fn parse(text: &str) -> Material {
        let (w, b) = text.split_once('-').expect("material like KMM-KM");
        let count = |side: &str, piece| side.chars().filter(|&x| x == piece).count();
        Material { wm: count(w, 'M'), wk: count(w, 'K'), bm: count(b, 'M'), bk: count(b, 'K') }
    }
    pub fn of(b: &Board) -> Material {
        let n = |x: u32| x.count_ones() as usize;
        Material { wm: n(b.white & !b.kings), wk: n(b.white & b.kings), bm: n(b.black & !b.kings), bk: n(b.black & b.kings) }
    }
    pub fn turned(self) -> Material {
        Material { wm: self.bm, wk: self.bk, bm: self.wm, bk: self.wk }
    }
    pub fn pieces(&self) -> usize {
        self.wm + self.wk + self.bm + self.bk
    }
    /// Every material with 2 to `most` pieces.
    pub fn all(most: usize) -> Vec<Material> {
        let mut found = Vec::new();
        for n in 2..=most {
            for white in 1..n {
                let black = n - white;
                found.extend(
                    (0..=white).flat_map(|wm| (0..=black).map(move |bm| Material { wm, wk: white - wm, bm, bk: black - bm })),
                );
            }
        }
        found
    }
    /// Whether a game with `self` can come to `other`.
    fn leads_to(&self, other: &Material) -> bool {
        let side = |men, kings, other_men, other_kings| other_men <= men && other_men + other_kings <= men + kings;
        side(self.wm, self.wk, other.wm, other.wk) && side(self.bm, self.bk, other.bm, other.bk)
    }
    /// Every set-up of the men of both sides.
    pub fn men(&self) -> Vec<(u32, u32)> {
        let blacks = subsets(self.bm, !RANK_1);
        let pairs = subsets(self.wm, !RANK_8).into_iter().flat_map(|w| blacks.iter().map(move |&b| (w, b)));
        pairs.filter(|(w, b)| w & b == 0).collect()
    }
    /// The boards with these men, in the order of `Book::place`.
    pub fn boards(self, (white, black): (u32, u32)) -> impl Iterator<Item = Board> {
        let free = !(white | black);
        subsets(self.wk, free).into_iter().flat_map(move |w| {
            let blacks = subsets(self.bk, free & !w).into_iter();
            blacks.map(move |b| Board { white: white | w, black: black | b, kings: w | b })
        })
    }
    /// The boards with the same men.
    fn placements(&self) -> usize {
        let free = 32 - self.wm - self.bm;
        choose(self.wk, free) * choose(self.bk, free - self.wk)
    }
    fn levels(&self) -> usize {
        if self.bm == 0 && self.bk == 1 && self.wk >= 1 && self.wk + self.wm <= 3 { LEVELS } else { 1 }
    }
}

impl std::fmt::Display for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let side = |men, kings| "K".repeat(kings) + &"M".repeat(men);
        write!(f, "{}-{}", side(self.wm, self.wk), side(self.bm, self.bk))
    }
}

/// White has only five moves here.
fn five_moves(b: &Board) -> bool {
    let own = b.white.count_ones();
    b.black.count_ones() == 1
        && b.black & b.kings != 0
        && b.white & b.kings != 0
        && (own <= 2 || own == 3 && b.black & MAIN_ROAD != 0)
}

/// The five-move count after a move from a position that is in such an ending or not. A capture begins another ending.
fn next_level(five: bool, side: Color, level: usize, capture: bool) -> usize {
    match side {
        _ if capture || !five => 0,
        Color::White => (level + 1).min(LEVELS - 1),
        Color::Black => level,
    }
}

/// Black must take and White can take back whatever it does.
fn forced_recapture(p: &Position, moves: &MoveList) -> bool {
    moves.iter().all(|&m| m.is_capture() && legal_moves(&p.make(m), &mut MoveList::new()))
}

/// The values of all positions of some materials, with a fresh clock.
pub struct Book {
    /// By men, side to move, kings, five-move count.
    values: HashMap<Material, Vec<Value>>,
    /// If given: White is a person who plays the quickest win, but with the chance `SLIP` any move that does not lose by these
    /// tables. Black plays for `Value::chance`, which is 0 for every win without them.
    pub tables: Option<Tables>,
    /// The five-move rule, which the tables leave out.
    five: bool,
}

impl Book {
    /// Solves these materials and all that a game can come to from them.
    pub fn solve(materials: &[Material], tables: Option<Tables>) -> Book {
        let mut book = Book { values: HashMap::new(), tables, five: true };
        book.extend(materials);
        book
    }

    fn extend(&mut self, materials: &[Material]) {
        let mut all = Material::all(materials.iter().map(Material::pieces).max().unwrap_or(0));
        all.retain(|m| materials.iter().any(|from| from.leads_to(m)));
        all.sort_by_key(|m| (m.pieces(), m.wm + m.bm));
        for m in all {
            // A man move leads to a set-up that is one step further.
            let mut steps = BTreeMap::<usize, Vec<(u32, u32)>>::new();
            for (w, b) in m.men() {
                let ranks = |x| Bits(x).map(|s| RANK_OF[s as usize] as usize).sum::<usize>();
                steps.entry(ranks(w) + 7 * m.bm - ranks(b)).or_default().push((w, b));
            }
            self.values.insert(m, vec![DRAWN; choose(m.wm, 28) * choose(m.bm, 28) * Book::group_size(&m)]);
            for groups in steps.values().rev() {
                let solved = parallel(groups.len(), |i| self.group(m, groups[i], |_, _| {}));
                let values = self.values.get_mut(&m).expect("just made");
                for (&men, group) in groups.iter().zip(solved) {
                    let start = Book::men_number(&m, men) * group.len();
                    values[start..start + group.len()].copy_from_slice(&group);
                }
            }
        }
    }

    fn group_size(m: &Material) -> usize {
        2 * m.placements() * m.levels()
    }

    fn men_number(m: &Material, (white, black): (u32, u32)) -> usize {
        rank(white, !RANK_8) * choose(m.bm, 28) + rank(black, !RANK_1)
    }

    /// Among the values of a group.
    fn place(m: &Material, b: &Board, side: Color, level: usize) -> usize {
        let (free, white) = (!((b.white | b.black) & !b.kings), b.white & b.kings);
        let kings = rank(white, free) * choose(m.bk, 32 - m.wm - m.bm - m.wk) + rank(b.black & b.kings, free & !white);
        (side as usize * m.placements() + kings) * m.levels() + level.min(m.levels() - 1)
    }

    /// The value on a fresh clock after `level` moves of White in a five-move ending. `None`: this material is not solved.
    fn value(&self, b: &Board, side: Color, level: usize) -> Option<Value> {
        if b.black == 0 {
            return Some(WON);
        }
        if b.white == 0 {
            return Some(DRAWN);
        }
        let m = Material::of(b);
        let men = Book::men_number(&m, (b.white & !b.kings, b.black & !b.kings));
        Some(self.values.get(&m)?[men * Book::group_size(&m) + Book::place(&m, b, side, level)])
    }

    /// `None`: White cannot force the win, or this material is not solved.
    pub fn won(&self, b: &Board, side: Color) -> Option<Value> {
        self.value(b, side, 0).filter(|v| v.win != NEVER)
    }

    /// The values of all positions with these men. `each` sees them for every number of quiet plies left.
    fn group(&self, m: Material, men: (u32, u32), mut each: impl FnMut(u32, &[Value])) -> Vec<Value> {
        const LOSES: u32 = 1 << 31;
        let levels = m.levels();
        // What Black may do after five moves is over: `over` is the value then.
        struct Node {
            five: bool,
            stuck: bool,
            over: Option<Value>,
        }
        let mut nodes = Vec::with_capacity(2 * m.placements());
        // Quiet moves by the place they lead to, and the values of the others, one for each level. For each node where its own end.
        let (mut quiet, mut quiet_ends) = (Vec::<u32>::new(), vec![0]);
        let (mut other, mut other_ends) = (Vec::<(Value, bool)>::new(), vec![0]);
        let mut moves = MoveList::new();
        for side in [Color::White, Color::Black] {
            for board in m.boards(men) {
                let p = Position { board, side, quiet_plies: 0 };
                legal_moves(&p, &mut moves);
                let five = self.five && levels > 1 && five_moves(&board);
                for &mv in moves.iter() {
                    let q = p.make(mv);
                    let loses = side == Color::White
                        && q.board.black != 0
                        && self.tables.as_ref().is_some_and(|t| matches!(t.outcome(&q), Some(Outcome::Win(_))));
                    if !mv.is_irreversible() {
                        quiet.push((Book::place(&m, &q.board, q.side, 0) / levels) as u32 | if loses { LOSES } else { 0 });
                        continue;
                    }
                    for level in 0..levels {
                        let level = next_level(five, side, level, mv.is_capture());
                        let mut v = self.value(&q.board, q.side, level).expect("solved before");
                        if crowns(&p, mv) && v.win != NEVER {
                            v.crown = 0;
                        }
                        other.push((v, loses));
                    }
                }
                quiet_ends.push(quiet.len());
                other_ends.push(other.len());
                let stuck = moves.is_empty();
                let over = (five && side == Color::Black && !stuck)
                    .then(|| if forced_recapture(&p, &moves) { Value { win: 2, crown: 2, chance: 0.0 } } else { DRAWN });
                nodes.push(Node { five, stuck, over });
            }
        }
        // No quiet ply left: drawn, unless Black has no move.
        let half = nodes.len() / 2;
        let first = |i: usize| if nodes[i / levels].stuck && i / levels >= half { WON } else { DRAWN };
        let mut old: Vec<Value> = (0..nodes.len() * levels).map(first).collect();
        each(0, &old);
        for clock in 1..=DRAW_PLIES {
            let mut new = Vec::with_capacity(old.len());
            for (i, node) in nodes.iter().enumerate() {
                let side = if i < half { Color::White } else { Color::Black };
                let (quiet, other) = (&quiet[quiet_ends[i]..quiet_ends[i + 1]], &other[other_ends[i]..other_ends[i + 1]]);
                for level in 0..levels {
                    let up = next_level(node.five, side, level, false);
                    let inside = quiet.iter().map(|&q| (old[(q & !LOSES) as usize * levels + up], q & LOSES != 0));
                    let next = inside.chain(other.iter().skip(level).step_by(levels).copied());
                    new.push(match (side, node.over) {
                        (Color::White, _) => self.attack(next),
                        (Color::Black, Some(value)) if level == LEVELS - 1 => value,
                        (Color::Black, _) => next.fold(WON, |v, (x, _)| Value {
                            win: v.win.max(plus(x.win)),
                            crown: v.crown.max(plus(x.crown)),
                            chance: v.chance.max(x.chance),
                        }),
                    });
                }
            }
            each(clock, &new);
            let same = new == old;
            old = new;
            if same {
                break;
            }
        }
        old
    }

    /// White's value from those after its moves, and whether these lose.
    fn attack(&self, next: impl Iterator<Item = (Value, bool)>) -> Value {
        // The quickest win, and of these the one that crowns first. Sum and number of the chances after such moves, and
        // after all that do not lose.
        let (mut best, mut crown) = ((NEVER, NEVER), NEVER);
        let (mut right, mut any, mut moves) = ((0.0, 0.0), (0.0, 0.0), 0);
        for (v, loses) in next {
            if (v.win, v.crown) < best {
                (best, right) = ((v.win, v.crown), (0.0, 0.0));
            }
            if (v.win, v.crown) == best {
                right = (right.0 + v.chance, right.1 + 1.0);
            }
            if !loses {
                any = (any.0 + v.chance, any.1 + 1.0);
            }
            crown = crown.min(v.crown);
            moves += 1;
        }
        if best.0 == NEVER {
            return DRAWN;
        }
        let chance = match (&self.tables, moves) {
            (None, _) => 0.0,
            (_, 1) => right.0 / right.1,
            _ => (1.0 - SLIP) * right.0 / right.1 + SLIP * any.0 / any.1,
        };
        Value { win: plus(best.0), crown: plus(crown), chance }
    }
}

/// Whether White's move turns a man into a king.
fn crowns(p: &Position, m: Move) -> bool {
    p.side == Color::White && m.king_after() == 1 && p.board.kings & m.from_bit() == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the five-move rule a position is won with as many quiet plies left as the tables say, and with fewer it is not.
    #[test]
    fn agrees_with_the_tables() {
        let folder = std::env::temp_dir().join(format!("lessons-{}", std::process::id()));
        shashki::egdb::build::build(&folder, 3, 2).unwrap();
        let tables = Tables::open(&folder).unwrap();
        let mut book = Book { values: HashMap::new(), tables: None, five: false };
        book.extend(&Material::all(3));
        let mut won = 0;
        for m in Material::all(3) {
            for men in m.men() {
                let mut least = vec![None; 2 * m.placements()];
                book.group(m, men, |clock, values| {
                    for (least, v) in least.iter_mut().zip(values.iter().step_by(m.levels())) {
                        *least = least.or((v.win != NEVER).then_some(clock));
                    }
                });
                let positions = [Color::White, Color::Black].into_iter().flat_map(|side| m.boards(men).map(move |b| (b, side)));
                for ((board, side), least) in positions.zip(least) {
                    let p = Position { board, side, quiet_plies: 0 };
                    let by_tables = match (tables.outcome(&p).unwrap(), side) {
                        (Outcome::Win(t), Color::White) | (Outcome::Loss(t), Color::Black) => Some(t),
                        _ => None,
                    };
                    assert_eq!(least, by_tables, "{p}");
                    won += usize::from(least.is_some());
                }
            }
        }
        assert!(won > 40_000, "{won}");
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Best against best, with every rule of the game: White wins, after as many plies as the book says, and never sooner or
    /// later. A king and two men have to hurry against a lone king, and it may take one of them.
    #[test]
    fn the_best_game_lasts_as_long_as_the_book_says() {
        let all = ["KK-K", "KMM-K", "KM-KM"].map(Material::parse);
        let book = Book::solve(&all, None);
        // By the material and the men: the plies to the win for every number of quiet plies left.
        let mut groups = HashMap::new();
        let (mut games, mut longest, mut in_five_moves) = (0, 0, 0);
        for m in all {
            let sets = m.men();
            for men in sets.iter().step_by(sets.len() / 20 + 1) {
                for board in m.boards(*men).step_by(97) {
                    let start = Position { board, side: Color::White, quiet_plies: 0 };
                    let Some(value) = book.won(&board, Color::White) else { continue };
                    let (mut history, mut level) = (vec![start], 0);
                    while shashki::game::result(&history).is_none() {
                        let p = history[history.len() - 1];
                        let (m, left) = (Material::of(&p.board), DRAW_PLIES - p.quiet_plies);
                        let men = (p.board.white & !p.board.kings, p.board.black & !p.board.kings);
                        let clocks = groups.entry((m, men)).or_insert_with(|| {
                            let mut clocks = Vec::new();
                            book.group(m, men, |_, values| clocks.push(values.iter().map(|v| v.win).collect::<Vec<u8>>()));
                            clocks
                        });
                        let within = |b: &Board, side, level, left: u32| {
                            clocks[(left as usize).min(clocks.len() - 1)][Book::place(&m, b, side, level)]
                        };
                        let now = within(&p.board, p.side, level, left);
                        let five = five_moves(&p.board);
                        in_five_moves += usize::from(five);
                        let next = p.legal_moves().into_iter().find_map(|mv| {
                            let (q, level) = (p.make(mv), next_level(five, p.side, level, mv.is_capture()));
                            let then = if mv.is_irreversible() {
                                book.value(&q.board, q.side, level).unwrap().win
                            } else {
                                within(&q.board, q.side, level, left - 1)
                            };
                            (then != NEVER && then + 1 == now).then_some((q, level))
                        });
                        let (q, new) = next.unwrap_or_else(|| panic!("{p}: no move keeps to the {now} plies of the book"));
                        history.push(q);
                        level = new;
                    }
                    let found = (shashki::game::result(&history), history.len() - 1);
                    assert_eq!(found, (Some("White wins"), value.win as usize), "{start}");
                    games += 1;
                    longest = longest.max(value.win);
                }
            }
        }
        assert!(games > 100 && longest > 40 && in_five_moves > 100, "{games} {longest} {in_five_moves}");
    }

    #[test]
    fn a_capture_begins_the_five_moves_anew() {
        let (white, black) = (Color::White, Color::Black);
        assert_eq!([next_level(true, white, 3, false), next_level(true, white, 5, false)], [4, 5]);
        assert_eq!([next_level(true, black, 3, false), next_level(false, white, 3, false)], [3, 0]);
        assert_eq!([next_level(true, black, 3, true), next_level(true, white, 3, true)], [0, 0]);
    }
}
