//! The composer: begins with a finale, goes backwards move by move, and lets the best of each kind have children.

use crate::quiet::strange;
use crate::random::Random;
use crate::rating::Rater;
use crate::refute::{Effort, Judge, others};
use crate::solve::{Boards, ByBoard, Quick, Solver, Step, moves_of_black, moves_of_white};
use crate::types::{ALL, Story, Type, Types, tell};
use crate::{neighbour, undo, without};
use shashki::bitboard::{Bits, RANK_1, RANK_8};
use shashki::board::Black;
use shashki::movegen::has_move;
use shashki::{Board, Color, Move};
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

/// The longest solution, in white moves.
pub const LONGEST: u8 = 14;
const LONGEST_HARD: u8 = 20;
/// Positions after which an engine gives up while composing.
const GIVE_UP: u64 = 2_000_000;
/// The same for a proved puzzle that was too hard for that.
const GIVE_UP_LATE: u64 = 60_000_000;
/// Attempts at the proof for one wrong move while composing hard puzzles.
const QUICK_PROOF: usize = 9;
/// Replies without a capture that a white move may leave. For hard puzzles and calm types it is one more; two more take
/// twice the time and find nothing else.
const FREE: usize = 2;
/// White decisions the solver may look at for one board: a new one, and one that is worth more.
const BUDGET: u64 = 1_500;
const BUDGET_LATE: u64 = 30_000;
/// A child may have so many moves more than its parent. Looking further finds next to nothing and takes half of the time.
const LONGER: u8 = 3;
/// Engine nodes for each other white move while composing; the proof comes at the end.
const GLANCE: u64 = 1_500;
/// How far Black has to be ahead after another white move, in hundredths of a man, on a board with more than nine
/// pieces. The clearer, the more often there is a proof: with 80 every fourth puzzle has one, with 400 every second.
const CLEAR: i32 = 400;
/// The same for hard puzzles, which have more time for their proofs.
const CLEAR_HARD: i32 = 80;
/// And for strikes that are to be hard for people, where wrong moves should tempt.
const CLEAR_STEEP: i32 = 200;

/// What the types are worth. Mostly guesses, guided by which of them stand out in combinations that people found hard or
/// judges liked.
const WORTH: [(Type, f64); 32] = [
    // Each of the first `KEYS` makes a kind of its own.
    (Type::Quiet, 3.0),
    (Type::QuietTwice, 4.0),
    (Type::Breakthrough, 4.0),
    (Type::FiringSquare, 3.0),
    (Type::KingGiven, 2.0),
    (Type::KingBait, 2.5),
    (Type::CrownDelayed, 3.0),
    (Type::CrownCaught, 1.5),
    (Type::CrownByMove, 2.0),
    (Type::TwoKings, 2.0),
    (Type::ClearingTwice, 3.0),
    (Type::Hatch, 1.5),
    (Type::HoleLeft, 1.5),
    (Type::Lock, 0.5),
    (Type::TwoCrowned, 1.5),
    (Type::ThreeCrowned, 2.0),
    (Type::Turkish, 3.0),
    (Type::Staircase, 2.0),
    (Type::Phoenix, 1.5),
    (Type::TempoKept, 1.5),
    (Type::TwoStrikes, 1.5),
    (Type::Circle, 1.5),
    (Type::WalledKing, 1.5),
    (Type::ShutLine, 1.5),
    (Type::Clearing, 1.0),
    (Type::Perforating, 1.0),
    (Type::FreeTempo, 1.0),
    (Type::Leash, 1.0),
    (Type::Barrier, 1.0),
    (Type::Smaller, 1.0),
    (Type::OwnJailer, 1.0),
    (Type::Recall, 0.5),
];
const KEYS: usize = 15;
/// Fewer of them for hard strikes, which are told apart by their size as well.
const KEYS_STEEP: usize = 6;
/// What a first move without a capture is worth in a hard strike. By far the most of them begin with one.
pub const OPENING: f64 = 8.0;

