//! Exam for endings of up to four pieces, or five, for whole programs: each engine wins won endings and holds out in lost ones
//! against a perfect opponent, and with two engines the second is compared with the first.
//!
//! ```text
//!     endings --tables DIR --engine PROGRAM [--engine PROGRAM] [--option NAME=VALUE]...
//!         [--positions N]   starts of each material and each side of it (100)
//!         [--nodes N]       positions a move (25000)
//!         [--min-plies P]   starts at least so far from the end (15)
//!         [--seed S] [--threads T]
//!         [--pieces 5]      endings of up to five pieces, which take a minute to solve
//!         [--cache FILE]    keeps what was solved, for the next run
//!         [--material KKK-KM,...]   only these, the pieces of the engine first
//!         [--role won|lost] only one half of the exam
//!         [--pairs yes]     prints every start: `pair MATERIAL COST WON COST WON`, for lab/endings/judge.py
//! ```
//!
//! The plies to the end of the game are computed here from the tables, which count only to the next capture or man move.
//! White hurries and Black delays, or the other way round. The opponent plays by them, and an engine is told nothing.
//! The numbers do not know the rules of draws, but the games do, so a start counts only if perfect play ends by the
//! rules as it should.
//!
//! What a game costs, in half-moves: in a won ending those above the shortest win, or 60 without a win; in a lost one
//! those that the game was shorter than it could be. Engines that search a number of positions make the same moves in every
//! run. Two are compared start by start, and `worse` means a difference that chance makes in 1 of 200 exams. Then the exit code is 1.
use shashki::egdb::Outcome;
use shashki::movegen::legal_moves;
use shashki::moves::MoveList;
use shashki::{Board, Color, Move, Position, Tables};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// The most pieces, unless `--pieces` says otherwise.
const MAX: u32 = 4;
/// No length is known: a draw, or not settled yet.
const OPEN: u8 = u8::MAX;
/// What a win given away costs.
const GIVEN_AWAY: i64 = 60;

/// The plies to the end from every board with White to move, won or lost.
struct Ends(Vec<AtomicU8>);

fn choose(n: u32, k: u32) -> usize {
    (0..k as usize).fold(1, |c, i| c * (n as usize - i) / (i + 1))
}

/// A number for each board of up to `MAX` pieces, below `slot` of an empty board with one piece more.
fn slot(b: &Board) -> usize {
    let (mut left, mut set, mut kinds, mut count) = (b.occupied(), 0, 0, 0);
    while left != 0 {
        let square = left.trailing_zeros();
        count += 1;
        set += choose_from(square, count);
        kinds = kinds << 2 | (b.white >> square & 1) << 1 | b.kings >> square & 1;
        left &= left - 1;
    }
    start_of(count) + (set << (2 * count)) + kinds as usize
}

fn choose_from(square: u32, k: u32) -> usize {
    if square < k { 0 } else { choose(square, k) }
}

fn start_of(count: u32) -> usize {
    (0..count).map(|n| choose(32, n) << (2 * n)).sum()
}

/// Every board of at most `most` pieces with a piece of each side.
fn boards(most: u32, mut visit: impl FnMut(Board)) {
    fn add(b: Board, from: u32, most: u32, visit: &mut impl FnMut(Board)) {
        if b.white != 0 && b.black != 0 && b.is_valid() {
            visit(b);
        }
        if b.piece_count() == most {
            return;
        }
        for s in from..32 {
            for kind in 0..4u32 {
                add(
                    Board {
                        white: b.white | (kind >> 1) << s,
                        black: b.black | (kind >> 1 ^ 1) << s,
                        kings: b.kings | (kind & 1) << s,
                    },
                    s + 1,
                    most,
                    visit,
                );
            }
        }
    }
    add(Board { white: 0, black: 0, kings: 0 }, 0, most, &mut visit);
}

impl Ends {
    fn solve(tables: &Tables, most: u32, threads: usize) -> Ends {
        let ends = Ends((0..start_of(most + 1)).map(|_| AtomicU8::new(OPEN)).collect());
        // The boards that are lost and those that are won, with the plies that the tables know as the least.
        let mut open: [Vec<(Board, u8)>; 2] = Default::default();
        boards(most, |b| match tables.outcome(&Position { board: b, side: Color::White, quiet_plies: 0 }) {
            Some(Outcome::Loss(t)) => open[0].push((b, t as u8)),
            Some(Outcome::Win(t)) => open[1].push((b, t as u8)),
            _ => {}
        });
        for d in 0..OPEN {
            let part = &mut open[d as usize % 2];
            let left = shared(part, threads, |part| {
                part.iter().copied().filter(|(b, least)| *least > d || !ends.settle(b, d)).collect::<Vec<_>>()
            });
            *part = left.concat();
            if open.iter().all(Vec::is_empty) {
                return ends;
            }
        }
        panic!("{} boards that the tables call decided have no end", open[0].len() + open[1].len());
    }

