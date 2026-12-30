//! Exam for pace: how many moves the engine (no tables) needs to win up to
//! three pieces against a lone king, next to the shortest win there is.
//!
//! ```text
//!     pace --tables DIR [--material KMM-K,KKM-K,...] [--positions N] [--nodes N]
//!         [--network PATH|none] [--endgame on|off] [--seed S] [--threads T]
//!         [--min-moves M]           starts whose shortest win is M moves at least (9)
//!         [--starts FILE]           these starts instead, one FEN a line, reported as one material
//!         [--defender end|table]    delays the end of the game, or the next capture or man move
//!         [--attacker engine|end]   `end` plays the shortest win: the exam of the exam
//!     pace --tables DIR --check     the numbers against the tables, the clocks and lines played out
//!     pace --line FEN MOVE ...      the shortest win after every move of a game (the last flag)
//!     pace --label FILE OUT         for each 16-byte record (White is to move) a signed byte: the plies to the
//!                                   end, negative if White is the lone king and loses, 0 if not covered or no win
//! ```
//!
//! The endgame tables count plies to the next capture or man move, so they
//! cannot say how long a win takes. Here the plies to the end of the game are
//! computed in memory, in seconds: White hurries, Black delays. They obey the
//! five-move rule (`game::verdict`: two pieces, or three with the lone king on
//! the main road), whose count is part of a state; the tables do not know it.
//! Next to the plies stands the longest run of quiet king plies the win needs,
//! so that `--check` can say where the 30-ply clock would come in between.
//!
//! Reported, over the games won: White's moves, the shortest win, the excess
//! with its standard error, the moves White wasted before its third king
//! stood, and when that was. PACE_GAMES=1 prints every game to stderr.
//!
//! `--defender table` is no test of pace while White has men: a man move is
//! always a ply away, so every reply looks alike to it, and it gives the king.
use shashki::bitboard::{Bits, MAIN_ROAD, RANK_8};
use shashki::egdb::Outcome;
use shashki::engine::{Engine, Limits, Options};
use shashki::movegen::{king_reach, legal_moves};
use shashki::moves::MoveList;
use shashki::{Board, Color, Move, Network, Position, Tables};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u32) -> u32 {
        (self.next() % n as u64) as u32
    }
}

/// Plies to the end in the high byte, the longest quiet run in the low one.
const OPEN: u16 = u16::MAX;
/// A quiet run no clock allows.
const TOO_LONG: u16 = 200;
/// Sets of one to three squares, which are kings, the lone king, the side to move, the count.
const SLOTS: usize = 5488 * 8 * 32 * 2 * 5;

fn plies(v: u16) -> u32 {
    v as u32 >> 8
}

/// White moves in a number of plies with White to move.
fn moves(plies: u32) -> u32 {
    plies.div_ceil(2)
}

/// A board and the moves White has made in the five-move ending it is in.
#[derive(Clone, Copy)]
struct State {
    board: Board,
    count: u8,
}

/// The five-move ending, as in `game::lone_limit`.
fn five(b: &Board) -> bool {
    let own = b.white.count_ones();
    b.white & b.kings != 0
        && b.black.count_ones() == 1
        && b.black & b.kings != 0
        && (own <= 2 || own == 3 && b.black & MAIN_ROAD != 0)
}

/// Runs the parts of some work side by side.
fn shared<T: Sync, R: Send>(work: &[T], threads: usize, f: impl Fn(&[T]) -> R + Sync) -> Vec<R> {
    std::thread::scope(|s| {
        let f = &f;
        let parts: Vec<_> = work.chunks(work.len().div_ceil(threads).max(1)).map(|part| s.spawn(move || f(part))).collect();
        parts.into_iter().map(|part| part.join().unwrap()).collect()
    })
}

/// The plies to the end from every state, for both sides to move.
struct Ends {
    values: Vec<AtomicU16>,
    five_moves: bool,
}

