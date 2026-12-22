//! Endgame exam: how well the engine, WITHOUT endgame tables, wins three kings
//! against a lone king against perfect defence, under the rules of Russian
//! draughts (game.rs: 15 moves for three kings against one, 5 with the lone
//! king on the main road a1-h8, 15 king moves each without capture,
//! threefold repetition).
//!
//! The examiner is exact: the distance to win, by retrograde analysis over
//! every position of at most three white kings against at most one black
//! king, computed at start (draw rules left out, so its numbers can be held
//! against the 15-move limit). It never helps the engine: it only chooses the
//! defender's moves and grades the result.
//!
//! The strong side is the engine through its library API, as the website
//! runs it: one thread, 4 MiB hash, no tables, the web network or the
//! hand-written evaluation, a node limit per move.
//!
//! The defender plays the move that loses slowest by exact distance (a draw
//! or a win first, if any), ties broken by the move text.

use shashki::{Board, Color, Engine, Limits, Move, Network, Options, Position, game};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// The examiner must know this one.
const SELF_TEST: (&str, u32) = ("W:WKh8,Ka1,Kd2:BKd8", 23);

// ------------------------------------------------------------------ examiner

/// Value of a position for the side to move, in plies. `Draw` is what the
/// retrograde analysis never decides: no forced win for either side.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum V {
    Draw,
    Win(u32),
    Loss(u32),
}

impl V {
    fn text(self) -> String {
        match self {
            V::Win(d) => format!("win in {d}"),
            V::Loss(d) => format!("loss in {d}"),
            V::Draw => "draw".into(),
        }
    }
    /// How good a child (valued for the opponent, who moves next) is for the
    /// side that moves into it. Smaller is better: a fast win for the mover,
    /// then a draw, then the longest loss.
    fn rank_for_mover(self) -> i64 {
        match self {
            V::Loss(d) => d as i64,
            V::Draw => 1_000,
            V::Win(d) => 10_000 - d as i64,
        }
    }
}

/// Sets of at most three white squares, ranked by the combinatorial number
/// system: 1 + 32 + 496 + 4960 of them.
const SETS: usize = 5489;
const OFFSET: [usize; 4] = [0, 1, 33, 529];

fn choose(n: u32, k: u32) -> usize {
    let n = n as usize;
    match k {
        1 => n,
        2 => n * n.saturating_sub(1) / 2,
        3 => n * n.saturating_sub(1) * n.saturating_sub(2) / 6,
        _ => unreachable!(),
    }
}

fn set_rank(set: u32) -> Option<usize> {
    let k = set.count_ones();
    if k > 3 {
        return None;
    }
    let (mut rank, mut rest, mut i) = (OFFSET[k as usize], set, 1);
    while rest != 0 {
        rank += choose(rest.trailing_zeros(), i);
        i += 1;
        rest &= rest - 1;
    }
    Some(rank)
}

struct Examiner {
    value: Vec<V>,
}

impl Examiner {
    /// Kings only, at most three white against at most one black.
    fn index(b: &Board, side: Color) -> Option<usize> {
        if b.kings != b.white | b.black || b.black.count_ones() > 1 {
            return None;
        }
        let rank = set_rank(b.white)?;
        let bk = if b.black == 0 { 32 } else { b.black.trailing_zeros() as usize };
        Some((rank * 33 + bk) * 2 + side as usize)
    }

    fn white_sets() -> Vec<u32> {
        let mut sets = vec![0u32];
        for a in 0..32 {
            sets.push(1 << a);
            for b in a + 1..32 {
                sets.push(1 << a | 1 << b);
                for c in b + 1..32 {
                    sets.push(1 << a | 1 << b | 1 << c);
                }
            }
        }
        sets
    }