    /// What `solve` found, from a file if there is one.
    fn open(tables: &Tables, most: u32, cache: &str, threads: usize) -> Ends {
        match std::fs::read(cache) {
            Ok(bytes) if bytes.len() == start_of(most + 1) => Ends(bytes.into_iter().map(AtomicU8::new).collect()),
            _ => {
                let ends = Ends::solve(tables, most, threads);
                if !cache.is_empty() {
                    let bytes: Vec<u8> = ends.0.iter().map(|v| v.load(Relaxed)).collect();
                    // Under another name first: a run beside this one never reads half a file.
                    let part = format!("{cache}.{}", std::process::id());
                    std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, cache)).expect("the cache is written");
                }
                ends
            }
        }
    }

    /// Whether the board ends in `d` plies: a win when one move leads to a loss a ply shorter, a loss when every move
    /// leads to a win that is.
    fn settle(&self, b: &Board, d: u8) -> bool {
        let p = Position { board: *b, side: Color::White, quiet_plies: 0 };
        let mut list = MoveList::new();
        legal_moves(&p, &mut list);
        let mut next = list.iter().map(|&m| self.plies(&p.make(m)));
        let settled = if d % 2 == 1 { next.any(|v| v == d - 1) } else { next.all(|v| v < d && v % 2 == 1) };
        if settled {
            self.0[slot(b)].store(d, Relaxed);
        }
        settled
    }

    /// Odd if the side to move wins, even if it loses.
    fn plies(&self, p: &Position) -> u8 {
        let b = if p.side == Color::White { p.board } else { p.board.flipped() };
        if b.white == 0 { 0 } else { self.0[slot(&b)].load(Relaxed) }
    }

    /// The quickest win, or the longest delay.
    fn best(&self, p: &Position) -> Move {
        let key = |m: &Move| match self.plies(&p.make(*m)) {
            OPEN => 1000,
            v if v % 2 == 0 => v as i32,
            v => 3000 - v as i32,
        };
        p.legal_moves().into_iter().min_by_key(|m| (key(m), p.move_text(*m))).unwrap()
    }
}

