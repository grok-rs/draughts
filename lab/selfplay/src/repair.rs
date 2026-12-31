//! `selfplay repair TABLES IN OUT`: gives stored games the result that the tables see where a game first has at most five
//! pieces. Boards, scores and order stay. Positions from searches have no result and stay as they are.
use crate::sample::Sample;
use shashki::board::White;
use shashki::egdb::Outcome;
use shashki::movegen::has_capture;
use shashki::{Board, Color, Position, Tables};
use std::error::Error;

const PIECES: u32 = 5;

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let [tables, from, to] = args else { return Err("usage: selfplay repair TABLES IN OUT".into()) };
    let (tables, bytes) = (Tables::open(tables)?, std::fs::read(from)?);
    let mut all: Vec<Sample> = bytes.as_chunks().0.iter().map(Sample::from_bytes).collect();
    let (mut games, mut changed, mut unclear) = (0, 0, 0);
    // A game: its own records, then those of its searches.
    for part in all.chunk_by_mut(|a, b| !a.visited || b.visited) {
        let own = part.partition_point(|s| !s.visited);
        games += 1;
        match game(&mut part[..own], |b| {
            Some(match tables.outcome(&start(b))? {
                Outcome::Win(_) => 1,
                Outcome::Draw => 0,
                Outcome::Loss(_) => -1,
            })
        }) {
            Some(true) => changed += 1,
            Some(false) => {}
            None => unclear += 1,
        }
    }
    std::fs::write(to, all.iter().flat_map(|s| s.to_bytes()).collect::<Vec<u8>>())?;
    println!("{changed} of {games} games have another result, {unclear} with a wrong one were left alone");
    Ok(())
}

fn start(board: Board) -> Position {
    Position { board, side: Color::White, quiet_plies: 0 }
}

/// Whether the results changed. `None`: they should have, but it was not clear who was to move where.
fn game(own: &mut [Sample], truth: impl Fn(Board) -> Option<i8>) -> Option<bool> {
    let Some(end) = own.iter().position(|s| s.board.piece_count() <= PIECES) else { return Some(false) };
    let Some(result) = truth(own[end].board).filter(|&r| r != own[end].result) else { return Some(false) };
    // For the side to move in the first record, and so on for the others.
    let mut results = vec![1];
    for pair in own.windows(2) {
        let sign = results[results.len() - 1];
        results.push(if turned(start(pair[0].board), &pair[1].board, 8)? { -sign } else { sign });
    }
    let first = result * results[end];
    own.iter_mut().zip(results).for_each(|(s, sign)| s.result = first * sign);
    Some(true)
}

/// Whether the other side is to move in `next`, the following record. Only positions with captures lie between.
fn turned(p: Position, next: &Board, depth: u32) -> Option<bool> {
    p.legal_moves().into_iter().find_map(|m| {
        let q = p.make(m);
        let view = if q.side == Color::White { q.board } else { q.board.flipped() };
        if view == *next {
            return Some(q.side == Color::Black);
        }
        (depth > 0 && has_capture::<White>(&view)).then(|| turned(q, next, depth - 1)).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two men on each side: results alternate with the side to move.
    #[test]
    fn results_alternate_from_the_ending() {
        let mut p: Position = "W:Wa1,g1:Bb8,h8".parse().unwrap();
        let mut own = Vec::new();
        for _ in 0..5 {
            let view = |q: &Position| if q.side == Color::White { q.board } else { q.board.flipped() };
            own.push(Sample { board: view(&p), score: 7, result: 0, visited: false });
            let quiet = |q: &Position| !q.legal_moves().is_empty() && !has_capture::<White>(&view(q));
            p = p.legal_moves().into_iter().map(|m| p.make(m)).find(quiet).unwrap();
        }
        assert_eq!(game(&mut own, |_| Some(1)), Some(true));
        assert_eq!(own.iter().map(|s| s.result).collect::<Vec<_>>(), [1, -1, 1, -1, 1]);
        assert!(own.iter().all(|s| s.score == 7));
        assert_eq!(game(&mut own, |_| Some(1)), Some(false));
        own[3].board = Position::START.board;
        assert_eq!(game(&mut own, |_| Some(0)), None);
    }
}
