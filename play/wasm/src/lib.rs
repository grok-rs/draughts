//! Stateless single-threaded WebAssembly entry point for a private Node function.
//! Requests contain a FEN and zero or more legal moves, separated by newlines.
use shashki::{Engine, Limits, Network, Options, Position, game, score};
use std::cell::RefCell;

const NET: &[u8] = include_bytes!("../../../shashki/nets/web-champion.bin");
const SIZE: usize = 32768;
thread_local! {
    static INPUT: RefCell<[u8;SIZE]> = const { RefCell::new([0;SIZE]) };
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn input() -> *mut u8 {
    INPUT.with_borrow_mut(|buf| buf.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with_borrow(|s| s.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn run(len: usize, nodes: u32) -> usize {
    let result = INPUT.with_borrow(|buf| solve(std::str::from_utf8(buf.get(..len)?).ok()?, nodes));
    OUTPUT.with_borrow_mut(|out| {
        *out = result.unwrap_or_default();
        out.len()
    })
}

/// The size of the search for `p`. With few pieces a search is quick, and a won
/// ending has to be won. `lab/exam`, `men`, against a perfect defender, with the
/// network endnet-300-75: king and two men against king and man fail in 6 of 100
/// games at 100,000 nodes; three pieces against king and man in 2 of 175 at
/// 3,200,000. Small searches stay small, for they rate every move of a game.
fn enough(p: &Position, nodes: u32) -> u64 {
    let least = match p.board.occupied().count_ones() {
        _ if nodes < 100_000 => 0,
        ..=5 => 3_200_000,
        6..=7 => 1_600_000,
        _ => 0,
    };
    nodes.max(least) as u64
}

fn solve(request: &str, nodes: u32) -> Option<String> {
    let mut lines = request.lines();
    let start: Position = lines.next()?.parse().ok()?;
    let mut history = vec![start];
    let mut p = start;
    let mut moves = Vec::new();
    for line in lines {
        if moves.len() >= 512 || game::draw(&history).is_some() {
            return None;
        }
        let m = p.parse_move(line).ok()?;
        moves.push(m);
        p = p.make(m);
        history.push(p);
    }
    let result = game::result(&history).unwrap_or("*");
    if nodes == 0 {
        let legal = p
            .legal_moves()
            .into_iter()
            .map(|m| p.move_text(m))
            .collect::<Vec<_>>()
            .join(" ");
        return Some(format!("{p}\n{result}\n{legal}"));
    }
    if result != "*" || nodes > 500_000 {
        return None;
    }
    let mut engine = Engine::new(&Options {
        network: Some(Network::from_bytes(NET).ok()?.into()),
        threads: 1,
        hash_kb: 4096,
        tables: None,
        // Endgames by principle, such as Petrov's triangle, instead of tables.
        endgame: true,
        ..Options::default()
    })
    .ok()?;
    engine.set_position(start, &moves);
    let info = engine.go(&Limits::nodes(enough(&p, nodes)), |_| {});
    let kind = if score::is_decisive(info.score) {
        "win"
    } else if info.score.abs() >= shashki::eval::endgame::WON {
        "method"
    } else {
        "cp"
    };
    Some(format!(
        "{}\n{}\n{}\n{kind}",
        p.move_text(info.best()?),
        info.depth,
        info.score
    ))
}