/// Some types are one step from another: a second man crowns where one does already.
const STONES: [(Type, Type); 10] = [
    (Type::TwoCrowned, Type::NewKing),
    (Type::ThreeCrowned, Type::TwoCrowned),
    (Type::Phoenix, Type::NewKing),
    (Type::CrownDelayed, Type::NewKing),
    (Type::ClearingTwice, Type::Clearing),
    (Type::TempoTwice, Type::FreeTempo),
    (Type::QuietTwice, Type::Quiet),
    (Type::OwnJailer, Type::Lock),
    (Type::TwoKings, Type::CrownCaught),
    (Type::Arch, Type::Leash),
];
/// Types with a black king. They need parents with one, although a king at the start is no beauty.
const ROYAL: Types = Types::of(&[
    Type::CrownCaught,
    Type::CrownByMove,
    Type::Leash,
    Type::TwoKings,
    Type::Staircase,
    Type::Barrier,
    Type::Turkish,
    Type::Arch,
    Type::WalledKing,
    Type::ShutLine,
    Type::KingLine,
]);
/// Types in which Black is free, and seldom has only two moves. To follow more costs time, so it is done for them only.
const CALM: Types = Types::of(&[Type::Fork, Type::Chase, Type::Threat, Type::ShutLine, Type::CounterGift, Type::QuietTwice]);
/// Types for which it pays to look for a step back that shows them: a step that gives a king away is rarely drawn. With
/// other types such steps were tried and found no more in the same time than chance and the reward do.
const AIMED: Types = Types::of(&[Type::KingBait, Type::Phoenix]);
/// Random steps back that are looked at for it.
const PATIENCE: usize = 60;
/// With so many puzzles of the wanted type there is no need to aim: their children have it more often than not.
const ENOUGH: usize = 10;

const fn valued(first: usize) -> Types {
    let (mut set, mut i) = (0, 0);
    while i < first {
        set |= Types::of(&[WORTH[i].0]).0;
        i += 1;
    }
    Types(set)
}

/// Types that `quiet` makes, of solutions that stop while Black still has moves. This composer comes upon a zugzwang now and
/// then, but does not see it.
pub const STOPPED: Types = Types::of(&[Type::Mutual, Type::Zugzwang, Type::Opposition]);

/// The types that this composer makes.
pub fn makes() -> impl Iterator<Item = (Type, &'static str)> {
    ALL.iter().copied().filter(|(t, _)| !STOPPED.has(*t))
}

/// What was asked for.
#[derive(Clone, Copy, Debug)]
pub struct Order {
    /// Types that the puzzle has to have, all at once.
    pub wanted: Types,
    /// Types of which there is too much already, and whether that is so with strikes from h6.
    pub plenty: Types,
    pub corner: bool,
    /// The least number of white moves.
    pub shortest: usize,
    /// So many pieces, if it can be had.
    pub pieces: u32,
    /// Kings may be there from the start.
    pub kings: bool,
    /// Difficulty counts instead of beauty.
    pub hard: bool,
    /// How hard it is for people counts, by the estimate of `rating`, and beauty only a little.
    pub steep: bool,
    /// Every other white move has to leave Black clearly ahead. Without endgame tables little else can be proved.
    pub clear: bool,
}

impl Default for Order {
    fn default() -> Order {
        Order {
            wanted: Types::default(),
            plenty: Types::default(),
            corner: false,
            shortest: 4,
            pieces: 0,
            kings: true,
            hard: false,
            steep: false,
            clear: false,
        }
    }
}

impl Order {
    pub fn fits(&self, p: &Puzzle) -> bool {
        p.story.types.has_all(self.wanted) && p.line.len() >= self.shortest && (self.kings || p.board.kings == 0) && opens(p)
    }
}

/// A first move that captures gives the idea away, and one without an alternative is no riddle.
pub fn opens(p: &Puzzle) -> bool {
    !p.line[0].white.is_capture() && moves_of_white(&p.board).len() > 1
}

/// How a solution ends, always with Black to move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Taken,
    Locked,
    /// Every move loses, and White, had he to move, would not win. Only a proof tells that.
    Zugzwang,
}

#[derive(Clone, Debug)]
pub struct Puzzle {
    pub board: Board,
    pub line: Vec<Step>,
    pub end: End,
    /// The moves that Black has at the end, each with one that wins for White.
    pub answers: Vec<(Move, Move)>,
    pub story: Story,
    pub score: f64,
    pub effort: Effort,
    /// How many positions the proof has that the solution is the only one; 0 without a proof.
    pub proof: usize,
}

impl Puzzle {
    /// A solution about which only that is known what stands in it.
    pub fn new(line: Vec<Step>) -> Puzzle {
        let last = line[line.len() - 1];
        let end = match last.replies {
            0 if last.middle().black == 0 => End::Taken,
            0 => End::Locked,
            _ => End::Zugzwang,
        };
        let (board, story) = (line[0].before, tell(&line));
        Puzzle { board, line, end, answers: Vec::new(), story, score: 0.0, effort: Effort::default(), proof: 0 }
    }
}