    fn build() -> Examiner {
        let n = SETS * 33 * 2;
        let mut value = vec![V::Draw; n];
        let mut decided = vec![false; n];
        let mut open = vec![0u32; n];
        let mut edges: Vec<(u32, u32)> = Vec::with_capacity(8 << 20);
        let mut queue = VecDeque::new();
        for w in Examiner::white_sets() {
            for bk in 0..=32u32 {
                let b = if bk == 32 { 0 } else { 1 << bk };
                if w & b != 0 || w | b == 0 {
                    continue;
                }
                for side in [Color::White, Color::Black] {
                    let p = Position { board: Board { white: w, black: b, kings: w | b }, side, quiet_plies: 0 };
                    let i = Examiner::index(&p.board, side).expect("in range");
                    let moves = p.legal_moves();
                    open[i] = moves.len() as u32;
                    if moves.is_empty() {
                        value[i] = V::Loss(0);
                        decided[i] = true;
                        queue.push_back(i);
                    }
                    for m in moves {
                        let c = p.make(m);
                        let j = Examiner::index(&c.board, c.side).expect("captures only shrink the material");
                        edges.push((j as u32, i as u32));
                    }
                }
            }
        }
        // Parents of every position, packed.
        let mut first = vec![0u32; n + 1];
        for &(j, _) in &edges {
            first[j as usize + 1] += 1;
        }
        for k in 0..n {
            first[k + 1] += first[k];
        }
        let mut fill = first.clone();
        let mut parents = vec![0u32; edges.len()];
        for &(j, i) in &edges {
            parents[fill[j as usize] as usize] = i;
            fill[j as usize] += 1;
        }
        drop(edges);
        // In order of distance: a win is the shortest, a loss the longest.
        while let Some(j) = queue.pop_front() {
            for &i in &parents[first[j] as usize..first[j + 1] as usize] {
                let i = i as usize;
                if decided[i] {
                    continue;
                }
                match value[j] {
                    V::Loss(d) => {
                        value[i] = V::Win(d + 1);
                        decided[i] = true;
                        queue.push_back(i);
                    }
                    V::Win(d) => {
                        open[i] -= 1;
                        if open[i] == 0 {
                            value[i] = V::Loss(d + 1);
                            decided[i] = true;
                            queue.push_back(i);
                        }
                    }
                    V::Draw => unreachable!(),
                }
            }
        }
        Examiner { value }
    }

    /// Either colour may be the strong one: colours are swapped by turning
    /// the board.
    fn of(&self, p: &Position) -> V {
        if let Some(i) = Examiner::index(&p.board, p.side) {
            return self.value[i];
        }
        let f = p.board.flipped();
        self.value[Examiner::index(&f, p.side.flip()).expect("kings only, at most three against one")]
    }

    /// The best move for the side to move: fastest win, else a draw, else the
    /// slowest loss; ties broken by the move text.
    fn best(&self, p: &Position) -> Move {
        let mut best: Option<(i64, String, Move)> = None;
        for m in p.legal_moves() {
            let rank = self.of(&p.make(m)).rank_for_mover();
            let text = p.move_text(m);
            if best.as_ref().is_none_or(|(r, t, _)| (rank, &text) < (*r, t)) {
                best = Some((rank, text, m));
            }
        }
        best.expect("the defender can move").2
    }
}

// ------------------------------------------------------------------ games

#[derive(Clone, Debug, PartialEq)]
enum Outcome {
    Won,
    Drawn(&'static str),
    Cap,
    Lost,
}

struct Game {
    start: Position,
    /// Exact plies to the capture with best play, from the start.
    optimum: u32,
    outcome: Outcome,
    strong_moves: u32,
    /// Strong moves that kept to a shortest win.
    shortest: u32,
    /// The strong side's move that first gave the exact win away.
    gave_away_at: Option<u32>,
    /// The strong side's move after which the lone king took a king.
    king_lost_at: Option<u32>,
    /// The shortest exact win seen with the strong side to move: how close
    /// the engine came.
    closest: u32,
    /// game.rs let the game go on past the 15th move of three kings
    /// against one (it skips that count while the lone king is on the main
    /// road); the benchmark ends it there as a draw.
    rules_gap: bool,
    nodes: u64,
    line: Vec<String>,
}

/// When the engine starts afresh.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fresh {
    /// A new engine for every game; it keeps its table between the moves.
    Game,
    /// A new engine for every move, as the website calls it.
    Move,
    /// One engine for all the games of a worker, `new_game` before each.
    /// That leaves the killers and the table's age as they were, so the moves
    /// depend on the games before and on the number of threads.
    Reuse,
}

