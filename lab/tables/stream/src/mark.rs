//! Exact values for the rows of our own shards.

use crate::rules::Pos;
use crate::table::INTERVALS;
use crate::text::from_engine;
use crate::{Solved, Waiting};
use std::sync::Mutex;

/// One byte a row: 0 nothing, 1 lost, 2 drawn, 3 won, 4 "draw or win", 5 "loss or draw", by the number of the interval.
const CODE: [u8; 6] = [1, 5, 0, 2, 4, 3];
const PIECE: usize = 1 << 16;

/// The codes of all rows of a shard in planes, in the order of the rows. Only the first twelve planes are looked at.
pub fn mark(solved: &Solved, planes: &[u8], rows: usize, threads: usize) -> Vec<u8> {
    assert!(planes.len() >= 12 * rows);
    let mut codes = vec![0; rows];
    let work = Mutex::new(codes.chunks_mut(PIECE).enumerate());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                let mut boards = [(); 3].map(|_| vec![0u32; PIECE]);
                let mut waiting = Waiting::new();
                loop {
                    let next = work.lock().unwrap().next();
                    let Some((piece, codes)) = next else { return };
                    for (word, board) in boards.iter_mut().enumerate() {
                        let plane = |i: usize| &planes[(4 * word + i) * rows + piece * PIECE..][..codes.len()];
                        let (a, b, c, d) = (plane(0), plane(1), plane(2), plane(3));
                        for (i, to) in board[..codes.len()].iter_mut().enumerate() {
                            *to = u32::from_le_bytes([a[i], b[i], c[i], d[i]]);
                        }
                    }
                    for i in 0..codes.len() {
                        let [white, black, kings] = [0, 1, 2].map(|k| boards[k][i]);
                        // With more pieces there are only tables without kings.
                        if (white | black).count_ones() > 9 && kings != 0 {
                            continue;
                        }
                        let p = Pos { own: from_engine(white), enemy: from_engine(black), kings: from_engine(kings) };
                        if p.has_capture() || !p.has_quiet() || p.enemy == 0 {
                            let value = solved.value(&p);
                            codes[i] = CODE[INTERVALS.iter().position(|&v| v == value).unwrap()];
                        } else if let Some(place) = solved.place(&p) {
                            waiting.add(place, i, |i, value| codes[i] = CODE[value as usize]);
                        }
                    }
                    waiting.look(|i, value| codes[i] = CODE[value as usize]);
                }
            });
        }
    });
    codes
}
