//! Exact values of positions, for the truth set of lab/tables/judge.py.

mod solve;

use std::error::Error;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use stream::{Solved, text};

const USAGE: &str = "\
usage: truth solve --tables DIR [--threads N] [--seconds S] < records > codes
Records of 16 bytes as in training data, White to move. One byte for each, in order: 0 nothing known, 1 lost, 2 drawn, 3 won,
4 draw or win, 5 loss or draw, 255 not a position, a capture on the board, or no move. With --seconds a search goes on for so
long where the tables have no exact value; without, they are asked alone.";

/// A search can go 300 moves deep.
const STACK: usize = 64 << 20;

fn code(low: u8, high: u8) -> u8 {
    match (low, high) {
        (0, 0) => 1,
        (1, 1) => 2,
        (2, 2) => 3,
        (1, 2) => 4,
        (0, 1) => 5,
        _ => 0,
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut dir, mut threads, mut seconds) = (None, 1usize, 0.0f64);
    if args.first().is_none_or(|a| a != "solve") {
        return Err(USAGE.into());
    }
    for pair in args[1..].chunks(2) {
        match pair {
            [flag, value] if flag == "--tables" => dir = Some(value),
            [flag, value] if flag == "--threads" => threads = value.parse()?,
            [flag, value] if flag == "--seconds" => seconds = value.parse()?,
            _ => return Err(USAGE.into()),
        }
    }
    let tables = Solved::open(dir.ok_or(USAGE)?)?;
    let mut bytes = Vec::new();
    std::io::stdin().lock().read_to_end(&mut bytes)?;
    let (records, rest) = bytes.as_chunks::<16>();
    if !rest.is_empty() {
        return Err("not a whole number of records".into());
    }
    let next = AtomicUsize::new(0);
    // Searches take turns with single positions, plain lookups with many.
    let size = if seconds > 0.0 { 1 } else { 4096 };
    let work = || {
        let (mut found, mut search) = (Vec::new(), None);
        loop {
            let at = next.fetch_add(size, Relaxed);
            let Some(part) = records.get(at..(at + size).min(records.len())).filter(|p| !p.is_empty()) else { return found };
            let mut codes = Vec::with_capacity(part.len());
            for record in part {
                let p = text::from_record(record);
                let (low, high) = if !p.is_valid() || p.own == 0 || p.enemy == 0 || p.has_capture() || !p.has_quiet() {
                    codes.push(255);
                    continue;
                } else if seconds > 0.0 {
                    search.get_or_insert_with(|| solve::Search::new(&tables)).solve(&p, seconds)
                } else {
                    tables.value(&p)
                };
                codes.push(code(low, high));
            }
            found.push((at, codes));
        }
    };
    let mut out = vec![0; records.len()];
    std::thread::scope(|scope| -> Result<(), Box<dyn Error>> {
        let build = || std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, work);
        let handles = (0..threads.max(1)).map(|_| build()).collect::<Result<Vec<_>, _>>()?;
        for handle in handles {
            for (at, codes) in handle.join().map_err(|_| "a thread panicked")? {
                out[at..at + codes.len()].copy_from_slice(&codes);
            }
        }
        Ok(())
    })?;
    Ok(std::io::stdout().lock().write_all(&out)?)
}