impl Ends {
    /// By distance: Black's states are settled at an even `d`, when all moves lead to settled ones, White's at
    /// an odd one, when a move does.
    fn solve(five_moves: bool, threads: usize) -> Ends {
        let ends = Ends { values: (0..SLOTS).map(|_| AtomicU16::new(OPEN)).collect(), five_moves };
        let all: Vec<State> = ends.states().collect();
        // With each state a reply of Black that is still open: until it is settled, neither is the state.
        let mut open: Vec<(State, usize)> = all.iter().map(|&at| (at, SLOTS)).collect();
        for d in (0u16..254).step_by(2) {
            let (left, settled): (Vec<_>, Vec<_>) = shared(&open, threads, |part| {
                let mut settled = Vec::new();
                let mut left = Vec::new();
                for &(at, watched) in part {
                    match ends.settle(at, Color::Black, d, watched) {
                        Some(open) => left.push(open),
                        None => settled.push(at),
                    }
                }
                (left, settled)
            })
            .into_iter()
            .unzip();
            open = left.concat();
            let settled = settled.concat();
            if d > 3 && settled.is_empty() {
                break;
            }
            let white = |at: State| {
                if ends.value(at, Color::White) == OPEN {
                    ends.settle(at, Color::White, d + 1, SLOTS);
                }
            };
            // The last capture and White's fifth move lead to no state of the list, and are 1 and 3 plies long
            // at most: twice all states are asked, then those a move before what was settled now.
            if d < 4 {
                shared(&all, threads, |part| part.iter().for_each(|&at| white(at)));
            } else {
                shared(&settled, threads, |part| part.iter().for_each(|at| ends.before(at, white)));
            }
        }
        ends
    }

    /// The states with White to move from which a quiet move may lead here, and some more.
    fn before(&self, at: &State, mut visit: impl FnMut(State)) {
        let Board { white, black, kings } = at.board;
        for to in Bits(white) {
            for from in Bits(king_reach(to, white | black)) {
                let white = white & !(1 << to) | 1 << from;
                let rest = kings & !(1 << to);
                for kings in [rest, rest | 1 << from] {
                    let board = Board { white, black, kings };
                    if board.is_valid() {
                        (0..self.counts(&board)).for_each(|count| visit(State { board, count }));
                    }
                }
            }
        }
    }

    fn counts(&self, b: &Board) -> u8 {
        if self.five_moves && five(b) { 5 } else { 1 }
    }

    fn states(&self) -> impl Iterator<Item = State> {
        boards().flat_map(|board| (0..self.counts(&board)).map(move |count| State { board, count }))
    }

    fn slot(at: State, side: Color) -> usize {
        let (mut set, mut kings) = ([0, 0, 32, 528][at.board.white.count_ones() as usize], 0);
        for (i, s) in Bits(at.board.white).enumerate() {
            let s = s as usize;
            set += [|s| s, |s| s * (s - 1) / 2, |s: usize| s * (s - 1) * (s - 2) / 6][i](s);
            kings |= (at.board.kings as usize >> s & 1) << i;
        }
        (((set * 8 + kings) * 32 + at.board.black.trailing_zeros() as usize) * 2 + side as usize) * 5 + at.count as usize
    }

    /// The state again, with the reply to watch, if it is not settled at step `d`.
    fn settle(&self, at: State, side: Color, d: u16, watched: usize) -> Option<(State, usize)> {
        if watched < SLOTS && self.values[watched].load(Relaxed) == OPEN {
            return Some((at, watched));
        }
        let p = Position { board: at.board, side, quiet_plies: 0 };
        let mut list = MoveList::new();
        legal_moves(&p, &mut list);
        let mut best = OPEN;
        for &m in list.iter() {
            let v = self.after(at, &p, m);
            if v >> 8 < d {
                let run = match v & 255 {
                    run if !m.is_irreversible() => (run + 1).min(TOO_LONG),
                    ..=30 => 1,
                    _ => TOO_LONG,
                };
                best = if side == Color::Black && best != OPEN { best.max(d << 8 | run) } else { best.min(d << 8 | run) };
            } else if side == Color::Black {
                let next = self.step(at, &p, m);
                let kept = next.board.white != 0 && next.count < 5;
                return Some((at, if kept { Self::slot(next, Color::White) } else { SLOTS }));
            }
        }
        if side == Color::Black && list.is_empty() {
            best = d << 8;
        }
        self.values[Self::slot(at, side)].store(best, Relaxed);
        (best == OPEN).then_some((at, SLOTS))
    }