/// What a puzzle is like. The collection keeps the best of each kind, so it cannot fill up with one trick.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Kind {
    moves: u8,
    types: Types,
    /// 0 to 3: how far Black is ahead in pieces.
    ahead: u8,
    /// Pieces, in fives, or in threes for hard strikes.
    size: u8,
    /// It begins as a puzzle has to. Others are kept because they can have such children.
    opens: bool,
}

/// White pieces that are not needed on the last board: a lock holds without them, or nothing is left to hold.
fn spare(end: &Board) -> u32 {
    if end.black == 0 {
        return end.white.count_ones() - 1;
    }
    Bits(end.white).filter(|&s| !has_move::<Black>(&without(end, s))).count() as u32
}

/// The place of the main strike in a solution: of the white move that takes the most.
pub fn strike(line: &[Step]) -> usize {
    (0..line.len()).max_by_key(|&i| line[i].white.captured().count_ones()).expect("a solution has moves")
}

/// The pieces that a strike takes, and where it ends.
pub type Strike = (u32, u32);

/// The main strike, if it takes two or more. Smaller ones say nothing about a puzzle.
pub fn main_strike(line: &[Step]) -> Option<Strike> {
    let m = line[strike(line)].white;
    (m.captured().count_ones() >= 2).then_some((m.captured(), m.to()))
}

/// Whether the strike begins on h6. By the way they are composed, nearly half of all strikes would.
pub fn from_corner(line: &[Step]) -> bool {
    main_strike(line).is_some() && line[strike(line)].white.from() == shashki::bitboard::square(7, 5)
}

/// Free moves of Black after the last strike: a chase of the last piece is no combination.
fn chase(line: &[Step]) -> f64 {
    let strike = line.iter().rposition(|s| s.white.captured().count_ones() >= 2).unwrap_or(line.len());
    line[strike..].iter().filter(|s| s.black.is_some_and(|m| !m.is_capture())).count() as f64
}

/// How much a puzzle has to show. The first part is what a solver enjoys, the second what the rules of composition ask
/// for: even forces, no king without a duty, few captures that are ready at the start, no idle piece.
pub fn beauty(p: &Puzzle) -> f64 {
    let (b, s) = (&p.board, &p.story);
    let moves = p.line.len() as f64;
    let options: usize = p.line.iter().map(|s| moves_of_white(&s.before).len() - 1).sum();
    let choices = p.line.iter().filter(|s| moves_of_white(&s.before).len() > 1).count() as f64;
    let busy = s.busy.count_ones() as f64;
    let count = |set: u32| set.count_ones() as f64;
    let ready = moves_of_black(b).iter().filter(|m| m.is_capture()).fold(0u32, |set, m| set | m.from_bit());
    let end = p.line[p.line.len() - 1].middle();
    0.5 * moves
        + 1.3 * choices
        + 0.1 * (options as f64).min(60.0)
        + if opens(p) { 4.0 } else { 0.0 }
        + WORTH.iter().filter(|x| s.types.has(x.0)).map(|x| x.1).sum::<f64>()
        + 0.5 * (s.given as f64).min(12.0)
        + 0.8 * (s.strike as f64).min(8.0)
        + 0.4 * (s.branches as f64).min(5.0)
        // The same white piece giving itself again and again is dull.
        + 2.0 * count(s.actors) / moves
        + 1.5 * busy.min(16.0)
        - 1.5 * chase(&p.line)
        - 1.2 * (count(b.occupied()) - busy)
        - 2.0 * ((count(b.black) - count(b.white)).abs() - 2.0).max(0.0)
        - 3.0 * count(b.white & b.kings)
        - 1.5 * count(b.black & b.kings)
        - 2.0 * (count(ready) - 1.0).max(0.0)
        - 2.5 * spare(&end) as f64
}

pub struct Composer {
    pub random: Random,
    solver: Solver,
    pub judge: Judge,
    /// For hard strikes. It has no network unless it is given one.
    pub rater: Rater,
    /// Boards known to be sound, so that a longer puzzle need not check its end again.
    sound: ByBoard<bool>,
    pub kinds: HashMap<Kind, Puzzle, BuildHasherDefault<Quick>>,
    /// Boards for which there was no proof.
    refuted: Boards,
    /// Boards tried before. More than half of all are.
    seen: Boards,
    pub tried: u64,
    pub order: Order,
    /// Main strikes that puzzles have already. They cost so much that others are found, too: next to 4,800 puzzles this
    /// gives twice as many new ones.
    pub known: HashSet<Strike>,
    /// What leads to the wanted types.
    stones: Types,
}

