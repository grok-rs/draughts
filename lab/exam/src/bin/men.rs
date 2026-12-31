//! Exam for won endings with men, up to five pieces: the engine (no tables)
//! converts against a defender that plays by the endgame tables. The tables
//! are only the examiner; the engine never sees them.
//!
//!     men --tables DIR [--material KM-K,KKM-KM,...] [--positions N] [--nodes N]
//!         [--network PATH|none] [--endgame on|off] [--seed S] [--threads T]
//!         [--champion FILE]   both networks of champion 6 and its settings, as it is released; the second is FILE-endings.bin
//!         [--min-plies P]   starts whose next capture or man move is P plies away at best
//!         [--starts FILE]   these starts instead, one FEN a line, reported as one material
//!
//! A material is White's pieces, a dash, Black's: K a king, M a man. White
//! starts, to move, in a quiet position that the tables call won. Reported:
//! won under the rules, the share of White's moves that kept the win, and
//! White moves to the end.
use shashki::egdb::Outcome;
use shashki::engine::{Engine, Limits, Options};
use shashki::{Board, Color, Network, Position, Tables};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// Rank of a square, 0 to 7, read off a FEN.
fn ranks() -> [u32; 32] {
    let mut r = [0; 32];
    for file in 0..8u8 {
        for rank in 0..8u8 {
            if (file + rank) % 2 == 0 {
                let name = format!("{}{}", (b'a' + file) as char, rank + 1);
                let p: Position = format!("W:WK{name}:BK{}", if name == "h8" { "a1" } else { "h8" }).parse().unwrap();
                r[p.board.white.trailing_zeros() as usize] = rank as u32;
            }
        }
    }
    r
}

fn place(rng: &mut Rng, used: &mut u32, rank: &[u32; 32], man_rows: Option<std::ops::Range<u32>>) -> u32 {
    loop {
        let s = rng.below(32);
        if *used >> s & 1 == 0 && man_rows.as_ref().is_none_or(|r| r.contains(&rank[s as usize])) {
            *used |= 1 << s;
            return 1 << s;
        }
    }
}

fn sample(rng: &mut Rng, material: &str, rank: &[u32; 32], tables: &Tables, least: u32) -> Option<Position> {
    let (w, b) = material.split_once('-').unwrap();
    for _ in 0..200_000 {
        let (mut used, mut board) = (0u32, Board { white: 0, black: 0, kings: 0 });
        for c in w.chars() {
            let bit = place(rng, &mut used, rank, (c == 'M').then_some(0..7));
            board.white |= bit;
            if c == 'K' {
                board.kings |= bit;
            }
        }
        for c in b.chars() {
            let bit = place(rng, &mut used, rank, (c == 'M').then_some(1..8));
            board.black |= bit;
            if c == 'K' {
                board.kings |= bit;
            }
        }
        let p = Position { board, side: Color::White, quiet_plies: 0 };
        let moves = p.legal_moves();
        if moves.is_empty() || moves.iter().any(|m| m.is_capture()) {
            continue;
        }
        if matches!(tables.outcome(&p), Some(Outcome::Win(t)) if t >= least) {
            return Some(p);
        }
    }
    None
}

/// The defender's choice: a draw if there is one, else the loss that lasts.
fn defend(p: &Position, tables: &Tables) -> shashki::Move {
    let rank = |q: &Position| match tables.outcome(q) {
        Some(Outcome::Loss(t)) => 2000 - t as i64, // the mover after us loses: worst for us
        Some(Outcome::Draw) => 1000,
        Some(Outcome::Win(t)) => t as i64, // the strong side wins in t: longer is better for us
        None => 1000,
    };
    p.legal_moves().into_iter().min_by_key(|&m| (-rank(&p.make(m)), p.move_text(m))).unwrap()
}

/// With MEN_PERFECT, White's choice by the tables: the quickest win. Checks that every start can be won by the rules.
fn attack(p: &Position, tables: &Tables) -> shashki::Move {
    let rank = |q: &Position| match tables.outcome(q) {
        Some(Outcome::Loss(t)) => t as i64,
        _ if q.legal_moves().is_empty() => 0,
        Some(Outcome::Draw) | None => 5000,
        Some(Outcome::Win(t)) => 10000 - t as i64,
    };
    p.legal_moves().into_iter().min_by_key(|&m| (rank(&p.make(m)), p.move_text(m))).unwrap()
}

struct Score {
    won: usize,
    kept: usize,
    moves: usize,
    strong_moves: usize,
}

