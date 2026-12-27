//! How often is an ending won? Every position of a material, by the tables, offline: a check for an endgame
//! principle before the engine trusts it. Positions with a capture to make are left out, as the search plays those.
//!
//!     census --tables DIR --material KK-M[,KKK-M,...]
//!
//! For each material and side to move: positions, and how many are won, drawn and lost for White.
use shashki::board::{Black, White};
use shashki::egdb::Outcome;
use shashki::eval::endgame;
use shashki::{Board, Color, Position, Tables};

/// Whether a score for White says White wins.
fn s_won(score: i32) -> bool {
    score > 0
}

fn main() {
    let mut a = std::env::args().skip(1);
    let (mut dir, mut materials) = (String::new(), String::new());
    while let Some(flag) = a.next() {
        let v = a.next().unwrap_or_default();
        match flag.as_str() {
            "--tables" => dir = v,
            "--material" => materials = v,
            _ => panic!("unknown {flag}"),
        }
    }
    let tables = Tables::open(&dir).expect("tables");
    let rank = ranks();
    for material in materials.split(',') {
        let (w, b) = material.split_once('-').unwrap();
        let pieces: Vec<(bool, bool)> = w.chars().map(|c| (true, c == 'K')).chain(b.chars().map(|c| (false, c == 'K'))).collect();
        for side in [Color::White, Color::Black] {
            let mut counts = [0u64; 4]; // won, drawn, lost for White, unknown
            // The endgame principle against the tables: positions it scores as won, and how many of those are not.
            let (mut claimed, mut wrong) = (0u64, 0u64);
            let mut lost = Vec::new();
            // By the rows that Black's most advanced man has still to go: positions, and those won for White.
            let mut by_rows = [[0u64; 2]; 8];
            place(&pieces, &rank, 0, 0, Board { white: 0, black: 0, kings: 0 }, &mut |board| {
                let p = Position { board, side, quiet_plies: 0 };
                let moves = p.legal_moves();
                if moves.is_empty() || moves.iter().any(|m| m.is_capture()) {
                    return;
                }
                let white = |o: Outcome| match (o, side) {
                    (Outcome::Draw, _) => 1,
                    (Outcome::Win(_), Color::White) | (Outcome::Loss(_), Color::Black) => 0,
                    _ => 2,
                };
                let k = tables.outcome(&p).map_or(3, white);
                counts[k] += 1;
                let said = match side {
                    Color::White => endgame::principle::<White>(&board),
                    Color::Black => endgame::principle::<Black>(&board).map(|s| -s),
                };
                if said.is_some_and(|s| s.abs() >= endgame::WON) {
                    claimed += 1;
                    if (s_won(said.unwrap()) && k != 0) || (!s_won(said.unwrap()) && k != 2) {
                        wrong += 1;
                        if wrong <= 3 || std::env::var_os("CENSUS_WRONG").is_some() {
                            println!("    principle wrong: {p}");
                        }
                    }
                }
                let men = board.black & !board.kings;
                if men != 0 {
                    let rows = (0..32).filter(|s| men >> s & 1 == 1).map(|s| rank[s]).min().unwrap() as usize;
                    by_rows[rows][0] += 1;
                    by_rows[rows][1] += (k == 0) as u64;
                }
                if k != 0 && lost.len() < 6 {
                    lost.push(format!("{p}"));
                }
            });
            let total: u64 = counts.iter().sum();
            println!(
                "{material:8} {:5} to move: {total:7} positions, White wins {:7} ({:.2}%), draws {:6}, loses {:5}, unknown {}",
                if side == Color::White { "White" } else { "Black" },
                counts[0],
                100.0 * counts[0] as f64 / total.max(1) as f64,
                counts[1],
                counts[2],
                counts[3]
            );
            println!("    principle: {claimed} called decided, {wrong} of them not so by the tables");
            let rows: Vec<String> = (1..8)
                .filter(|&r| by_rows[r][0] > 0)
                .map(|r| format!("{r}: {:.1}%", 100.0 * by_rows[r][1] as f64 / by_rows[r][0] as f64))
                .collect();
            println!("    won, by rows to go of Black's leading man: {}", rows.join(", "));
            if std::env::var_os("CENSUS_EXAMPLES").is_some() {
                for fen in &lost {
                    println!("    not won: {fen}");
                }
            }
        }
    }
}

/// Rank of a square, 0 to 7, read off a FEN: the engine's numbering is not by rows.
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

/// Every placement of `pieces[i..]` on empty squares, men off their crowning row.
/// Pieces of one kind and colour are placed in rising order, so each position comes once.
fn place(pieces: &[(bool, bool)], rank: &[u32; 32], i: usize, least: u32, board: Board, visit: &mut impl FnMut(Board)) {
    let Some(&(white, king)) = pieces.get(i) else {
        return visit(board);
    };
    let same = i > 0 && pieces[i - 1] == (white, king);
    for square in if same { least } else { 0 }..32 {
        let bit = 1u32 << square;
        if (board.white | board.black) & bit != 0 {
            continue;
        }
        let crowning = if white { rank[square as usize] == 7 } else { rank[square as usize] == 0 };
        if !king && crowning {
            continue;
        }
        let mut next = board;
        if white {
            next.white |= bit
        } else {
            next.black |= bit
        }
        if king {
            next.kings |= bit;
        }
        place(pieces, rank, i + 1, square + 1, next, visit);
    }
}