    fn step(&self, at: State, p: &Position, m: Move) -> State {
        let board = p.make(m).board;
        // A capture begins another ending.
        let runs = self.five_moves && five(&at.board) && five(&board) && !m.is_capture();
        State { board, count: if runs { at.count + (p.side == Color::White) as u8 } else { 0 } }
    }

    fn after(&self, at: State, p: &Position, m: Move) -> u16 {
        self.value(self.step(at, p, m), p.side.flip())
    }

    fn value(&self, at: State, side: Color) -> u16 {
        if at.board.black == 0 {
            return 0;
        }
        if at.board.white == 0 {
            return OPEN;
        }
        if at.count < 5 {
            return self.values[Self::slot(at, side)].load(Relaxed);
        }
        // White's fifth move: a draw, but for the end of the game and a forced recapture.
        let p = Position { board: at.board, side, quiet_plies: 0 };
        let (mut list, mut answers) = (MoveList::new(), MoveList::new());
        let taken = legal_moves(&p, &mut list);
        if list.is_empty() {
            0
        } else if taken && list.iter().all(|&m| legal_moves(&p.make(m), &mut answers)) {
            2 << 8 | 1
        } else {
            OPEN
        }
    }

    /// White's move to the shortest win, Black's to the longest delay.
    fn best(&self, at: State, p: &Position) -> Move {
        let key = |&m: &Move| (self.after(at, p, m) ^ if p.side == Color::White { 0 } else { OPEN }, p.move_text(m));
        p.legal_moves().into_iter().min_by_key(key).unwrap()
    }
}

/// Every board of one to three white pieces against a black king.
fn boards() -> impl Iterator<Item = Board> {
    let sets = (0..32u32).flat_map(|a| (a..32).flat_map(move |b| (b..32).map(move |c| 1u32 << a | 1 << b | 1 << c)));
    // Two squares come twice, as a,a,b and a,b,b: the first is enough.
    let mut seen = std::collections::HashSet::new();
    sets.filter(move |&s| seen.insert(s)).flat_map(|white| {
        (0..8u32).filter(move |k| k >> white.count_ones() == 0).flat_map(move |k| {
            let kings = Bits(white).enumerate().fold(0, |set, (i, s)| set | (k >> i & 1) << s);
            let lone = Bits(if white & !kings & RANK_8 == 0 { !white } else { 0 });
            lone.map(move |s| Board { white, black: 1 << s, kings: kings | 1 << s })
        })
    })
}

fn read(fen: &str) -> Position {
    let p: Position = fen.parse().expect("FEN");
    let covered =
        (1..=3).contains(&p.board.white.count_ones()) && p.board.black.count_ones() == 1 && p.board.black & p.board.kings != 0;
    assert!(covered, "{p}: not one to three white pieces against a black king");
    p
}

fn name(b: &Board) -> String {
    let kings = (b.white & b.kings).count_ones() as usize;
    format!("{}{}-K", "K".repeat(kings), "M".repeat(b.white.count_ones() as usize - kings))
}

fn sample(rng: &mut Rng, material: &str, ends: &Ends, least: u32) -> Option<Position> {
    let white = material.strip_suffix("-K").filter(|w| (1..=3).contains(&w.len())).expect("one to three pieces against K");
    for _ in 0..1_000_000 {
        let mut board = Board { white: 0, black: 0, kings: 0 };
        for c in white.chars().chain(['k']) {
            let bit = loop {
                let bit = 1 << rng.below(32);
                if board.occupied() & bit == 0 && (c != 'M' || RANK_8 & bit == 0) {
                    break bit;
                }
            };
            *if c == 'k' { &mut board.black } else { &mut board.white } |= bit;
            board.kings |= if c == 'M' { 0 } else { bit };
        }
        let p = Position { board, side: Color::White, quiet_plies: 0 };
        let v = ends.value(State { board, count: 0 }, p.side);
        // A win of 60 plies at most meets no clock but the five-move rule, which is in the number.
        if plies(v) <= 60 && moves(plies(v)) >= least && v & 255 <= 30 && !p.legal_moves()[0].is_capture() {
            return Some(p);
        }
    }
    None
}

