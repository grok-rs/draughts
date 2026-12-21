//! Composes combinations for Russian draughts.
//!
//! ```text
//! puzzles compose [--minutes 2] [--threads 4] [--seed 1] [--count 24] [--tables DIR] [--out FILE]
//!                 [--ideas "lock,Turkish strike"] [--pieces 0] [--shortest 4] [--longest 14] [--kings yes|no]
//! puzzles harden FILE... [--minutes 10] [--threads 4] [--pieces 14] [--network FILE] [--out FILE]
//! puzzles solve FEN [--tables DIR]
//! ```
//!
//! White moves and wins: every black piece is taken or locked, whatever Black answers. Each puzzle that is written has
//! exactly one winning move at each step of its solution, which is proved, and loses its solution if any piece is taken
//! off the board.

mod compose;
mod ideas;
mod random;
mod refute;
mod solve;
mod undo;

use compose::{Composer, Puzzle, alike};
use refute::{ATTEMPTS, Judge};
use shashki::{Board, Color, Engine, Limits, Network, Options, Position, Tables};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long one composer follows its own ideas.
const LIFE: Duration = Duration::from_secs(40);

struct Arguments(HashMap<String, String>, Vec<String>);

impl Arguments {
    fn read() -> Arguments {
        let (mut named, mut plain) = (HashMap::new(), Vec::new());
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.strip_prefix("--") {
                Some(name) => {
                    let value = args.next().unwrap_or_else(|| fail(&format!("--{name} needs a value")));
                    named.insert(name.to_string(), value);
                }
                None => plain.push(a),
            }
        }
        Arguments(named, plain)
    }
    fn number<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.0.get(name).map_or(default, |v| v.parse().unwrap_or_else(|_| fail(&format!("--{name}: not a number: {v}"))))
    }
}

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2)
}

fn white_to_move(b: &Board) -> Position {
    Position { board: *b, side: Color::White, quiet_plies: 0 }
}

/// The moves of the solution as text, White and Black in turn.
fn texts(p: &Puzzle) -> Vec<String> {
    let mut at = white_to_move(&p.board);
    let mut out = Vec::new();
    for m in p.line.iter().flat_map(|s| [Some(s.white), s.black]).flatten() {
        out.push(at.move_text(m));
        at = at.make(m);
    }
    out
}

/// How far the engine has to look, without tables, until it plays the first move and sees that it wins.
fn difficulty(p: &Puzzle, engine: &mut Engine) -> (i32, u32, u64) {
    engine.new_game();
    engine.set_position(white_to_move(&p.board), &[]);
    let (mut first_look, mut found): (Option<i32>, Option<(u32, u64)>) = (None, None);
    engine.go(&Limits::nodes(20_000_000), |info| {
        first_look.get_or_insert(info.score);
        let right = info.best() == Some(p.line[0].white) && info.score > 300;
        if !right {
            found = None;
        } else if found.is_none() {
            found = Some((info.depth, info.nodes));
        }
    });
    let (depth, nodes) = found.unwrap_or((0, 0));
    (first_look.unwrap_or(0), depth, nodes)
}

/// A puzzle as a line of JSON.
fn entry(p: &Puzzle, nodes: u64, depth: u32, first_look: i32, trails: usize, proof: usize) -> String {
    let names: Vec<String> = p.story.names().iter().map(|s| s.to_string()).collect();
    format!(
        "  {{\"fen\": \"{}\", \"moves\": {}, \"ideas\": {}, \"length\": {}, \"given\": {}, \"strike\": {}, \"locked\": {}, \
         \"score\": {:.1}, \"first_look\": {first_look}, \"depth\": {depth}, \"nodes\": {nodes}, \"trails\": {trails}, \
         \"proof\": {proof}}}",
        white_to_move(&p.board), json_list(&texts(p)), json_list(&names), p.line.len(), p.story.given, p.story.strike,
        p.story.locked, p.score,
    )
}

fn json_list(items: &[String]) -> String {
    format!("[{}]", items.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", "))
}

