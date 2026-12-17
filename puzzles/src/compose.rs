//! The composer: begins with a finale, goes backwards move by move, and lets the best of each kind have children.

use crate::ideas::{Story, neighbour, tell};
use crate::random::Random;
use crate::refute::Judge;
use crate::solve::{Solver, Step, moves_of_black, moves_of_white};
use crate::undo;
use shashki::bitboard::{Bits, RANK_1, RANK_8, RANK_OF};
use shashki::board::{Black, White};
use shashki::movegen::has_move;
use shashki::{Board, Color};
use std::collections::{HashMap, HashSet};

/// The longest solution, in white moves.
pub const LONGEST: u8 = 14;
/// White decisions the solver may look at for one board.
const BUDGET: u64 = 30_000;
/// Engine nodes for each other white move while composing; the proof comes at the end.
const GLANCE: u64 = 1_500;

#[derive(Clone, Debug)]
pub struct Puzzle {
    pub board: Board,
    pub line: Vec<Step>,
    pub story: Story,
    pub score: f64,
}

/// What a puzzle is like. The collection keeps the best of each kind, so it cannot fill up with one trick.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Kind {
    moves: u8,
    ideas: u16,
    /// 0 to 3: how far Black is ahead in pieces.
    ahead: u8,
}

fn beauty(board: &Board, line: &[Step], s: &Story, wanted: u16) -> f64 {
    let moves = line.len() as f64;
    // A move without an alternative is no riddle, and a first move that captures gives the idea away.
    let choices = line.iter().filter(|s| moves_of_white(&s.before).len() > 1).count() as f64;
    let opens_quietly = !line[0].white.is_capture() && moves_of_white(board).len() > 1;
    // Chasing a last piece is no combination.
    let waits = line.iter().filter(|s| s.black.is_some_and(|b| !b.is_capture())).count() as f64;
    let (white, black) = (board.white.count_ones() as f64, board.black.count_ones() as f64);
    let kings = |set: u32| (set & board.kings).count_ones() as f64;
    // Men deep in the camp of the other side.
    let deep = |set: u32, far: &dyn Fn(u8) -> bool| {
        Bits(set & !board.kings).filter(|&q| far(RANK_OF[q as usize])).count() as f64
    };
    let chaos = deep(board.white, &|r| r >= 4) + deep(board.black, &|r| r <= 3);
    // The same white piece giving itself again and again, or the same answer, is dull.
    let variety = s.actors as f64 / moves;
    0.5 * moves.min(10.0)
        + 1.3 * choices.min(10.0)
        + if opens_quietly { 4.0 } else { 0.0 }
        + 4.0 * (s.ideas & wanted).count_ones() as f64
        - 1.5 * waits
        + 1.6 * s.ideas.count_ones() as f64
        + 0.5 * (s.given as f64).min(9.0)
        + 0.8 * (s.strike as f64).min(8.0)
        + 1.0 * (s.locked as f64).min(6.0)
        + 1.0 * (s.dragged as f64).min(4.0)
        + 0.4 * (black - white).clamp(0.0, 6.0)
        + 0.25 * chaos.min(8.0)
        + 0.4 * (s.branches as f64).min(5.0)
        + 2.0 * variety
        + 0.5 * s.quiet as f64
        - 1.5 * s.idle as f64
        - 2.0 * kings(board.white)
        - 1.0 * kings(board.black)
}

pub struct Composer {
    pub random: Random,
    solver: Solver,
    pub judge: Judge,
    /// Boards known to be sound, so that a longer puzzle need not check its end again.
    sound: HashMap<Board, bool>,
    pub kinds: HashMap<Kind, Puzzle>,
    pub tried: u64,
    /// Ideas that were asked for.
    wanted: u16,
}

impl Composer {
    pub fn new(seed: u64, judge: Judge, wanted: u16) -> Composer {
        Composer {
            random: Random(seed),
            solver: Solver::default(),
            judge,
            sound: HashMap::new(),
            kinds: HashMap::new(),
            tried: 0,
            wanted,
        }
    }