/// The defender of `men`: a draw if there is one, else the longest wait for a capture or a man move.
fn defend(p: &Position, tables: &Tables) -> Move {
    let rank = |q: &Position| match tables.outcome(q) {
        Some(Outcome::Loss(t)) => 2000 - t as i64,
        Some(Outcome::Win(t)) => t as i64,
        Some(Outcome::Draw) | None => 1000,
    };
    p.legal_moves().into_iter().min_by_key(|&m| (-rank(&p.make(m)), p.move_text(m))).unwrap()
}

struct Exam<'a> {
    ends: &'a Ends,
    options: Options,
    nodes: u64,
    /// The defender by the tables, if not by the end.
    tables: Option<&'a Tables>,
    engine: bool,
}

struct Game {
    won: bool,
    moves: u32,
    shortest: u32,
    /// Moves White wasted before its third king stood.
    wasted: u32,
    third: Option<u32>,
}

impl Exam<'_> {
    fn play(&self, start: Position) -> Game {
        let mut engine = Engine::new(&self.options).unwrap();
        let (mut history, mut played) = (vec![start], Vec::new());
        let mut at = State { board: start.board, count: 0 };
        let shortest = moves(plies(self.ends.value(at, start.side)));
        let kings = |b: &Board| (b.white & b.kings).count_ones();
        let mut g = Game { won: false, moves: 0, shortest, wasted: 0, third: (kings(&start.board) == 3).then_some(0) };
        while shashki::game::result(&history).is_none() && played.len() < 200 {
            let p = *history.last().unwrap();
            let m = match (p.side, self.tables) {
                (Color::White, _) if self.engine => {
                    engine.set_position(start, &played);
                    engine.go(&Limits::nodes(self.nodes), |_| {}).best().unwrap()
                }
                (Color::Black, Some(tables)) => defend(&p, tables),
                _ => self.ends.best(at, &p),
            };
            if p.side == Color::White {
                let (before, after) = (self.ends.value(at, p.side), self.ends.after(at, &p, m));
                if g.third.is_none() && before != OPEN && after != OPEN {
                    g.wasted += (plies(after) + 1 - plies(before)) / 2;
                }
                g.moves += 1;
            }
            at = self.ends.step(at, &p, m);
            if g.third.is_none() && kings(&at.board) == 3 {
                g.third = Some(g.moves);
            }
            history.push(p.make(m));
            played.push(m);
        }
        let result = shashki::game::result(&history).unwrap_or("cap");
        g.won = result == "White wins";
        if std::env::var_os("PACE_GAMES").is_some() {
            let line: Vec<String> = history.iter().zip(&played).map(|(p, &m)| p.move_text(m)).collect();
            eprintln!("{start} {result}: {} moves, shortest {shortest}, third king {:?} | {}", g.moves, g.third, line.join(" "));
        }
        g
    }
}

/// The shortest win after every move of a game.
fn line(ends: &Ends, fen: &str, texts: &[String]) {
    let start = read(fen);
    let mut history = vec![start];
    let mut at = State { board: start.board, count: 0 };
    let told =
        |v: u16| if v == OPEN { "not won".to_string() } else { format!("{:2} plies, {:2} moves", plies(v), moves(plies(v))) };
    println!("{start}: {}", told(ends.value(at, start.side)));
    let (mut wasted, mut given) = (0, 0);
    for (i, text) in texts.iter().enumerate() {
        let p = *history.last().unwrap();
        let m = p.parse_move(text).unwrap_or_else(|e| panic!("{e} in {p}"));
        let (before, after) = (ends.value(at, p.side), ends.after(at, &p, m));
        let best = plies(ends.after(at, &p, ends.best(at, &p)));
        let good: Vec<Move> = p.legal_moves().into_iter().filter(|&m| plies(ends.after(at, &p, m)) == best).collect();
        let mut note = format!("  ({} of {} moves as good)", good.len(), p.legal_moves().len());
        if before != OPEN && after != OPEN {
            let change = plies(before).abs_diff(plies(after) + 1) / 2;
            *if p.side == Color::White { &mut wasted } else { &mut given } += change;
            if change > 0 {
                let good: Vec<String> = good.iter().map(|&m| p.move_text(m)).collect();
                note = format!("  {} {change}: {}", if p.side == Color::White { "wasted" } else { "Black gave" }, good.join(" "));
            }
        } else if before != after {
            note = format!("  {}", if after == OPEN { "threw the win away" } else { "Black gave the win" });
        }
        println!("{:3}{} {text:8} {}{note}", i / 2 + 1, if p.side == Color::White { ".  " } else { "..." }, told(after));
        at = ends.step(at, &p, m);
        history.push(p.make(m));
    }
    println!(
        "White wasted {wasted} moves, Black gave {given}; result: {}",
        shashki::game::result(&history).unwrap_or("none yet")
    );
}