impl Composer {
    pub fn new(seed: u64, judge: Judge, order: Order) -> Composer {
        Composer {
            random: Random(seed),
            solver: Solver::new(free(&order)),
            judge,
            rater: Rater::new(None),
            sound: ByBoard::default(),
            kinds: HashMap::default(),
            refuted: Boards::default(),
            seen: Boards::default(),
            tried: 0,
            order,
            known: HashSet::new(),
            stones: stones(order.wanted),
        }
    }

    /// Begins another life: with nothing, so that there are many families of puzzles.
    pub fn begin(&mut self, seed: u64, order: Order) {
        (self.random, self.order, self.tried, self.stones) = (Random(seed), order, 0, stones(order.wanted));
        if self.solver.free_replies != free(&order) {
            self.solver = Solver::new(free(&order));
        }
        self.kinds.clear();
        self.seen.clear();
        self.sound.clear();
        self.refuted.clear();
    }

    /// What the solver says about a board, without a look at moves that it does not follow.
    pub fn solved(&mut self, board: Board, longest: u8, budget: u64) -> Option<Puzzle> {
        if !board.is_valid() || board.white == 0 || board.black == 0 {
            return None;
        }
        self.solver.budget(budget);
        let line = self.solver.solution(&board, longest).ok()??;
        let mut p = Puzzle { effort: Effort { nodes: GIVE_UP, ..Effort::default() }, ..Puzzle::new(line) };
        p.score = self.score(&p);
        Some(p)
    }

    fn longest(&self) -> u8 {
        if self.order.hard { LONGEST_HARD } else { LONGEST }
    }

    /// The puzzle on a board, if it has one solution as far as a quick look can tell.
    pub fn puzzle(&mut self, board: Board) -> Option<Puzzle> {
        let mut p = self.solved(board, self.longest(), BUDGET_LATE)?;
        if !self.is_sound(&p) {
            return None;
        }
        if self.order.hard {
            self.measure(&mut p);
        }
        Some(p)
    }

    fn score(&mut self, p: &Puzzle) -> f64 {
        if self.order.hard {
            return self.hardness(p);
        }
        if self.order.steep {
            return self.steepness(p);
        }
        let o = &self.order;
        let (b, kings) = (&p.board, p.board.kings);
        // One step back a king on its last rank can be a man, so for the time being it costs nothing.
        let free = b.black & kings & if self.royal() { !0 } else { RANK_1 };
        let row = if o.wanted.has(Type::LongRow) { 6 } else { 0 }.max(o.shortest);
        beauty(p)
            + 3.0 * (b.white & kings & RANK_8).count_ones() as f64
            + 1.5 * free.count_ones() as f64
            + 6.0 * share(p.story.types, o.wanted)
            + 3.0 * share(p.story.types, self.stones)
            + 1.2 * p.board.piece_count().min(o.pieces) as f64
            + 3.0 * if row > 4 { p.line.len().min(row) as f64 } else { 0.0 }
            - 3.0 * (p.story.types.0 & o.plenty.0 & !o.wanted.0).count_ones() as f64
            - if o.corner && from_corner(&p.line) { 4.0 } else { 0.0 }
            - if main_strike(&p.line).is_some_and(|s| self.known.contains(&s)) { 8.0 } else { 0.0 }
    }

    /// Mostly what `rating` counts, and then what keeps a puzzle natural. Gifts count up to six, as many as hard puzzles of
    /// people have: with more it is easy to raise the rating and hard to please.
    pub fn steepness(&mut self, p: &Puzzle) -> f64 {
        let surprise = self.rater.surprises(&p.line);
        let (b, s, o) = (&p.board, &p.story, &self.order);
        let busy = s.busy.count_ones();
        let idle = b.piece_count() - busy;
        let kings = b.kings & !(b.white & RANK_8 | b.black & RANK_1);
        let uneven = b.black.count_ones().abs_diff(b.white.count_ones()).saturating_sub(2);
        let types: f64 = WORTH.iter().filter(|x| s.types.has(x.0)).map(|x| x.1).sum();
        let end = p.line[p.line.len() - 1].middle();
        1.3 * surprise
            + 1.7 * (s.given as f64).min(6.0)
            + 0.5 * (s.branches as f64).min(12.0)
            + 1.0 * busy.min(o.pieces) as f64
            + if opens(p) { OPENING } else { 0.0 }
            + 0.3 * types
            + 4.0 * share(s.types, o.wanted)
            - 0.8 * idle as f64
            - 2.0 * uneven as f64
            - 0.1 * strange(b)
            - 1.5 * kings.count_ones() as f64
            - 1.5 * chase(&p.line)
            - 1.0 * spare(&end) as f64
            - if main_strike(&p.line).is_some_and(|s| self.known.contains(&s)) { 6.0 } else { 0.0 }
    }

