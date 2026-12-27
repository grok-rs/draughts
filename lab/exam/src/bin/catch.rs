//! Three white kings against a black king and a black man on given squares: how many moves the catch of the king
//! takes, by the tables, offline. Every quiet position is played out: White takes the quickest win the tables know
//! (they count the 15-move clock), Black the longest defence, until Black has no king left or no move.
//!
//! ```text
//!     catch --tables DIR --men a3,a5,a7 [--threads N]
//!     catch --tables DIR --line FEN       the tables' line from one position, as moves
//! ```
use shashki::egdb::Outcome;
use shashki::{Board, Color, Position, Tables};
use std::collections::BTreeMap;

fn main() {
    let mut a = std::env::args().skip(1);
    let (mut dir, mut men, mut threads, mut one) = (String::new(), "a3,a5,a7".to_string(), 8usize, None);
    while let Some(flag) = a.next() {
        let v = a.next().unwrap_or_default();
        match flag.as_str() {
            "--tables" => dir = v,
            "--men" => men = v,
            "--threads" => threads = v.parse::<usize>().unwrap().clamp(1, 16),
            "--line" => one = Some(v),
            _ => panic!("unknown {flag}"),
        }
    }
    let tables = Tables::open(&dir).expect("tables");
    if let Some(fen) = one {
        let start: Position = fen.parse().expect("FEN");
        let (line, _) = play(start, &tables);
        let text: Vec<String> = line
            .windows(2)
            .map(|w| w[0].move_text(w[0].legal_moves().into_iter().find(|&m| w[0].make(m) == w[1]).unwrap()))
            .collect();
        println!("{}", text.join(" "));
        return;
    }
    let names: Vec<String> = (0..8u8)
        .flat_map(|rank| {
            (0..8u8).filter(move |file| (file + rank) % 2 == 0).map(move |file| format!("{}{}", (b'a' + file) as char, rank + 1))
        })
        .collect();
    let bit = |name: &str| -> u32 {
        let other = if name == "h8" { "a1" } else { "h8" };
        let p: Position = format!("W:WK{name}:BK{other}").parse().unwrap();
        p.board.white
    };
    let bits: Vec<(String, u32)> = names.iter().map(|n| (n.clone(), bit(n))).collect();
    for man in men.split(',') {
        let man_bit = bit(man);
        for side in [Color::White, Color::Black] {
            let mut starts = Vec::new();
            for (i, a) in bits.iter().enumerate() {
                for (j, b) in bits.iter().enumerate().skip(i + 1) {
                    for c in bits.iter().skip(j + 1) {
                        for k in &bits {
                            let white = a.1 | b.1 | c.1;
                            if white.count_ones() != 3 || (white | man_bit) & k.1 != 0 || white & man_bit != 0 {
                                continue;
                            }
                            let board = Board { white, black: k.1 | man_bit, kings: white | k.1 };
                            let p = Position { board, side, quiet_plies: 0 };
                            let moves = p.legal_moves();
                            if !moves.is_empty() && !moves.iter().any(|m| m.is_capture()) {
                                starts.push(p);
                            }
                        }
                    }
                }
            }
            let next = std::sync::atomic::AtomicUsize::new(0);
            let found = std::sync::Mutex::new(Vec::new());
            std::thread::scope(|s| {
                for _ in 0..threads {
                    s.spawn(|| {
                        let mut mine = Vec::new();
                        while let Some(&p) = starts.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                            mine.push((p, judge(p, &tables)));
                        }
                        found.lock().unwrap().extend(mine);
                    });
                }
            });
            report(man, side, found.into_inner().unwrap(), &tables);
        }
    }
}

/// What the tables say of a start, and for a win the moves of White until Black's king is taken.
#[derive(Clone, Copy)]
enum Verdict {
    Won { moves: usize, sacrifice: bool },
    Drawn,
    Lost,
}

fn judge(start: Position, tables: &Tables) -> Verdict {
    let white_wins = match tables.outcome(&start) {
        Some(Outcome::Win(_)) => start.side == Color::White,
        Some(Outcome::Loss(_)) => start.side == Color::Black,
        _ => return Verdict::Drawn,
    };
    if !white_wins {
        return Verdict::Lost;
    }
    let (line, sacrifice) = play(start, tables);
    let moves = line.iter().filter(|p| p.side == Color::White).count();
    Verdict::Won { moves, sacrifice }
}