const GAP: &str = "three kings against one (15 moves, missed by game.rs: the lone king on the main road)";

struct Setup {
    nodes: u64,
    cap: usize,
    fresh: Fresh,
    options: Options,
}

fn play(ex: &Examiner, engine: &mut Engine, start: Position, setup: &Setup) -> Game {
    let V::Win(optimum) = ex.of(&start) else { panic!("start position {start} is not won") };
    let strong = start.side;
    let new = || Engine::new(&setup.options).expect("memory for the hash");
    match setup.fresh {
        Fresh::Game => *engine = new(),
        Fresh::Move => {}
        Fresh::Reuse => engine.new_game(),
    }
    let (mut history, mut moves, mut line) = (vec![start], Vec::new(), Vec::new());
    let mut p = start;
    let mut game = Game {
        start,
        optimum,
        outcome: Outcome::Cap,
        strong_moves: 0,
        shortest: 0,
        gave_away_at: None,
        king_lost_at: None,
        closest: optimum,
        rules_gap: false,
        nodes: 0,
        line: Vec::new(),
    };
    loop {
        let m = if p.side == strong {
            if setup.fresh == Fresh::Move {
                *engine = new();
            }
            engine.set_position(start, &moves);
            let info = engine.go(&Limits::nodes(setup.nodes), |_| {});
            let m = info.best().expect("the strong side can move");
            game.nodes += info.nodes;
            game.strong_moves += 1;
            let after = ex.of(&p.make(m));
            if let V::Win(d) = ex.of(&p) {
                game.closest = game.closest.min(d);
            }
            match ex.of(&p) {
                V::Win(d) if after == V::Loss(d - 1) => game.shortest += 1,
                V::Win(_) if after == V::Draw && game.gave_away_at.is_none() => {
                    game.gave_away_at = Some(game.strong_moves)
                }
                _ => {}
            }
            m
        } else {
            let m = ex.best(&p);
            if m.is_capture() && game.king_lost_at.is_none() {
                game.king_lost_at = Some(game.strong_moves);
            }
            m
        };
        line.push(p.move_text(m));
        moves.push(m);
        p = p.make(m);
        history.push(p);
        if let Some(result) = game::result(&history) {
            game.outcome = match result {
                "White wins" | "Black wins" => {
                    if (result == "White wins") == (strong == Color::White) {
                        Outcome::Won
                    } else {
                        Outcome::Lost
                    }
                }
                reason => Outcome::Drawn(reason),
            };
            break;
        }
        // The 15 moves of three kings against one count from the start, where
        // that material already stands, and hold wherever the lone king is.
        let (own, lone) = if strong == Color::White { (p.board.white, p.board.black) } else { (p.board.black, p.board.white) };
        if p.side != strong && own.count_ones() >= 3 && lone.count_ones() == 1 && game.strong_moves >= 15 {
            game.outcome = Outcome::Drawn(GAP);
            game.rules_gap = true;
            break;
        }
        if moves.len() >= setup.cap {
            break;
        }
    }
    game.line = line;
    game
}

fn pdn(start: &Position, line: &[String]) -> String {
    let mut out = String::new();
    let mut number = 1;
    let mut side = start.side;
    for (k, m) in line.iter().enumerate() {
        if side == Color::White {
            out += &format!("{number}. {m} ");
        } else {
            if k == 0 {
                out += &format!("{number}... ");
            }
            out += &format!("{m} ");
            number += 1;
        }
        side = side.flip();
    }
    out.trim_end().to_string()
}

/// Strong side's moves for a number of plies starting with its own move.
fn moves_of(plies: u32) -> u32 {
    plies.div_ceil(2)
}

// ------------------------------------------------------------------ random

struct SplitMix(u64);
impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (((self.next() >> 32) * n as u64) >> 32) as usize
    }
}