    /// How hard it is for the engine.
    fn measure(&mut self, p: &mut Puzzle) {
        p.effort = self.judge.effort(&p.board, p.line[0].white, GIVE_UP);
        p.score = self.hardness(p);
    }

    /// Mostly the engine's effort, counted in doublings, and then what makes a person work: length and choices.
    fn hardness(&self, p: &Puzzle) -> f64 {
        // A combination on a full board, not an endgame study.
        let missing = self.order.pieces.saturating_sub(p.board.piece_count());
        let forcing = p.line.iter().filter(|s| s.white.is_capture() || s.black.is_none_or(|m| m.is_capture())).count();
        let options: usize = p.line.iter().map(|s| moves_of_white(&s.before).len() - 1).sum();
        (p.effort.nodes.max(1) as f64).log2()
            + 0.5 * forcing as f64
            + 0.05 * (options as f64).min(100.0)
            + 0.2 * p.story.given as f64
            - 3.0 * (p.line.len() - forcing) as f64
            - 1.2 * missing as f64
            - if opens(p) { 0.0 } else { 4.0 }
    }

    fn is_sound(&mut self, p: &Puzzle) -> bool {
        p.line.iter().rev().all(|step| self.step_is_sound(step))
    }

    fn step_is_sound(&mut self, step: &Step) -> bool {
        if let Some(&known) = self.sound.get(&step.before) {
            return known;
        }
        // On a crowded board only a clear advantage can be proved. Near the end a draw is enough.
        let margin = match step.before.piece_count() {
            10.. if self.order.steep => CLEAR_STEEP,
            10.. if !self.order.hard => CLEAR,
            10.. => CLEAR_HARD,
            _ if self.order.clear => CLEAR_HARD,
            _ => 0,
        };
        let good = others(step).all(|b| !self.judge.suspicious(&b, GLANCE, margin));
        self.sound.insert(step.before, good);
        good
    }

    /// Whether the solution stays, move for move, on another board.
    fn same_on(&mut self, board: Board, p: &Puzzle) -> Option<Puzzle> {
        let same = |q: &Puzzle| {
            q.line.len() == p.line.len() && q.line.iter().zip(&p.line).all(|(x, y)| x.white.from_to() == y.white.from_to())
        };
        self.solved(board, self.longest(), BUDGET_LATE).filter(same)
    }

    pub(crate) fn held(&self, p: &Puzzle) -> bool {
        self.kinds.get(&self.kind(p)).is_some_and(|old| old.score >= p.score)
    }

    pub fn keep(&mut self, p: Puzzle) {
        if !self.held(&p) {
            self.kinds.insert(self.kind(&p), p);
        }
    }

    fn kind(&self, p: &Puzzle) -> Kind {
        let ahead = p.board.black.count_ones() as i32 - p.board.white.count_ones() as i32;
        if self.order.steep {
            return Kind {
                moves: p.line.len() as u8,
                types: Types(p.story.types.0 & (valued(KEYS_STEEP).0 | self.order.wanted.0)),
                ahead: (ahead.clamp(-3, 5) + 3) as u8 / 2,
                size: p.board.piece_count() as u8 / 3,
                opens: opens(p),
            };
        }
        Kind {
            moves: p.line.len() as u8,
            types: Types(p.story.types.0 & (valued(KEYS).0 | self.order.wanted.0 | self.stones.0)),
            ahead: (ahead.clamp(-1, 5) + 1) as u8 / 2,
            size: p.board.piece_count() as u8 / 5,
            opens: opens(p),
        }
    }

    /// Keeps the puzzle on a new board, if it is one and better than the one of its kind.
    fn consider(&mut self, board: Board, longest: u8) {
        if !self.seen.insert(board) {
            return;
        }
        self.tried += 1;
        let Some(mut p) = self.solved(board, longest.min(self.longest()), if self.order.hard { BUDGET_LATE } else { BUDGET })
        else {
            return;
        };
        if self.held(&p) {
            return;
        }
        if self.order.hard {
            if !self.is_sound(&p) {
                return;
            }
            self.measure(&mut p);
            // Where the engine is easily fooled, so is the quick look.
            if self.held(&p) || self.refuted.contains(&board) || !self.stands(&p) {
                return;
            }
        } else {
            // A king that could be a man is a costume. It stays on the board, because a later step may give it work, but
            // until then nothing is paid for it.
            let mut bare = p.clone();
            for k in Bits(board.kings & !(board.white & RANK_8 | board.black & RANK_1)) {
                if let Some(q) = self.same_on(Board { kings: bare.board.kings & !(1 << k), ..bare.board }, &bare) {
                    bare = q;
                }
            }
            let mine = if self.royal() { board.white } else { !0 };
            let costumes = ((p.board.kings ^ bare.board.kings) & mine).count_ones();
            if p.board.kings != bare.board.kings {
                (p.score, p.story) = (bare.score - 4.0 * costumes as f64, bare.story);
                if self.held(&p) {
                    return;
                }
            }
            if !self.is_sound(&p) {
                return;
            }
        }
        self.keep(p);
    }