/// The line until Black has no king, and whether its first capture was Black's (a king given to catch the king).
fn play(start: Position, tables: &Tables) -> (Vec<Position>, bool) {
    let (mut p, mut line, mut first) = (start, Vec::new(), None);
    // Black without a move has lost as surely as without a king.
    while p.board.black & p.board.kings != 0 && line.len() < 200 && !p.legal_moves().is_empty() {
        let m = if p.side == Color::White { attack(&p, tables) } else { defend(&p, tables) };
        if m.is_capture() && first.is_none() {
            first = Some(p.side == Color::Black);
        }
        line.push(p);
        p = p.make(m);
    }
    // The last position too, Black to move with no king: it counts no move of White.
    line.push(p);
    (line, first.unwrap_or(false))
}

/// White: the quickest win.
fn attack(p: &Position, tables: &Tables) -> shashki::Move {
    let rank = |q: &Position| match tables.outcome(q) {
        _ if q.board.black & q.board.kings == 0 => 0,
        Some(Outcome::Loss(t)) => t as i64,
        _ if q.legal_moves().is_empty() => 0,
        Some(Outcome::Draw) | None => 5000,
        Some(Outcome::Win(t)) => 10000 - t as i64,
    };
    p.legal_moves().into_iter().min_by_key(|&m| (rank(&p.make(m)), p.move_text(m))).unwrap()
}

/// Black: a draw if there is one, else the longest loss; keep the king while it can be kept.
fn defend(p: &Position, tables: &Tables) -> shashki::Move {
    let rank = |q: &Position| match tables.outcome(q) {
        Some(Outcome::Loss(t)) => 2000 - t as i64,
        Some(Outcome::Draw) | None => 1000,
        Some(Outcome::Win(t)) => t as i64,
    };
    p.legal_moves().into_iter().min_by_key(|&m| (-rank(&p.make(m)), p.move_text(m))).unwrap()
}

fn report(man: &str, side: Color, found: Vec<(Position, Verdict)>, tables: &Tables) {
    let mut by_moves: BTreeMap<usize, usize> = BTreeMap::new();
    let (mut drawn, mut lost, mut sacrifices) = (0, 0, 0);
    let mut longest: Option<(usize, Position)> = None;
    for &(p, v) in &found {
        match v {
            Verdict::Won { moves, sacrifice } => {
                *by_moves.entry(moves).or_default() += 1;
                sacrifices += sacrifice as usize;
                if longest.is_none_or(|(m, q)| moves > m || (moves == m && p.to_string() < q.to_string())) {
                    longest = Some((moves, p));
                }
            }
            Verdict::Drawn => drawn += 1,
            Verdict::Lost => lost += 1,
        }
    }
    let won: usize = by_moves.values().sum();
    let total = found.len();
    let mut sorted: Vec<usize> = by_moves.iter().flat_map(|(&m, &n)| std::iter::repeat_n(m, n)).collect();
    sorted.sort_unstable();
    let at = |q: f64| sorted.get(((sorted.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0);
    let mean = sorted.iter().sum::<usize>() as f64 / won.max(1) as f64;
    println!(
        "man {man}, {} to move: {total} positions, won {won} ({:.1}%), drawn {drawn}, lost {lost}",
        if side == Color::White { "White" } else { "Black" },
        100.0 * won as f64 / total.max(1) as f64
    );
    println!(
        "    moves of White to take the king: mean {mean:.1}, median {}, 90% within {}, longest {}; by a king given up first: {:.0}%",
        at(0.5),
        at(0.9),
        at(1.0),
        100.0 * sacrifices as f64 / won.max(1) as f64
    );
    let histogram: Vec<String> = by_moves.iter().map(|(m, n)| format!("{m}:{n}")).collect();
    println!("    moves:positions {}", histogram.join(" "));
    if let Some((moves, p)) = longest {
        let (line, _) = play(p, tables);
        let text: Vec<String> = line
            .windows(2)
            .map(|w| w[0].move_text(w[0].legal_moves().into_iter().find(|&m| w[0].make(m) == w[1]).unwrap()))
            .collect();
        println!("    longest, {moves} moves: {p}  {}", text.join(" "));
    }
}