// ------------------------------------------------------------------ main

struct Args {
    nodes: u64,
    positions: usize,
    seed: u64,
    network: Option<String>,
    endgame: bool,
    threads: usize,
    cap: usize,
    min_plies: u32,
    max_plies: u32,
    black: bool,
    fresh: Fresh,
    failures: usize,
    fens: Vec<String>,
    check: Option<Vec<String>>,
    verbose: bool,
}

const USAGE: &str = "\
exam [options]
  --nodes N           nodes a move for the engine (default 25000)
  --positions P       start positions in the sample (default 100)
  --seed S            seed of the sample (default 1)
  --network PATH|none network file, or none for the hand-written evaluation
                      (default none)
  --endgame on|off    the engine's endgame principles (default off)
  --threads T         games played at once, 1 to 4 (default 1)
  --cap PLIES         end a game after this many plies (default 60)
  --min-plies D       sample only starts whose exact win takes at least D plies
  --max-plies D       ... at most D plies (default no limit)
  --black             the mirror: Black has the three kings and moves first
  --fresh game|move|reuse
                      a new engine for every game (default), for every move
                      (as the website calls it), or one engine per worker with
                      Engine::new_game before each game (not reproducible)
  --failures K        failed starts to print with their games (default 8)
  --fen FEN           play this start instead of a sample (repeatable)
  --verbose           print every game
  --check FEN [MOVES] the examiner's verdict on a line, then best play";

fn parse_args() -> Args {
    let mut a = Args {
        nodes: 25_000,
        positions: 100,
        seed: 1,
        network: None,
        endgame: false,
        threads: 1,
        cap: 60,
        min_plies: 0,
        max_plies: u32::MAX,
        black: false,
        fresh: Fresh::Game,
        failures: 8,
        fens: Vec::new(),
        check: None,
        verbose: false,
    };
    let mut it = std::env::args().skip(1);
    let need = |it: &mut dyn Iterator<Item = String>, flag: &str| -> String {
        it.next().unwrap_or_else(|| {
            eprintln!("{flag} needs a value\n{USAGE}");
            std::process::exit(2)
        })
    };
    let num = |s: String, flag: &str| -> u64 {
        s.replace('_', "").parse().unwrap_or_else(|_| {
            eprintln!("{flag}: not a number: {s}");
            std::process::exit(2)
        })
    };
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--endgame" => {
                a.endgame = match need(&mut it, &flag).as_str() {
                    "on" => true,
                    "off" => false,
                    v => {
                        eprintln!("--endgame: on or off, not {v}");
                        std::process::exit(2)
                    }
                }
            }
            "--nodes" => a.nodes = num(need(&mut it, &flag), &flag),
            "--positions" => a.positions = num(need(&mut it, &flag), &flag) as usize,
            "--seed" => a.seed = num(need(&mut it, &flag), &flag),
            "--network" => {
                let v = need(&mut it, &flag);
                a.network = if v == "none" { None } else { Some(v) };
            }
            "--threads" => a.threads = (num(need(&mut it, &flag), &flag) as usize).clamp(1, 4),
            "--cap" => a.cap = num(need(&mut it, &flag), &flag) as usize,
            "--min-plies" => a.min_plies = num(need(&mut it, &flag), &flag) as u32,
            "--max-plies" => a.max_plies = num(need(&mut it, &flag), &flag) as u32,
            "--black" => a.black = true,
            "--fresh" => {
                a.fresh = match need(&mut it, &flag).as_str() {
                    "game" => Fresh::Game,
                    "move" => Fresh::Move,
                    "reuse" => Fresh::Reuse,
                    other => {
                        eprintln!("--fresh: game, move or reuse, not {other}");
                        std::process::exit(2)
                    }
                }
            }
            "--failures" => a.failures = num(need(&mut it, &flag), &flag) as usize,
            "--fen" => a.fens.push(need(&mut it, &flag)),
            "--verbose" => a.verbose = true,
            "--check" => {
                a.check = Some(it.by_ref().collect());
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                std::process::exit(0)
            }
            _ => {
                eprintln!("unknown option {flag}\n{USAGE}");
                std::process::exit(2)
            }
        }
    }
    a
}