    /// Looks longer at the other moves, the longer the harder the puzzle.
    fn stands(&mut self, p: &Puzzle) -> bool {
        let nodes = (20_000 + p.effort.nodes / 10).min(150_000);
        p.line.iter().all(|step| others(step).all(|b| !self.judge.suspicious(&b, nodes, 0)))
    }

    /// Proves the hardest puzzles and measures them well. What cannot be proved goes.
    pub fn settle(&mut self, count: usize) {
        for mut p in self.best().into_iter().filter(|p| p.proof == 0).take(count) {
            let kind = self.kind(&p);
            self.kinds.remove(&kind);
            match self.prove(&p, QUICK_PROOF) {
                Some(positions) => {
                    p.proof = positions;
                    let p = self.measured(p);
                    self.kinds.insert(kind, p);
                }
                None => _ = self.refuted.insert(p.board),
            }
        }
    }

    /// Gives the engine more time if it has not solved the puzzle.
    pub fn measured(&mut self, mut p: Puzzle) -> Puzzle {
        if !p.effort.found {
            p.effort = self.judge.effort(&p.board, p.line[0].white, GIVE_UP_LATE);
            p.score = self.hardness(&p);
        }
        p
    }

    /// The puzzles so far, the best first. The order is the same in every run.
    pub fn best(&self) -> Vec<Puzzle> {
        let mut all: Vec<Puzzle> = self.kinds.values().cloned().collect();
        all.sort_by(|x, y| y.score.total_cmp(&x.score).then_with(|| key(&x.board).cmp(&key(&y.board))));
        all
    }

    // ------------------------------------------------------------ new boards

    /// Whether a black king is wanted.
    fn royal(&self) -> bool {
        self.order.wanted.0 & ROYAL.0 != 0
    }

    /// How often a black piece is a king.
    fn crown(&self) -> f64 {
        if self.royal() { 0.3 } else { 0.08 }
    }

    /// The last white move, with the board before it.
    fn finale(&mut self) -> Option<Step> {
        let crown = self.crown();
        let r = &mut self.random;
        let mut end = Board { white: 0, black: 0, kings: 0 };
        for i in 0..1 + r.below(3) {
            let s = r.pick(!end.occupied())?;
            end.white |= 1 << s;
            if RANK_8 >> s & 1 != 0 || r.chance(if i == 0 { 0.4 } else { 0.08 }) {
                end.kings |= 1 << s;
            }
        }
        if r.chance(0.5) {
            // Men that cannot move: put something in the way until none can.
            for _ in 0..1 + r.below(5) {
                let s = r.pick(!end.occupied() & !RANK_1)?;
                end.black |= 1 << s;
                end.kings |= (r.chance(crown / 2.0) as u32) << s;
            }
            for _ in 0..24 {
                let moves = moves_of_black(&end);
                let Some(&m) = moves.first() else { break };
                let to = m.to();
                if end.occupied() >> to & 1 != 0 {
                    return None;
                }
                if RANK_1 >> to & 1 == 0 && r.chance(0.5) {
                    end.black |= 1 << to;
                } else {
                    end.white |= 1 << to;
                    if RANK_8 >> to & 1 != 0 {
                        end.kings |= 1 << to;
                    }
                }
            }
            if has_move::<Black>(&end) || !end.is_valid() {
                return None;
            }
        }
        let to = r.pick(end.white)?;
        let (before, white) = if end.black == 0 || r.chance(0.7) {
            let wanted = 2 + r.below(6);
            undo::capture(&end, Color::White, to, wanted, crown, r)?
        } else {
            let man = r.chance(0.8);
            undo::quiet(&end, Color::White, to, man, r)?
        };
        Some(Step { before, white, black: None, replies: 0 })
    }