/// Whether every value follows from those after it. By induction over the plies the finite ones are then
/// the shortest wins, and no state left open is won.
fn follows(ends: &Ends) -> bool {
    ends.states().flat_map(|at| [(at, Color::White), (at, Color::Black)]).all(|(at, side)| {
        let p = Position { board: at.board, side, quiet_plies: 0 };
        let next = p.legal_moves().into_iter().map(|m| ends.after(at, &p, m));
        let next = if side == Color::White { next.min().unwrap_or(OPEN) } else { next.max().unwrap_or(OPEN) };
        let v = ends.value(at, side);
        match next {
            OPEN => v == if side == Color::Black && p.legal_moves().is_empty() { 0 } else { OPEN },
            _ => v != OPEN && plies(v) == plies(next) + 1,
        }
    })
}

/// By material, the most plies it stays the same when White plays the shortest win and Black anything, and
/// how often that is over the 60 which the rules allow with four pieces.
fn unchanged(ends: &Ends) -> BTreeMap<String, (u32, usize)> {
    let mut order: Vec<(State, Color)> = ends.states().flat_map(|at| [(at, Color::White), (at, Color::Black)]).collect();
    order.retain(|&(at, side)| ends.value(at, side) != OPEN);
    order.sort_by_key(|&(at, side)| plies(ends.value(at, side)));
    let (mut runs, mut most) = (vec![0u32; SLOTS], BTreeMap::new());
    for (at, side) in order {
        let p = Position { board: at.board, side, quiet_plies: 0 };
        let run = |m: Move| {
            let next = ends.step(at, &p, m);
            let same = next.board.black != 0 && name(&next.board) == name(&at.board);
            // After a fifth move only the forced recapture is left.
            1 + if !same {
                0
            } else if next.count == 5 {
                1
            } else {
                runs[Ends::slot(next, side.flip())]
            }
        };
        let r = match side {
            Color::White => run(ends.best(at, &p)),
            Color::Black => p.legal_moves().into_iter().map(run).max().unwrap_or(0),
        };
        runs[Ends::slot(at, side)] = r;
        let most = most.entry(name(&at.board)).or_insert((0, 0));
        *most = (r.max(most.0), most.1 + (r > 60 && at.count == 0) as usize);
    }
    most
}