fn check(ex: &Examiner, args: &[String]) {
    let Some((fen, line)) = args.split_first() else {
        eprintln!("--check needs a FEN");
        std::process::exit(2)
    };
    let mut p: Position = fen.parse().expect("a FEN");
    println!("{p}: {} for the side to move", ex.of(&p).text());
    // Moves may come as PDN: numbers and results are skipped.
    let line: Vec<&String> = line
        .iter()
        .flat_map(|t| t.split_whitespace().map(String::from).collect::<Vec<_>>())
        .filter(|t| !t.ends_with('.') && !t.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '*'))
        .collect::<Vec<_>>()
        .leak()
        .iter()
        .collect();
    let mut history = vec![p];
    for (ply, text) in line.iter().enumerate() {
        let before = ex.of(&p);
        let m = p.parse_move(text).unwrap_or_else(|e| panic!("ply {}: {e:?}", ply + 1));
        let after = ex.of(&p.make(m));
        let best = ex.best(&p);
        let best_after = ex.of(&p.make(best));
        let verdict = if after.rank_for_mover() == best_after.rank_for_mover() {
            "best".to_string()
        } else {
            format!("not best: {} gives {} for the other side", p.move_text(best), best_after.text())
        };
        let side = if p.side == Color::White { "W" } else { "B" };
        println!(
            "ply {:2} {side} {:8} {:12} -> other side: {:12} {verdict}",
            ply + 1,
            p.move_text(m),
            before.text(),
            after.text()
        );
        p = p.make(m);
        history.push(p);
        if let Some(r) = game::result(&history) {
            println!("        game::result: {r}");
        }
    }
    if !line.is_empty() {
        println!("final: {} for the side to move", ex.of(&p).text());
    }
    let start: Position = fen.parse().unwrap();
    let mut q = start;
    let mut best = Vec::new();
    while !q.legal_moves().is_empty() && best.len() < 200 {
        let m = ex.best(&q);
        best.push(q.move_text(m));
        q = q.make(m);
    }
    println!("best play: {}", pdn(&start, &best));
}