    /// One pair of moves earlier. A bold step does more often what is seldom right: Black is free, a king comes from
    /// elsewhere, many pieces fall.
    fn earlier(&mut self, b: &Board, bold: bool) -> Option<Step> {
        let r = &mut self.random;
        let to = r.pick(b.black)?;
        let (middle, black) = if r.chance(if bold { 0.3 } else { 0.08 }) {
            let man = r.chance(0.5);
            undo::quiet(b, Color::Black, to, man, r)?
        } else {
            let more = if bold { 0.5 } else { 0.25 };
            let wanted = 1 + (0..3).filter(|_| r.chance(more)).count() as u32;
            undo::capture(b, Color::Black, to, wanted, if bold { 0.1 } else { 0.02 }, r)?
        };
        let replies = moves_of_black(&middle).len();
        // The solver does not follow a quiet move that leaves Black free to do many things.
        if !black.is_capture() && replies > self.solver.free_replies {
            return None;
        }
        let to = r.pick(middle.white)?;
        let (before, white) = if r.chance(0.25) {
            let wanted = 1 + r.chance(0.4) as u32 + r.chance(0.2) as u32;
            undo::capture(&middle, Color::White, to, wanted, 0.05, r)?
        } else {
            let man = !bold || r.chance(0.6);
            undo::quiet(&middle, Color::White, to, man, r)?
        };
        Some(Step { before, white, black: Some(black), replies })
    }

    /// A finale. If one of a few shows what is wanted, or what leads to it, that one.
    fn some_finale(&mut self) -> Option<Board> {
        let aim = self.order.wanted.0 | self.stones.0;
        let mut any = None;
        for _ in 0..if aim == 0 { 1 } else { 20 } {
            let Some(step) = self.finale() else { continue };
            any = Some(step.before);
            if tell(&[step]).types.0 & aim != 0 {
                break;
            }
        }
        any
    }

    /// A board one pair of moves earlier. If `aimed`, often one on which a wanted type would be there, provided that the
    /// rest of the solution stays; only then is the solver asked.
    fn some_earlier(&mut self, p: &Puzzle, aimed: bool) -> Option<Board> {
        let has = p.story.types;
        let missing = ALL.iter().map(|x| x.0).find(|t| AIMED.has(*t) && self.order.wanted.has(*t) && !has.has(*t));
        if let Some(t) = missing.filter(|_| aimed && self.random.chance(0.3)) {
            // First what comes before it.
            let next = stone(t).filter(|t| !has.has(*t)).unwrap_or(t);
            let mut line = vec![p.line[0]];
            line.extend_from_slice(&p.line);
            for _ in 0..PATIENCE {
                if let Some(step) = self.earlier(&p.board, true) {
                    line[0] = step;
                    if tell(&line).types.has(next) {
                        return Some(step.before);
                    }
                }
            }
        }
        // Few steps back exist, and most draws find none.
        (0..30).find_map(|_| self.earlier(&p.board, false)).map(|step| step.before)
    }

    /// A small change somewhere on the board.
    pub(crate) fn changed(&mut self, b: &Board) -> Board {
        let crown = self.crown();
        let r = &mut self.random;
        let mut b = *b;
        for _ in 0..1 + r.below(2) {
            let empty = !b.occupied();
            match r.below(14) {
                0..=4 => {
                    if let Some(s) = r.pick(empty & !RANK_1) {
                        b.black |= 1 << s;
                        b.kings |= (r.chance(crown) as u32) << s;
                    }
                }
                5 | 6 => {
                    if let Some(s) = r.pick(empty & !RANK_8) {
                        b.white |= 1 << s;
                    }
                }
                7 | 8 => {
                    if let Some(s) = r.pick(b.occupied()) {
                        b = without(&b, s);
                    }
                }
                9..=12 => {
                    // To a neighbouring or any other empty square.
                    if let Some(s) = r.pick(b.occupied()) {
                        let t = if r.chance(0.6) { neighbour(s, r.below(4)) } else { r.pick(empty).unwrap_or(32) };
                        if t < 32 && empty >> t & 1 != 0 {
                            let (white, king) = (b.white >> s & 1, b.kings >> s & 1);
                            b = without(&b, s);
                            b.white |= white << t;
                            b.black |= (1 - white) << t;
                            b.kings |= king << t;
                        }
                    }
                }
                _ => {
                    if let Some(s) = r.pick(b.occupied()) {
                        b.kings ^= 1 << s;
                    }
                }
            }
        }
        b
    }