/// Runs the parts of some work side by side.
fn shared<T: Sync, R: Send>(work: &[T], threads: usize, f: impl Fn(&[T]) -> R + Sync) -> Vec<R> {
    std::thread::scope(|s| {
        let f = &f;
        let parts: Vec<_> = work.chunks(work.len().div_ceil(threads).max(1)).map(|part| s.spawn(move || f(part))).collect();
        parts.into_iter().map(|part| part.join().unwrap()).collect()
    })
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

/// One program, which speaks the protocol of `shashki`.
struct Player {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Player {
    fn start(program: &str, options: &[String]) -> Player {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("{program}: {e}"));
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        let mut player = Player { child, input, output };
        for option in options {
            let (name, value) = option.split_once('=').expect("--option NAME=VALUE");
            player.ask(&format!("setoption name {name} value {value}\nisready"), "readyok");
        }
        player
    }

    fn ask(&mut self, question: &str, answer: &str) -> String {
        writeln!(self.input, "{question}").expect("the engine reads");
        let mut line = String::new();
        loop {
            line.clear();
            assert!(self.output.read_line(&mut line).expect("the engine answers") > 0, "the engine ended after: {question}");
            assert!(!line.starts_with("info string error"), "{line} after: {question}");
            if let Some(rest) = line.strip_prefix(answer) {
                return rest.trim().to_string();
            }
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = writeln!(self.input, "quit");
        let _ = self.child.wait();
    }
}

struct Start {
    position: Position,
    /// The material, that of the engine first, and whether it is won for the engine.
    material: String,
    won: bool,
}

/// Plays to the end; without a player both sides are perfect. The plies, and whether the side that should win did.
fn play(ends: &Ends, start: &Start, mut player: Option<(&mut Player, u64)>) -> (i64, bool) {
    let p = start.position;
    let (mut history, mut line) = (vec![p], String::new());
    if let Some((player, _)) = &mut player {
        player.ask("ucinewgame\nisready", "readyok");
    }
    let result = loop {
        if let Some(result) = shashki::game::result(&history) {
            break result;
        }
        let at = *history.last().unwrap();
        let m = match &mut player {
            Some((player, nodes)) if at.side == p.side => {
                let text = player.ask(&format!("position fen {p} moves{line}\ngo nodes {nodes}"), "bestmove ");
                at.parse_move(&text).unwrap_or_else(|e| panic!("{e} in {at}"))
            }
            _ => ends.best(&at),
        };
        line = format!("{line} {}", at.move_text(m));
        history.push(at.make(m));
    };
    let winner = if start.won == (p.side == Color::White) { "White wins" } else { "Black wins" };
    if std::env::var_os("ENDINGS_GAMES").is_some() && player.is_some() {
        eprintln!("{p} {} {result} {} of {}:{line}", start.material, history.len() - 1, ends.plies(&p));
    }
    (history.len() as i64 - 1, result == winner)
}

fn material(b: &Board) -> String {
    let side = |own: u32| "K".repeat((own & b.kings).count_ones() as usize) + &"M".repeat((own & !b.kings).count_ones() as usize);
    format!("{}-{}", side(b.white), side(b.black))
}

/// Whether an exam can start from `b`: a quiet board with White, the engine, to move, and the end at least so far away.
fn suits(ends: &Ends, b: Board, least: u8) -> Option<bool> {
    let p = Position { board: b, side: Color::White, quiet_plies: 0 };
    let v = ends.plies(&p);
    (v != OPEN && v >= least && !p.legal_moves()[0].is_capture()).then_some(v % 2 == 1)
}

/// The start from `board`, every other one as Black, unless the rules make a draw of it: some wins take too long.
fn start(ends: &Ends, board: Board, material: &str, won: bool, as_black: bool) -> Option<Start> {
    let position = Position { board, side: Color::White, quiet_plies: 0 };
    let position = if as_black { Position { board: board.flipped(), side: Color::Black, ..position } } else { position };
    let start = Start { position, material: material.to_string(), won };
    let (plies, decided) = play(ends, &start, None);
    if decided {
        assert_eq!(plies, ends.plies(&position) as i64, "{position}: perfect play takes as long as it should");
    }
    decided.then_some(start)
}

/// The same number of starts for each material that has long endings.
fn starts(ends: &Ends, most: u32, role: &str, count: usize, least: u8, seed: u64) -> Vec<Start> {
    let mut all: BTreeMap<(bool, String), Vec<Board>> = BTreeMap::new();
    boards(most, |b| {
        if let Some(won) = suits(ends, b, least)
            && (role.is_empty() || (role == "won") == won)
        {
            all.entry((won, material(&b))).or_default().push(b);
        }
    });
    let (mut rng, mut chosen) = (Rng(seed), Vec::new());
    for ((won, material), mut boards) in all {
        let mut found = 0;
        while found < count && !boards.is_empty() {
            let board = boards.swap_remove(rng.below(boards.len()));
            if let Some(start) = start(ends, board, &material, won, found % 2 == 1) {
                chosen.push(start);
                found += 1;
            }
        }
    }
    chosen
}

/// The same for the materials named in `only`, by lot and not from a list of all boards, which takes 20 seconds with five
/// pieces. Every board that suits is as likely as any other. A material with hardly any gives fewer starts.
fn drawn_starts(ends: &Ends, only: &str, won: bool, count: usize, least: u8, seed: u64) -> Vec<Start> {
    let mut chosen = Vec::new();
    for name in only.split(',') {
        // Its own numbers for each material, so that the starts do not depend on what else is asked for.
        let mut rng = Rng(name.bytes().fold(seed, |n, b| n.wrapping_mul(1_000_003) ^ b as u64));
        let (mut found, mut used) = (0, std::collections::BTreeSet::new());
        for _ in 0..3_000_000 {
            if found == count {
                break;
            }
            let (mut b, mut white) = (Board { white: 0, black: 0, kings: 0 }, true);
            for kind in name.chars() {
                if kind == '-' {
                    white = false;
                    continue;
                }
                // The next piece stands on one of the squares left.
                let mut free = !b.occupied();
                (0..rng.below(free.count_ones() as usize)).for_each(|_| free &= free - 1);
                let square = free & free.wrapping_neg();
                *(if white { &mut b.white } else { &mut b.black }) |= square;
                b.kings |= if kind == 'K' { square } else { 0 };
            }
            if b.is_valid()
                && suits(ends, b, least) == Some(won)
                && used.insert((b.white, b.black, b.kings))
                && let Some(start) = start(ends, b, name, won, found % 2 == 1)
            {
                chosen.push(start);
                found += 1;
            }
        }
    }
    chosen
}

/// How many standard errors a difference has to be, and how many the margins show (95%).
const CLEAR: f64 = 2.6;
const MARGIN: f64 = 1.96;

/// The mean and its standard error.
fn mean(values: impl Iterator<Item = i64> + Clone) -> (f64, f64) {
    let n = values.clone().count().max(2) as f64;
    let mean = values.clone().sum::<i64>() as f64 / n;
    let spread = values.map(|v| (v as f64 - mean).powi(2)).sum::<f64>() / (n - 1.0);
    (mean, (spread / n).sqrt())
}

fn main() {
    let (mut dir, mut engines, mut options, mut positions, mut nodes, mut least, mut seed, mut threads) =
        (String::new(), Vec::new(), Vec::new(), 100usize, 25_000u64, 15u8, 1u64, 4usize);
    let (mut most, mut cache, mut only, mut role) = (MAX, String::new(), String::new(), String::new());
    let mut pairs = false;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let v = args.next().unwrap_or_default();
        match flag.as_str() {
            "--tables" => dir = v,
            "--engine" => engines.push(v),
            "--option" => options.push(v),
            "--positions" => positions = v.parse().unwrap(),
            "--nodes" => nodes = v.parse().unwrap(),
            "--min-plies" => least = v.parse().unwrap(),
            "--seed" => seed = v.parse().unwrap(),
            "--threads" => threads = v.parse::<usize>().unwrap().max(1),
            "--pieces" => most = v.parse().unwrap(),
            "--cache" => cache = v,
            "--material" => only = v,
            "--role" => role = v,
            "--pairs" => pairs = v == "yes",
            _ => panic!("unknown flag {flag}"),
        }
    }
    assert!(["", "won", "lost"].contains(&role.as_str()), "--role won or lost");
    assert!((1..=2).contains(&engines.len()), "one engine, or two to compare");
    let clock = std::time::Instant::now();
    let tables = Arc::new(Tables::open(&dir).expect("tables"));
    assert!(tables.max_pieces() >= most, "tables of {most} pieces are needed");
    let ends = Ends::open(&tables, most, &cache, threads);
    let starts = if only.is_empty() {
        starts(&ends, most, &role, positions, least, seed)
    } else {
        let roles = [true, false].into_iter().filter(|&won| role.is_empty() || (role == "won") == won);
        roles.flat_map(|won| drawn_starts(&ends, &only, won, positions, least, seed)).collect()
    };
    eprintln!("{} starts after {:.1} s", starts.len(), clock.elapsed().as_secs_f64());

    // For each start what the engines paid, and whether they won.
    let next = AtomicUsize::new(0);
    let games = Mutex::new(vec![Vec::new(); starts.len()]);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let mut players: Vec<Player> = engines.iter().map(|e| Player::start(e, &options)).collect();
                loop {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(start) = starts.get(i) else { break };
                    let perfect = ends.plies(&start.position) as i64;
                    let paid = players.iter_mut().map(|player| {
                        let (plies, decided) = play(&ends, start, Some((player, nodes)));
                        match (start.won, decided) {
                            (true, true) => (plies - perfect, true),
                            (true, false) => (GIVEN_AWAY, false),
                            // A draw by the rules is as good as the longest delay.
                            (false, decided) => (if decided { perfect - plies } else { 0 }, decided),
                        }
                    });
                    let paid: Vec<_> = paid.collect();
                    games.lock().unwrap()[i] = paid;
                }
            });
        }
    });
    let games = games.into_inner().unwrap();
    if pairs {
        for (start, paid) in starts.iter().zip(&games) {
            let each: Vec<_> = paid.iter().map(|(cost, decided)| format!("{cost} {}", *decided as u8)).collect();
            println!("pair {} {}", start.material, each.join(" "));
        }
    }

    let mut worse = false;
    for won in [true, false].into_iter().filter(|&won| starts.iter().any(|start| start.won == won)) {
        println!(
            "\n{}",
            if won {
                "Won endings: half-moves too many, and wins given away"
            } else {
                "Lost endings: half-moves given up, and draws by the rules"
            }
        );
        let mut of: BTreeMap<&str, Vec<&Vec<(i64, bool)>>> = BTreeMap::new();
        for (start, paid) in starts.iter().zip(&games).filter(|(start, _)| start.won == won) {
            of.entry(&start.material).or_default().push(paid);
            of.entry("all").or_default().push(paid);
        }
        for (material, games) in &of {
            print!("{material:7} {:4} games", games.len());
            for i in 0..engines.len() {
                let (paid, error) = mean(games.iter().map(|g| g[i].0));
                print!("  | {paid:6.2} ± {:4.2}  {:3}", MARGIN * error, games.iter().filter(|g| !g[i].1).count());
            }
            println!();
        }
        if engines.len() == 2 {
            let (more, error) = mean(of["all"].iter().map(|g| g[1].0 - g[0].0));
            let same = of["all"].iter().all(|g| g[0] == g[1]);
            let word = if same {
                "same"
            } else if more > CLEAR * error {
                "worse"
            } else if more < -CLEAR * error {
                "better"
            } else {
                "level"
            };
            worse |= word == "worse";
            println!("{}: {word}, {more:+.2} ± {:.2} half-moves a game", if won { "won" } else { "lost" }, MARGIN * error);
        }
    }
    println!(
        "\nresult: {} nodes={nodes} seed={seed} seconds={:.1}",
        if worse { "worse" } else { "fine" },
        clock.elapsed().as_secs_f64()
    );
    std::process::exit(worse as i32);
}