fn main() {
    let args = parse_args();
    let t0 = Instant::now();
    let ex = Examiner::build();
    let built = t0.elapsed().as_secs_f64();
    let test: Position = SELF_TEST.0.parse().unwrap();
    let got = ex.of(&test);
    println!(
        "examiner: built in {built:.2} s; {} is {} for White ({})",
        SELF_TEST.0,
        got.text(),
        if got == V::Win(SELF_TEST.1) { "ok" } else { "WRONG" }
    );
    if got != V::Win(SELF_TEST.1) {
        std::process::exit(1);
    }
    if let Some(line) = &args.check {
        check(&ex, line);
        return;
    }

    // The pool: three white kings against one black king, White to move, won.
    let mut pool = Vec::new();
    let (mut drawn, mut beyond, mut lone_on_road) = (0, 0, 0);
    let mut longest: Option<(u32, Position)> = None;
    let mut by_moves = [0usize; 16];
    let road = shashki::bitboard::MAIN_ROAD;
    for w in Examiner::white_sets().into_iter().filter(|w| w.count_ones() == 3) {
        for bk in 0..32 {
            let b = 1u32 << bk;
            if w & b != 0 {
                continue;
            }
            let p = Position { board: Board { white: w, black: b, kings: w | b }, side: Color::White, quiet_plies: 0 };
            match ex.of(&p) {
                V::Win(d) => {
                    by_moves[moves_of(d).min(15) as usize] += 1;
                    if longest.is_none_or(|(l, _)| d > l) {
                        longest = Some((d, p));
                    }
                    if d > 29 {
                        beyond += 1;
                    }
                    if b & road != 0 {
                        lone_on_road += 1;
                    }
                    if (args.min_plies..=args.max_plies).contains(&d) {
                        pool.push(p);
                    }
                }
                V::Draw => drawn += 1,
                V::Loss(_) => {}
            }
        }
    }
    let won_all: usize = Examiner::white_sets()
        .into_iter()
        .filter(|w| w.count_ones() == 3)
        .map(|w| {
            (0..32)
                .filter(|&bk| w & 1 << bk == 0)
                .filter(|&bk| {
                    let p = Position {
                        board: Board { white: w, black: 1 << bk, kings: w | 1 << bk },
                        side: Color::White,
                        quiet_plies: 0,
                    };
                    matches!(ex.of(&p), V::Win(_))
                })
                .count()
        })
        .sum();
    println!(
        "pool: three kings against one, White to move: {won_all} won ({lone_on_road} of them with the lone king on the main road), {drawn} drawn; {beyond} wins need more than 29 plies (15 moves); the longest takes {} plies, e.g. {}",
        longest.map_or(0, |l| l.0),
        longest.map_or(String::new(), |l| l.1.to_string())
    );

    println!(
        "pool by exact optimum in moves: {}",
        (1..16).filter(|&k| by_moves[k] > 0).map(|k| format!("{k}: {}", by_moves[k])).collect::<Vec<_>>().join(", ")
    );
    let starts: Vec<Position> = if !args.fens.is_empty() {
        let starts: Vec<Position> = args.fens.iter().map(|f| f.parse().expect("a FEN")).collect();
        for p in &starts {
            if !matches!(ex.of(p), V::Win(_)) {
                eprintln!("{p}: {} for the side to move, not a win to play", ex.of(p).text());
                std::process::exit(1);
            }
        }
        starts
    } else {
        let mut rng = SplitMix(args.seed);
        let k = args.positions.min(pool.len());
        for i in 0..k {
            let j = i + rng.below(pool.len() - i);
            pool.swap(i, j);
        }
        pool.truncate(k);
        if args.black {
            pool.iter()
                .map(|p| Position { board: p.board.flipped(), side: Color::Black, quiet_plies: 0 })
                .collect()
        } else {
            pool
        }
    };
    if starts.is_empty() {
        eprintln!("no start positions");
        std::process::exit(1);
    }

    let network = args.network.as_ref().map(|path| {
        Arc::new(Network::load(path).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            std::process::exit(1)
        }))
    });
    let options = Options { threads: 1, hash_kb: 4096, tables: None, network, endgame: args.endgame, ..Options::default() };
    let setup = Setup { nodes: args.nodes, cap: args.cap, fresh: args.fresh, options };
    let eval_name = args.network.as_deref().map_or("hand-written evaluation".to_string(), |p| {
        std::path::Path::new(p).file_name().map_or(p.to_string(), |f| f.to_string_lossy().into_owned())
    });
    println!(
        "engine: {eval_name}, {} nodes a move, 1 search thread, 4 MiB hash, no tables, {}; {} games at once",
        args.nodes,
        match args.fresh {
            Fresh::Game => "a new engine for every game",
            Fresh::Move => "a new engine for every move (as the website)",
            Fresh::Reuse => "one engine per worker, new_game before each game",
        },
        args.threads
    );
    println!(
        "sample: {} start positions, seed {}, {}{}",
        starts.len(),
        args.seed,
        if args.black { "Black strong (mirrored)" } else { "White strong" },
        if args.min_plies > 0 || args.max_plies < u32::MAX {
            format!(", exact win in {}..={} plies", args.min_plies, args.max_plies)
        } else {
            String::new()
        }
    );

    let t1 = Instant::now();
    let next = AtomicUsize::new(0);
    let mut games: Vec<(usize, Game)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..args.threads)
            .map(|_| {
                s.spawn(|| {
                    let mut engine = Engine::new(&setup.options).expect("memory for the hash");
                    let mut done = Vec::new();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= starts.len() {
                            break done;
                        }
                        done.push((k, play(&ex, &mut engine, starts[k], &setup)));
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().expect("a worker")).collect()
    });
    games.sort_by_key(|(k, _)| *k);
    let games: Vec<Game> = games.into_iter().map(|(_, g)| g).collect();
    let seconds = t1.elapsed().as_secs_f64();

    // ---------------------------------------------------------- report
    let n = games.len();
    let won: Vec<&Game> = games.iter().filter(|g| g.outcome == Outcome::Won).collect();
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for g in &games {
        match &g.outcome {
            Outcome::Won => {}
            Outcome::Drawn(r) => *reasons.entry(format!("drawn: {r}")).or_default() += 1,
            Outcome::Cap => *reasons.entry(format!("cap of {} plies", args.cap)).or_default() += 1,
            Outcome::Lost => *reasons.entry("lost".into()).or_default() += 1,
        }
    }
    let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { 100.0 * a as f64 / b as f64 };
    let mean = |v: &mut dyn Iterator<Item = f64>| {
        let (s, c) = v.fold((0.0, 0usize), |(s, c), x| (s + x, c + 1));
        if c == 0 { 0.0 } else { s / c as f64 }
    };
    let avg_won_moves = mean(&mut won.iter().map(|g| g.strong_moves as f64));
    let avg_won_opt = mean(&mut won.iter().map(|g| moves_of(g.optimum) as f64));
    let avg_all_opt = mean(&mut games.iter().map(|g| moves_of(g.optimum) as f64));
    let in_reach = games.iter().filter(|g| g.optimum <= 29).count();
    let strong_moves: u32 = games.iter().map(|g| g.strong_moves).sum();
    let shortest: u32 = games.iter().map(|g| g.shortest).sum();
    let threw = games.iter().filter(|g| g.gave_away_at.is_some()).count();
    let lost_king = games.iter().filter(|g| g.king_lost_at.is_some()).count();
    let gaps = games.iter().filter(|g| g.rules_gap).count();
    let nodes: u64 = games.iter().map(|g| g.nodes).sum();
    // Same games, same digest: for checking that threads change nothing.
    let digest = games.iter().flat_map(|g| g.line.iter()).flat_map(|m| m.bytes().chain(*b" "))
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));

    println!();
    println!("positions:            {n} ({in_reach} winnable within 15 moves by exact play)");
    println!("won within the rule:  {} ({:.1}%)", won.len(), pct(won.len(), n));
    for (r, c) in &reasons {
        println!("  {r}: {c} ({:.1}%)", pct(*c, n));
    }
    if gaps > 0 {
        println!("  ({gaps} of these game.rs alone would have let go on past the 15th move)");
    }
    println!(
        "  of the games not won, {} lost a king to the lone king first",
        games.iter().filter(|g| g.outcome != Outcome::Won && g.king_lost_at.is_some()).count()
    );
    println!(
        "when won:             {avg_won_moves:.2} moves on average; exact optimum on the same starts {avg_won_opt:.2} (+{:.2})",
        avg_won_moves - avg_won_opt
    );
    println!("exact optimum, all:   {avg_all_opt:.2} moves on average");
    let hard: Vec<&Game> = games.iter().filter(|g| moves_of(g.optimum) >= 5).collect();
    let hard_won = hard.iter().filter(|g| g.outcome == Outcome::Won).count();
    println!(
        "needing 5+ moves:     {hard_won}/{} won ({:.1}%)",
        hard.len(),
        pct(hard_won, hard.len())
    );
    let failed_games: Vec<&Game> = games.iter().filter(|g| g.outcome != Outcome::Won).collect();
    if !failed_games.is_empty() {
        println!(
            "not won: exact optimum at the start {:.2} moves, closest the engine came {:.2} moves (on average)",
            mean(&mut failed_games.iter().map(|g| moves_of(g.optimum) as f64)),
            mean(&mut failed_games.iter().map(|g| moves_of(g.closest) as f64))
        );
    }
    println!(
        "engine moves on a shortest win: {:.1}% of {strong_moves}; games where a move gave the exact win away: {threw}; where a king was lost: {lost_king}",
        pct(shortest as usize, strong_moves as usize)
    );
    let mut given: Vec<u32> = games.iter().filter_map(|g| g.gave_away_at).collect();
    given.sort();
    if !given.is_empty() {
        println!(
            "the exact win was first given away at move {} (median), {} (first quartile), {} (third quartile)",
            given[given.len() / 2],
            given[given.len() / 4],
            given[given.len() * 3 / 4]
        );
    }
    let road = shashki::bitboard::MAIN_ROAD;
    let on_road = |g: &&Game| {
        let lone = if g.start.side == Color::White { g.start.board.black } else { g.start.board.white };
        lone & road != 0
    };
    let (r, o): (Vec<&Game>, Vec<&Game>) = games.iter().partition(on_road);
    let won_of = |v: &[&Game]| v.iter().filter(|g| g.outcome == Outcome::Won).count();
    println!(
        "lone king starting on the main road: {}/{} won; elsewhere {}/{} won",
        won_of(&r),
        r.len(),
        won_of(&o),
        o.len()
    );
    let buckets: [(u32, u32); 6] = [(1, 1), (2, 4), (5, 7), (8, 10), (11, 13), (14, 99)];
    let by: Vec<String> = buckets
        .iter()
        .filter_map(|&(lo, hi)| {
            let of: Vec<&Game> =
                games.iter().filter(|g| (lo..=hi).contains(&moves_of(g.optimum))).collect();
            if of.is_empty() {
                return None;
            }
            let w = of.iter().filter(|g| g.outcome == Outcome::Won).count();
            let name = if lo == hi { format!("{lo}") } else if hi == 99 { format!("{lo}+") } else { format!("{lo}-{hi}") };
            Some(format!("{name}: {w}/{}", of.len()))
        })
        .collect();
    println!("won by exact optimum (moves): {}", by.join(", "));
    println!(
        "time: {seconds:.1} s for the games ({:.2} M nodes, {:.2} M nodes/s over {} threads), examiner {built:.2} s",
        nodes as f64 / 1e6,
        nodes as f64 / 1e6 / seconds.max(1e-9),
        args.threads
    );
    let failed: Vec<&Game> = games.iter().filter(|g| g.outcome != Outcome::Won).collect();
    if !failed.is_empty() && args.failures > 0 {
        println!("\nfailed starts (first {} of {}):", args.failures.min(failed.len()), failed.len());
        for g in failed.iter().take(args.failures) {
            let why = match &g.outcome {
                Outcome::Drawn(r) => r.to_string(),
                Outcome::Cap => "cap".into(),
                Outcome::Lost => "lost".into(),
                Outcome::Won => unreachable!(),
            };
            println!(
                "  {}  exact win in {} plies ({} moves); {why} after {} moves{}",
                g.start,
                g.optimum,
                moves_of(g.optimum),
                g.strong_moves,
                match (g.gave_away_at, g.king_lost_at) {
                    (Some(a), Some(k)) => format!("; the exact win given away at move {a}, a king lost after move {k}"),
                    (Some(a), None) => format!("; the exact win given away at move {a}"),
                    (None, Some(k)) => format!("; a king lost after move {k}"),
                    (None, None) => String::new(),
                }
            );
            println!("    {}", pdn(&g.start, &g.line));
        }
    }
    if args.verbose {
        println!("\nall games:");
        for g in &games {
            println!(
                "  {}  optimum {} moves, {:?} after {} moves: {}",
                g.start,
                moves_of(g.optimum),
                g.outcome,
                g.strong_moves,
                pdn(&g.start, &g.line)
            );
        }
    }
    println!(
        "\nresult: eval={} endgame={} nodes={} positions={n} seed={} won={} rate={:.3} avg_moves_won={avg_won_moves:.2} avg_optimum_won={avg_won_opt:.2} avg_optimum_all={avg_all_opt:.2} hard_won={hard_won}/{} seconds={seconds:.1} digest={digest:016x}",
        eval_name.replace(' ', "-"),
        if args.endgame { "on" } else { "off" },
        args.nodes,
        args.seed,
        won.len(),
        won.len() as f64 / n as f64,
        hard.len()
    );
}