/// The numbers against the tables, the clocks, and lines played out.
fn check(ends: &Ends, tables: &Tables, threads: usize) {
    let free = Ends::solve(false, threads);
    println!("every value follows from the next: {} with the five-move rule, {} without", follows(ends), follows(&free));
    let same = unchanged(ends);
    #[derive(Default)]
    struct Count {
        boards: usize,
        won: usize,
        tables_only: usize,
        here_only: usize,
        drawn_by_five: usize,
        longer_by_five: usize,
        free_run: usize,
        run: usize,
        long: usize,
        longest: u32,
    }
    let mut counts: BTreeMap<(u32, String), Count> = BTreeMap::new();
    let mut starts = Vec::new();
    for board in boards() {
        for side in [Color::White, Color::Black] {
            let at = State { board, count: 0 };
            let p = Position { board, side, quiet_plies: 0 };
            let c = counts.entry((board.white.count_ones(), name(&board))).or_default();
            let (v, w) = (ends.value(at, side), free.value(at, side));
            let outcome = tables.outcome(&p).unwrap();
            let tabled = matches!((side, outcome), (Color::White, Outcome::Win(_)) | (Color::Black, Outcome::Loss(_)));
            c.boards += 1;
            c.won += tabled as usize;
            c.tables_only += (tabled && w == OPEN) as usize;
            c.here_only += (!tabled && w != OPEN) as usize;
            c.free_run += (tabled && w != OPEN && w & 255 > 30) as usize;
            c.drawn_by_five += (w != OPEN && v == OPEN) as usize;
            if v != OPEN {
                assert!(v >> 8 >= w >> 8, "{p}: a rule cannot hasten the win");
                c.longer_by_five += (v >> 8 > w >> 8) as usize;
                c.run += (v & 255 > 30) as usize;
                c.long += (plies(v) > 60) as usize;
                c.longest = c.longest.max(plies(v));
                if v & 255 <= 30 {
                    starts.push(p);
                }
            }
        }
    }
    println!(
        "         positions     won   won only by  quiet run | five moves:     quiet run  over 60  longest  longest without  over"
    );
    println!(
        "                 by tables tables   here  over 30   | drawn  later    over 30    plies      win  a change of men    60"
    );
    for ((_, material), c) in &counts {
        let (stay, over) = same.get(material).copied().unwrap_or_default();
        println!(
            "{material:8} {:9} {:7} {:6} {:6} {:9}   | {:5} {:6} {:10} {:8} {:8} {stay:16} {over:5}",
            c.boards, c.won, c.tables_only, c.here_only, c.free_run, c.drawn_by_five, c.longer_by_five, c.run, c.long, c.longest
        );
    }
    // Every one of these must end by the rules of the game after exactly so many plies; against a
    // defender that moves at random, after as many at most.
    let next = AtomicUsize::new(0);
    let wrong = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(&start) = starts.get(next.fetch_add(1, Relaxed)) {
                    for random in [false, true] {
                        let mut rng = Rng(start.board.white as u64 ^ (start.board.kings as u64) << 32);
                        let mut at = State { board: start.board, count: 0 };
                        let (mut history, promised) = (vec![start], plies(ends.value(at, start.side)) as usize);
                        while shashki::game::result(&history).is_none() && history.len() < 200 {
                            let p = *history.last().unwrap();
                            let list = p.legal_moves();
                            let m = if random && p.side == Color::Black {
                                list[rng.below(list.len() as u32) as usize]
                            } else {
                                ends.best(at, &p)
                            };
                            at = ends.step(at, &p, m);
                            history.push(p.make(m));
                        }
                        let took = history.len() - 1;
                        let right = shashki::game::result(&history) == Some("White wins")
                            && if random { took <= promised } else { took == promised };
                        if !right && wrong.fetch_add(1, Relaxed) < 5 {
                            eprintln!("wrong: {start} promised {promised}, took {took}: {:?}", shashki::game::result(&history));
                        }
                    }
                }
            });
        }
    });
    println!("played out from {} positions, twice each: {} wrong", starts.len(), wrong.into_inner());
}

/// See `--label`.
fn label(ends: &Ends, file: &str, out: &str) {
    let of = |r: &[u8; 16]| {
        let word = |i: usize| u32::from_le_bytes(r[i..i + 4].try_into().unwrap());
        let (mut board, mut side) = (Board { white: word(0), black: word(4), kings: word(8) }, Color::White);
        if board.black.count_ones() > 1 || board.black & board.kings == 0 {
            // The board from the other side: is White the lone king?
            let Board { white, black, kings } = board;
            board = Board { white: black.reverse_bits(), black: white.reverse_bits(), kings: kings.reverse_bits() };
            side = Color::Black;
        }
        let covered =
            (1..=3).contains(&board.white.count_ones()) && board.black.count_ones() == 1 && board.black & board.kings != 0;
        let v = if covered { ends.value(State { board, count: 0 }, side) } else { OPEN };
        let n = if v == OPEN { 0 } else { plies(v) as i8 };
        (if side == Color::White { n } else { -n }) as u8
    };
    let records = std::fs::read(file).expect("records");
    std::fs::write(out, records.as_chunks::<16>().0.iter().map(of).collect::<Vec<u8>>()).expect("labels");
}