fn play(start: Position, options: &Options, nodes: u64, tables: &Tables) -> (bool, usize, usize) {
    let mut engine = Engine::new(options).unwrap();
    let (mut history, mut moves) = (vec![start], Vec::new());
    let (mut kept, mut strong) = (0, 0);
    while shashki::game::result(&history).is_none() && moves.len() < 200 {
        let p = *history.last().unwrap();
        let m = if p.side == Color::White {
            engine.set_position(start, &moves);
            let m = if std::env::var_os("MEN_PERFECT").is_some() {
                attack(&p, tables)
            } else {
                engine.go(&Limits::nodes(nodes), |_| {}).best().unwrap()
            };
            strong += 1;
            // The win is kept if the position after it is lost for Black.
            let after = p.make(m);
            if after.legal_moves().is_empty() || matches!(tables.outcome(&after), Some(Outcome::Loss(_))) {
                kept += 1;
            }
            m
        } else {
            defend(&p, tables)
        };
        if std::env::var_os("MEN_TRACE").is_some() {
            eprintln!("{p} {} -> {:?}", p.move_text(m), tables.outcome(&p.make(m)));
        }
        history.push(p.make(m));
        moves.push(m);
    }
    let won = shashki::game::result(&history) == Some("White wins");
    if !won && std::env::var_os("MEN_FAILURES").is_some() {
        let line: Vec<String> = history.windows(2).zip(&moves).map(|(w, &m)| w[0].move_text(m)).collect();
        eprintln!(
            "failed {start}: {} {:?} | {}",
            shashki::game::result(&history).unwrap_or("cap"),
            tables.outcome(&start),
            line.join(" ")
        );
    }
    (won, kept, strong)
}

fn main() {
    let mut a = std::env::args().skip(1);
    let (mut dir, mut materials, mut positions, mut nodes, mut network, mut endgame, mut seed, mut threads, mut least) =
        (String::new(), "KM-K,KKM-K,KMM-K,KKM-KM,KMM-KM,KKK-KM".to_string(), 60, 25_000u64, None, true, 1u64, 4usize, 1u32);
    let (mut given, mut champion) = (None::<Vec<Position>>, None);
    while let Some(flag) = a.next() {
        let v = a.next().unwrap_or_default();
        match flag.as_str() {
            "--tables" => dir = v,
            "--material" => materials = v,
            "--positions" => positions = v.parse().unwrap(),
            "--nodes" => nodes = v.parse().unwrap(),
            "--network" => network = (v != "none").then(|| Arc::new(Network::load(&v).unwrap())),
            "--champion" => {
                let name = v.strip_suffix(".bin").expect("--champion FILE.bin");
                let load = |path: &str| Arc::new(Network::load(path).unwrap());
                champion = Some((load(&v), load(&format!("{name}-endings.bin"))));
            }
            "--endgame" => endgame = v == "on",
            "--seed" => seed = v.parse().unwrap(),
            "--min-plies" => least = v.parse().unwrap(),
            "--starts" => {
                let text = std::fs::read_to_string(&v).expect("starts");
                given = Some(text.split_whitespace().map(|f| f.parse().expect("FEN")).collect());
                materials = "given".to_string();
            }
            "--threads" => threads = v.parse::<usize>().unwrap().clamp(1, 4),
            _ => panic!("unknown flag {flag}"),
        }
    }
    let tables = Tables::open(&dir).expect("tables");
    let rank = ranks();
    let mut options = Options { threads: 1, hash_kb: 4096, tables: None, network, endgame, ..Options::default() };
    if let Some((network, endings)) = champion {
        options = options.champion6(network, endings);
        endgame = options.endgame;
    }
    let total = std::time::Instant::now();
    let mut all = Score { won: 0, kept: 0, moves: 0, strong_moves: 0 };
    let mut games = 0;
    for material in materials.split(',') {
        let mut rng = Rng(seed ^ material.bytes().fold(0, |h, c| h * 31 + c as u64));
        let starts: Vec<Position> = match &given {
            Some(list) => list.clone(),
            None => (0..positions).map_while(|_| sample(&mut rng, material, &rank, &tables, least)).collect(),
        };
        let next = AtomicUsize::new(0);
        let results = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    while let Some(&p) = starts.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let r = play(p, &options, nodes, &tables);
                        results.lock().unwrap().push(r);
                    }
                });
            }
        });
        let results = results.into_inner().unwrap();
        let won = results.iter().filter(|r| r.0).count();
        let kept: usize = results.iter().map(|r| r.1).sum();
        let strong: usize = results.iter().map(|r| r.2).sum();
        let won_moves: usize = results.iter().filter(|r| r.0).map(|r| r.2).sum();
        println!(
            "{material:8} won {won:3}/{} kept the win on {:5.1}% of moves, {:5.1} moves when won",
            results.len(),
            100.0 * kept as f64 / strong.max(1) as f64,
            won_moves as f64 / won.max(1) as f64
        );
        all.won += won;
        all.kept += kept;
        all.moves += won_moves;
        all.strong_moves += strong;
        games += results.len();
    }
    println!(
        "result: endgame={} nodes={nodes} games={games} won={} rate={:.3} kept={:.3} moves_won={:.2} seconds={:.1}",
        if endgame { "on" } else { "off" },
        all.won,
        all.won as f64 / games as f64,
        all.kept as f64 / all.strong_moves.max(1) as f64,
        all.moves as f64 / all.won.max(1) as f64,
        total.elapsed().as_secs_f64()
    );
}