    /// Tries so many boards, unless it is told to stop.
    pub fn search(&mut self, boards: u64, stop: impl Fn() -> bool) {
        let enough = self.tried.saturating_add(boards);
        while self.tried < enough && !stop() {
            let mut pool = self.best();
            if self.order.hard {
                // Only the hardest have children.
                pool.truncate(80);
            }
            // Those that have most of what is wanted, or of what leads to it.
            let near = |p: &&Puzzle| (share(p.story.types, self.order.wanted) * 8.0 + share(p.story.types, self.stones)) as u32;
            let nearest = pool.iter().map(|p| near(&p)).max().unwrap_or(0);
            let ready: Vec<&Puzzle> = pool.iter().filter(|p| nearest > 0 && near(p) == nearest).collect();
            let missing = pool.iter().filter(|p| p.story.types.has_all(self.order.wanted)).count() < ENOUGH;
            for _ in 0..1_000 {
                if self.tried >= enough || stop() {
                    return;
                }
                if pool.len() < 8 || self.random.chance(0.04) {
                    if let Some(b) = self.some_finale() {
                        self.consider(b, 1 + LONGER);
                    }
                    continue;
                }
                // The better, the more children. Half of the parents have what is wanted.
                let x = self.random.below(1 << 20) as f64 / (1 << 20) as f64;
                let p = if !ready.is_empty() && self.random.chance(0.5) {
                    ready[(x * x * ready.len() as f64) as usize]
                } else if missing && self.random.chance(0.5) {
                    // What nobody has yet comes as well from a plain puzzle as from a beautiful one.
                    &pool[(x * pool.len() as f64) as usize]
                } else {
                    &pool[(x * x * pool.len() as f64) as usize]
                };
                let longest = p.line.len() as u8 + LONGER;
                if self.random.chance(0.45) {
                    if let Some(b) = self.some_earlier(p, missing) {
                        self.consider(b, longest);
                    }
                } else {
                    let b = self.changed(&p.board);
                    self.consider(b, longest);
                }
            }
        }
    }

    // ------------------------------------------------------------ finishing

    /// Takes away what is not needed, and makes men of kings: whatever changes no move of the solution, and what leaves
    /// its length and its valued types.
    pub fn polish(&mut self, mut p: Puzzle) -> Puzzle {
        // While composing it had the story of a board without the kings that could be men. Some of them may have to stay.
        p.story = tell(&p.line);
        'again: loop {
            for k in Bits(p.board.kings) {
                let man = Board { kings: p.board.kings & !(1 << k), ..p.board };
                if let Some(q) = self.same_on(man, &p)
                    && self.is_sound(&q)
                {
                    p = q;
                    continue 'again;
                }
            }
            for s in Bits(p.board.occupied()) {
                let Some(q) = self.solved(without(&p.board, s), self.longest(), BUDGET_LATE) else { continue };
                let types = p.story.types.0 & (valued(WORTH.len()).0 | self.order.wanted.0);
                let good = q.line.len() == p.line.len() && q.story.types.has_all(Types(types))
                    || q.line.len() == p.line.len() && q.line.iter().zip(&p.line).all(|(x, y)| x.white == y.white);
                if good && self.is_sound(&q) {
                    p = q;
                    continue 'again;
                }
            }
            return p;
        }
    }

    /// Proves that no other white move wins, at any step. Returns the number of positions it took.
    pub fn prove(&mut self, p: &Puzzle, attempts: usize) -> Option<usize> {
        // From the end, which it shares with others: where one of them failed this one does so at once.
        p.line.iter().rev().map(|step| self.judge.is_only_way(step, attempts)).sum()
    }
}

fn free(order: &Order) -> usize {
    FREE + (order.hard || order.wanted.0 & CALM.0 != 0) as usize
}

/// What comes one step before a type.
fn stone(t: Type) -> Option<Type> {
    STONES.iter().find(|x| x.0 == t).map(|x| x.1)
}

/// All that leads to these types.
fn stones(types: Types) -> Types {
    let chain = |t: Type| std::iter::successors(stone(t), |t| stone(*t));
    let all = ALL.iter().filter(|x| types.has(x.0)).flat_map(|x| chain(x.0));
    Types(all.fold(0, |set, t| set | Types::of(&[t]).0) & !types.0)
}

/// The share of these types that a puzzle has.
fn share(has: Types, of: Types) -> f64 {
    (has.0 & of.0).count_ones() as f64 / of.0.count_ones().max(1) as f64
}

fn key(b: &Board) -> (u32, u32, u32) {
    (b.white, b.black, b.kings)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Also with another life before.
    #[test]
    fn the_same_seed_composes_the_same_puzzles() {
        let order = Order { wanted: Types::of(&[Type::Phoenix, Type::Lock]), ..Order::default() };
        let mut c = Composer::new(3, Judge::new(None), order);
        c.search(1_500, || false);
        let first: Vec<Board> = c.best().iter().map(|p| p.board).collect();
        assert!(first.len() > 10);
        c.search(500, || false);
        c.begin(3, order);
        c.search(1_500, || false);
        assert_eq!(c.best().iter().map(|p| p.board).collect::<Vec<_>>(), first);
    }
}