fn main() {
    let mut a = std::env::args().skip(1);
    let (mut dir, mut materials, mut positions, mut nodes, mut network, mut endgame, mut seed, mut threads, mut least) =
        (String::new(), "KMM-K,KKM-K,MMM-K,KKK-K".to_string(), 60, 100_000u64, None, true, 1u64, 4usize, 9u32);
    let (mut given, mut by_table, mut engine, mut checking): (Option<Vec<Position>>, _, _, _) = (None, false, true, false);
    let mut game: Option<Vec<String>> = None;
    let mut records: Option<(String, String)> = None;
    while let Some(flag) = a.next() {
        if flag == "--check" {
            checking = true;
            continue;
        }
        if flag == "--line" {
            game = Some(a.by_ref().collect());
            continue;
        }
        let v = a.next().unwrap_or_default();
        match flag.as_str() {
            "--label" => records = Some((v, a.next().expect("--label FILE OUT"))),
            "--tables" => dir = v,
            "--material" => materials = v,
            "--positions" => positions = v.parse().unwrap(),
            "--nodes" => nodes = v.parse().unwrap(),
            "--network" => network = (v != "none").then(|| Arc::new(Network::load(&v).unwrap())),
            "--endgame" => endgame = v == "on",
            "--seed" => seed = v.parse().unwrap(),
            "--min-moves" => least = v.parse().unwrap(),
            "--defender" => by_table = v == "table",
            "--attacker" => engine = v == "engine",
            "--starts" => {
                let text = std::fs::read_to_string(&v).expect("starts");
                given = Some(text.split_whitespace().map(read).collect());
                materials = "given".to_string();
            }
            "--threads" => threads = v.parse::<usize>().unwrap().clamp(1, 4),
            _ => panic!("unknown flag {flag}"),
        }
    }
    let total = std::time::Instant::now();
    let ends = Ends::solve(true, threads);
    eprintln!("solved in {:.1} s", total.elapsed().as_secs_f64());
    if let Some((file, out)) = records {
        return label(&ends, &file, &out);
    }
    if let Some(words) = game {
        return line(&ends, words.first().expect("--line FEN MOVE ..."), &words[1..]);
    }
    let tables = (checking || by_table).then(|| Tables::open(&dir).expect("tables"));
    if checking {
        return check(&ends, tables.as_ref().unwrap(), threads);
    }
    let options = Options { threads: 1, hash_kb: 4096, tables: None, network, endgame, ..Options::default() };
    let exam = Exam { ends: &ends, options, nodes, tables: tables.as_ref(), engine };
    for material in materials.split(',') {
        let mut rng = Rng(seed ^ material.bytes().fold(0, |h, c| h * 31 + c as u64));
        let starts: Vec<Position> = match &given {
            Some(list) => list.clone(),
            None => (0..positions).map_while(|_| sample(&mut rng, material, &ends, least)).collect(),
        };
        for p in &starts {
            let won = p.side == Color::White && ends.value(State { board: p.board, count: 0 }, p.side) != OPEN;
            assert!(won, "{p}: not a win with White to move");
        }
        let next = AtomicUsize::new(0);
        let games = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    while let Some(&p) = starts.get(next.fetch_add(1, Relaxed)) {
                        let g = exam.play(p);
                        games.lock().unwrap().push(g);
                    }
                });
            }
        });
        let games = games.into_inner().unwrap();
        let won: Vec<&Game> = games.iter().filter(|g| g.won).collect();
        let n = won.len().max(1) as f64;
        let mean = |f: &dyn Fn(&Game) -> f64| won.iter().map(|g| f(g)).sum::<f64>() / n;
        let excess = mean(&|g| g.moves as f64 - g.shortest as f64);
        let spread = mean(&|g| (g.moves as f64 - g.shortest as f64 - excess).powi(2)).sqrt() / n.sqrt();
        let third: Vec<u32> = won.iter().filter_map(|g| g.third).collect();
        println!(
            "{material:6} won {:3}/{} moves {:5.2} shortest {:5.2} excess {excess:5.2} +-{spread:.2} wasted before the third king {:5.2} third king at {:5.2} (in {})",
            won.len(),
            games.len(),
            mean(&|g| g.moves as f64),
            mean(&|g| g.shortest as f64),
            mean(&|g| g.wasted as f64),
            third.iter().sum::<u32>() as f64 / third.len().max(1) as f64,
            third.len()
        );
    }
    println!(
        "result: endgame={} nodes={nodes} seed={seed} seconds={:.1}",
        if endgame { "on" } else { "off" },
        total.elapsed().as_secs_f64()
    );
}