    /// The puzzle on a board, if it has one solution as far as a quick look can tell.
    pub fn puzzle(&mut self, board: Board) -> Option<Puzzle> {
        self.tried += 1;
        if !board.is_valid() || board.white == 0 || board.black == 0 {
            return None;
        }
        self.solver.budget(BUDGET);
        let line = self.solver.solution(&board, LONGEST).ok()??;
        if !line.iter().rev().all(|step| self.is_sound(step)) {
            return None;
        }
        let story = tell(&line);
        let score = beauty(&board, &line, &story, self.wanted);
        Some(Puzzle { board, line, story, score })
    }

    fn is_sound(&mut self, step: &Step) -> bool {
        if let Some(&known) = self.sound.get(&step.before) {
            return known;
        }
        let good = moves_of_white(&step.before)
            .iter()
            .filter(|m| **m != step.white)
            .all(|&m| !self.judge.suspicious(&step.before.make::<White>(m), GLANCE));
        if self.sound.len() > 1 << 20 {
            self.sound.clear();
        }
        self.sound.insert(step.before, good);
        good
    }

    /// A board one white move before the end.
    fn finale(&mut self) -> Option<Board> {
        let r = &mut self.random;
        let mut end = Board { white: 0, black: 0, kings: 0 };
        let anywhere = |r: &mut Random, not: u32| r.pick(!not);
        for _ in 0..1 + r.below(3) {
            let s = anywhere(r, end.occupied())?;
            end.white |= 1 << s;
            if RANK_8 >> s & 1 != 0 || r.chance(0.08) {
                end.kings |= 1 << s;
            }
        }
        if r.chance(0.6) {
            // Men that cannot move: put something in the way until none can.
            for _ in 0..1 + r.below(6) {
                let s = anywhere(r, end.occupied() | RANK_1)?;
                end.black |= 1 << s;
            }
            for _ in 0..24 {
                let moves = moves_of_black(&end);
                let Some(&m) = moves.first() else { break };
                let to = m.to();
                if end.occupied() >> to & 1 != 0 || m.king_after() != 0 && RANK_1 >> to & 1 == 0 {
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
        if end.black == 0 || r.chance(0.6) {
            let wanted = 2 + r.below(6);
            undo::capture(&end, Color::White, wanted, 0.03, r)
        } else {
            undo::quiet(&end, r)
        }
    }

    /// One pair of moves earlier.
    fn earlier(&mut self, b: &Board) -> Option<Board> {
        let r = &mut self.random;
        let wanted = 1 + r.chance(0.35) as u32 + r.chance(0.2) as u32 + r.chance(0.1) as u32;
        let middle = undo::capture(b, Color::Black, wanted, 0.02, r)?;
        if r.chance(0.25) {
            let wanted = 1 + r.chance(0.4) as u32 + r.chance(0.2) as u32;
            undo::capture(&middle, Color::White, wanted, 0.02, r)
        } else {
            undo::quiet(&middle, r)
        }
    }

    /// A small change somewhere on the board.
    fn changed(&mut self, b: &Board) -> Board {
        let r = &mut self.random;
        let mut b = *b;
        for _ in 0..1 + r.below(2) {
            let empty = !b.occupied();
            match r.below(6) {
                0 | 1 => {
                    if let Some(s) = r.pick(empty & !RANK_1) {
                        b.black |= 1 << s;
                    }
                }
                2 => {
                    if let Some(s) = r.pick(empty & !RANK_8) {
                        b.white |= 1 << s;
                    }
                }
                3 => {
                    if let Some(s) = r.pick(b.occupied()) {
                        b = without(&b, s);
                    }
                }
                4 => {
                    // To a neighbouring or any other empty square.
                    if let Some(s) = r.pick(b.occupied()) {
                        let t = if r.chance(0.6) { neighbour(s, r.below(4)) } else { r.pick(empty).unwrap_or(32) };
                        if t < 32 && empty >> t & 1 != 0 {
                            let (white, king) = (b.white >> s & 1, b.kings >> s & 1);
                            b = without(&b, s);
                            if white != 0 { b.white |= 1 << t } else { b.black |= 1 << t }
                            b.kings |= king << t;
                        }
                    }
                }
                _ => {
                    if let Some(s) = r.pick(b.kings) {
                        b.kings &= !(1 << s);
                    }
                }
            }
        }
        b
    }

    fn keep(&mut self, p: Puzzle) {
        let ahead = p.board.black.count_ones() as i32 - p.board.white.count_ones() as i32;
        let kind = Kind { moves: p.line.len() as u8, ideas: p.story.ideas, ahead: (ahead.clamp(-1, 5) + 1) as u8 / 2 };
        if self.kinds.get(&kind).is_none_or(|old| p.score > old.score) {
            self.kinds.insert(kind, p);
        }
    }

    /// One attempt. `pool` are the boards to choose parents from, the best first.
    pub fn attempt(&mut self, pool: &[Board]) {
        let board = if pool.len() < 8 || self.random.chance(0.1) {
            self.finale()
        } else {
            // The better, the more children.
            let x = self.random.below(1 << 20) as f64 / (1 << 20) as f64;
            let parent = pool[(x * x * pool.len() as f64) as usize];
            if self.random.chance(0.75) { self.earlier(&parent) } else { Some(self.changed(&parent)) }
        };
        if let Some(p) = board.and_then(|b| self.puzzle(b)) {
            self.keep(p);
        }
    }

    /// Takes away what is not needed, and makes men of kings, as long as the solution keeps its length and ideas.
    pub fn polish(&mut self, mut p: Puzzle) -> Puzzle {
        loop {
            let mut better = None;
            for s in Bits(p.board.occupied()) {
                let mut tries = vec![without(&p.board, s)];
                if p.board.kings >> s & 1 != 0 {
                    tries.push(Board { kings: p.board.kings & !(1 << s), ..p.board });
                }
                for b in tries {
                    if let Some(q) = self.puzzle(b)
                        && q.line.len() == p.line.len()
                        && q.story.ideas == p.story.ideas
                    {
                        better = Some(q);
                    }
                }
                if better.is_some() {
                    break;
                }
            }
            match better {
                Some(q) => p = q,
                None => return p,
            }
        }
    }

    /// Other first moves after which all answers of Black but one lose.
    pub fn false_trails(&mut self, p: &Puzzle) -> usize {
        let mut trails = 0;
        for &m in moves_of_white(&p.board).iter() {
            if m == p.line[0].white {
                continue;
            }
            let after = p.board.make::<White>(m);
            let replies = moves_of_black(&after);
            let mut holding = 0;
            for &r in replies.iter() {
                self.solver.budget(BUDGET);
                holding += !self.solver.wins(&after.make::<Black>(r), LONGEST - 1).unwrap_or(false) as usize;
            }
            trails += (replies.len() >= 2 && holding == 1) as usize;
        }
        trails
    }

    /// Proves that no other white move wins, at any step. Returns the number of positions it took.
    pub fn prove(&mut self, p: &Puzzle) -> Option<usize> {
        let mut total = 0;
        for step in &p.line {
            for &m in moves_of_white(&step.before).iter() {
                if m != step.white {
                    total += self.judge.holds(&step.before.make::<White>(m), 6_000, 3_000)?;
                }
            }
        }
        Some(total)
    }
}

pub fn without(b: &Board, s: u32) -> Board {
    let keep = !(1 << s);
    Board { white: b.white & keep, black: b.black & keep, kings: b.kings & keep }
}

/// Whether two puzzles are the same thing in different clothes: nearly the same board, or a third of the white moves in
/// common, or the same last strike.
pub fn alike(a: &Puzzle, b: &Puzzle) -> bool {
    let moves = |p: &Puzzle| p.line.iter().map(|s| s.white.from_to()).collect::<HashSet<_>>();
    let (x, y) = (moves(a), moves(b));
    let common = x.intersection(&y).count();
    let last = |p: &Puzzle| p.line.last().map(|s| (s.white.captured(), s.white.to()));
    let differ = (a.board.white ^ b.board.white).count_ones() + (a.board.black ^ b.board.black).count_ones();
    last(a) == last(b) || differ <= 6 || 3 * common >= x.len().min(y.len()).max(3)
}