fn compose(a: &Arguments, tables: Option<Arc<Tables>>) {
    let minutes: f64 = a.number("minutes", 2.0);
    let threads: usize = a.number("threads", 4);
    let seed: u64 = a.number("seed", 1);
    let count: usize = a.number("count", 24);
    let out = a.0.get("out").cloned().unwrap_or_else(|| "puzzles.json".into());
    let end = Instant::now() + Duration::from_secs_f64(minutes * 60.0);

    let mut wanted = 0u16;
    for name in a.0.get("ideas").map_or("", |s| s).split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match ideas::ALL.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)) {
            Some((i, _)) => wanted |= 1 << *i as u16,
            None => fail(&format!("no idea `{name}`; there are: {}", ideas::ALL.map(|x| x.1).join(", "))),
        }
    }
    let order = compose::Order { ideas: wanted, pieces: a.number("pieces", 0), hard: false };
    let lifetime = LIFE.mul_f64(1.0 + order.pieces as f64 / 8.0);
    let (shortest, longest): (usize, usize) = (a.number("shortest", 4), a.number("longest", 14));
    let kings = a.0.get("kings").is_none_or(|k| k != "no");
    // What was asked for; polishing keeps it.
    let fits = |p: &Puzzle| {
        p.story.ideas & wanted == wanted
            && (shortest..=longest).contains(&p.line.len())
            && p.board.piece_count() >= order.pieces
            && (kings || p.board.kings == 0)
            && !p.line[0].white.is_capture()
            && solve::moves_of_white(&p.board).len() > 1
    };

    let all: Mutex<Vec<Puzzle>> = Mutex::default();
    let tried = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|scope| {
        for t in 0..threads as u64 {
            let (all, tables, tried, fits) = (&all, tables.clone(), &tried, &fits);
            scope.spawn(move || {
                // Every composer starts from nothing after a while, so that there are many families of puzzles.
                for life in 0.. {
                    let born = Instant::now();
                    if born >= end {
                        break;
                    }
                    let seed = seed.wrapping_mul(1_000_003) + (t << 32) + life;
                    let mut c = Composer::new(seed, Judge::new(tables.clone()), order);
                    while Instant::now() < end && born.elapsed() < lifetime {
                        let mut pool: Vec<(f64, Board)> = c.kinds.values().map(|p| (p.score, p.board)).collect();
                        pool.sort_by(|x, y| y.0.total_cmp(&x.0));
                        let pool: Vec<Board> = pool.into_iter().map(|x| x.1).collect();
                        for _ in 0..4_000 {
                            c.attempt(&pool);
                        }
                    }
                    let mut best: Vec<Puzzle> = c.kinds.into_values().filter(fits).collect();
                    best.sort_by(|x, y| y.score.total_cmp(&x.score));
                    best.truncate(200);
                    all.lock().unwrap().extend(best);
                    tried.fetch_add(c.tried, std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
    });

    let mut found: Vec<Puzzle> = all.into_inner().unwrap();
    found.sort_by(|x, y| y.score.total_cmp(&x.score));
    let tried = tried.into_inner();
    eprintln!("{tried} boards tried, {} candidates; now polishing and proving the best", found.len());

    let mut workers: Vec<Composer> =
        (0..threads.max(1)).map(|_| Composer::new(seed, Judge::new(tables.clone()), order)).collect();
    let mut engine = Engine::new(&Options { hash_kb: 32 << 10, ..Default::default() }).expect("memory");
    let (mut chosen, mut unproved): (Vec<Puzzle>, usize) = (Vec::new(), 0);
    let mut entries = Vec::new();
    let mut waiting = found.into_iter();
    let mut proved: std::collections::VecDeque<(Puzzle, usize)> = Default::default();
    while chosen.len() < count {
        let Some((p, positions)) = proved.pop_front() else {
            let mut batch: Vec<Puzzle> = Vec::new();
            for p in waiting.by_ref() {
                if !chosen.iter().chain(&batch).any(|q| alike(q, &p)) {
                    batch.push(p);
                    if batch.len() == workers.len() {
                        break;
                    }
                }
            }
            if batch.is_empty() {
                break;
            }
            let results: Vec<_> = std::thread::scope(|scope| {
                let jobs: Vec<_> = workers
                    .iter_mut()
                    .zip(batch)
                    .map(|(c, p)| {
                        scope.spawn(move || {
                            let p = c.polish(p);
                            let proof = c.prove(&p, ATTEMPTS.len());
                            (p, proof)
                        })
                    })
                    .collect();
                jobs.into_iter().map(|j| j.join().unwrap()).collect()
            });
            for (p, proof) in results {
                match proof {
                    Some(n) => proved.push_back((p, n)),
                    None => unproved += 1,
                }
            }
            continue;
        };
        if !fits(&p) || chosen.iter().any(|q| alike(q, &p)) {
            continue;
        }
        let (first_look, depth, nodes) = difficulty(&p, &mut engine);
        let trails = workers[0].false_trails(&p);
        let e = entry(&p, nodes, depth, first_look, trails, positions);
        let names = p.story.names();
        println!("{:>2}. {:.1}  {}  {}", chosen.len() + 1, p.score, white_to_move(&p.board), names.join(", "));
        println!("{}    {}\n", p.board.diagram(), texts(&p).join(" "));
        entries.push(e);
        chosen.push(p);
    }
    std::fs::write(&out, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap_or_else(|e| fail(&format!("{out}: {e}")));
    eprintln!("{} puzzles in {out}; {unproved} more had no proof within the limits and were left out", chosen.len());
}

/// Makes puzzles harder, starting from those in files.
fn harden(a: &Arguments, tables: Option<Arc<Tables>>) {
    let minutes: f64 = a.number("minutes", 10.0);
    let threads: usize = a.number("threads", 4);
    let seed: u64 = a.number("seed", 1);
    let count: usize = a.number("count", 5);
    let out = a.0.get("out").cloned().unwrap_or_else(|| "hardest.txt".into());
    let network = a.0.get("network").map(|f| {
        Arc::new(Network::load(f).unwrap_or_else(|e| fail(&format!("{f}: {e}"))))
    });
    let mut first = Vec::new();
    for file in &a.1[1..] {
        let text = std::fs::read_to_string(file).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
        // Positions begin with W:W wherever they stand in the file.
        for part in text.split("W:W").skip(1) {
            let end = part.find(|c: char| !c.is_ascii_alphanumeric() && !":,".contains(c)).unwrap_or(part.len());
            if let Ok(p) = format!("W:W{}", &part[..end]).parse::<Position>() {
                first.push(p.board);
            }
        }
    }
    let order = compose::Order { ideas: 0, pieces: a.number("pieces", 14), hard: true };
    let end = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
    let all: Mutex<Vec<Puzzle>> = Mutex::default();
    // The best of each thread, for the others.
    let shared: Mutex<Vec<Vec<Puzzle>>> = Mutex::new(vec![Vec::new(); threads]);
    std::thread::scope(|scope| {
        for t in 0..threads as u64 {
            let (all, shared, tables, network, first) = (&all, &shared, tables.clone(), network.clone(), &first);
            scope.spawn(move || {
                let judge = Judge::new(tables).with_solvers(network, 16 << 10);
                let mut c = Composer::new(seed.wrapping_mul(1_000_003) + (t << 32), judge, order);
                for b in first.iter().skip(t as usize).step_by(threads) {
                    if let Some(p) = c.puzzle(*b) {
                        c.keep(p);
                    }
                }
                let mut told = Instant::now();
                while Instant::now() < end {
                    let mut pool: Vec<&Puzzle> = c.kinds.values().collect();
                    pool.sort_by(|x, y| y.score.total_cmp(&x.score));
                    // Only the hardest have children.
                    pool.truncate(80);
                    if told.elapsed() > Duration::from_secs(45) {
                        c.settle(3);
                        told = Instant::now();
                        let mut pool: Vec<&Puzzle> = c.kinds.values().filter(|p| p.proved).collect();
                        pool.sort_by(|x, y| y.score.total_cmp(&x.score));
                        let best = pool.iter().take(20).map(|p| (*p).clone()).collect();
                        let mut shared = shared.lock().unwrap();
                        shared[t as usize] = best;
                        if t == 0 && let Some(p) = shared.iter().flatten().max_by(|x, y| x.score.total_cmp(&y.score)) {
                            eprintln!("{:.1} {} {} {} | tried {} kinds {}", p.score, p.effort.nodes, p.line.len(), white_to_move(&p.board), c.tried, c.kinds.len());
                        }
                        let others: Vec<Puzzle> = shared.iter().flatten().cloned().collect();
                        drop(shared);
                        for p in others {
                            c.keep(p);
                        }
                        continue;
                    }
                    let pool: Vec<Board> = pool.into_iter().map(|p| p.board).collect();
                    for _ in 0..500 {
                        if Instant::now() < end {
                            c.attempt(&pool);
                        }
                    }
                }
                c.settle(3);
                let mut best: Vec<Puzzle> =
                    c.kinds.into_values().filter(|p| p.board.piece_count() >= order.pieces).collect();
                best.sort_by(|x, y| y.score.total_cmp(&x.score));
                best.truncate(60);
                all.lock().unwrap().extend(best);
            });
        }
    });
    let mut found = all.into_inner().unwrap();
    found.sort_by(|x, y| y.score.total_cmp(&x.score));
    let waiting = Mutex::new(found.into_iter());
    // Polished, measured again and proved, the hardest first, until there are enough.
    let done: Mutex<Vec<(Puzzle, usize)>> = Mutex::default();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (waiting, done, tables, network) = (&waiting, &done, tables.clone(), network.clone());
            scope.spawn(move || {
                let mut c = Composer::new(seed, Judge::new(tables).with_solvers(network, 32 << 10), order);
                loop {
                    let Some(p) = waiting.lock().unwrap().next() else { break };
                    if done.lock().unwrap().iter().filter(|(q, _)| q.score > p.score).count() >= 4 * count {
                        break;
                    }
                    let Some(p) = c.puzzle(p.board).map(|p| c.polish(p)) else { continue };
                    c.judge.forget();
                    if p.board.piece_count() >= order.pieces
                        && !p.line[0].white.is_capture()
                        && let Some(n) = c.prove(&p, ATTEMPTS.len())
                    {
                        let p = c.measured(p);
                        done.lock().unwrap().push((p, n));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by(|x, y| y.0.score.total_cmp(&x.0.score));
    let mut chosen: Vec<(Puzzle, usize)> = Vec::new();
    for (p, n) in done {
        if chosen.len() < count && !chosen.iter().any(|(q, _)| q.board == p.board) {
            chosen.push((p, n));
        }
    }
    let mut text = String::new();
    for (p, n) in &chosen {
        let e = p.effort;
        writeln!(text, "{}", entry(p, e.nodes, e.depth, 0, 0, *n)).unwrap();
        println!("{:.1}  {} positions{}, depth {}, proof {n}", p.score, e.nodes, if e.found { "" } else { " and more" }, e.depth);
        println!("{}\n{}    {}\n", white_to_move(&p.board), p.board.diagram(), texts(p).join(" "));
    }
    std::fs::write(&out, text).unwrap_or_else(|e| fail(&format!("{out}: {e}")));
}

fn solve(a: &Arguments, tables: Option<Arc<Tables>>) {
    let fen = a.1.get(1).unwrap_or_else(|| fail("solve needs a position"));
    let position: Position = fen.parse().unwrap_or_else(|e| fail(&format!("{e}")));
    if position.side != Color::White {
        fail("White has to be the side to move");
    }
    let mut c = Composer::new(1, Judge::new(tables), Default::default());
    print!("{}", position.board.diagram());
    match c.puzzle(position.board) {
        None => println!("no single forced solution"),
        Some(p) => {
            println!("{}\n{}", texts(&p).join(" "), p.story.names().join(", "));
            match c.prove(&p, ATTEMPTS.len()) {
                Some(n) => println!("the only solution, proved with {n} positions"),
                None => println!("the only solution as far as the engine sees, not proved"),
            }
        }
    }
}

fn main() {
    let a = Arguments::read();
    let folder = a.0.get("tables").cloned().unwrap_or_else(|| "../shashki/db".into());
    let tables = Tables::open(&folder).map(Arc::new);
    if let Err(e) = &tables {
        eprintln!("without endgame tables ({e}); fewer puzzles can be proved");
    }
    match a.1.first().map(String::as_str) {
        Some("compose") => compose(&a, tables.ok()),
        Some("harden") => harden(&a, tables.ok()),
        Some("solve") => solve(&a, tables.ok()),
        _ => fail("usage: puzzles compose [--minutes 2] [--threads 4] [--count 24] [--out FILE] | puzzles solve FEN"),
    }
}

