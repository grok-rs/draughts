//! `selfplay evaluate`: what a network says about stored positions.
//!
//! The scorer of the lab uses this, so a network is always judged by its
//! quantised weights in the code that plays the games, never by the training
//! program's opinion of it.

use crate::sample::Sample;
use shashki::board::White;
use shashki::eval::Evaluator;
use shashki::eval::hce::Handcrafted;
use shashki::eval::nnue::{Network, Nnue};
use std::error::Error;

const USAGE: &str = "\
usage: selfplay evaluate --data FILE --out FILE [--network FILE]
Writes one little-endian i16 per record: the static evaluation for the side to
move. Without a network it is the hand-written one.";

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let (mut data, mut out, mut network) = (None, None, None);
    for pair in args.chunks(2) {
        let [flag, value] = pair else { return Err(USAGE.into()) };
        match flag.as_str() {
            "--data" => data = Some(value),
            "--out" => out = Some(value),
            "--network" => network = Some(value),
            _ => return Err(format!("unknown option: {flag}\n{USAGE}").into()),
        }
    }
    let (data, out) = (data.ok_or(USAGE)?, out.ok_or(USAGE)?);
    let bytes = std::fs::read(data).map_err(|e| format!("{data}: {e}"))?;
    let (records, rest) = bytes.as_chunks::<{ Sample::SIZE }>();
    if !rest.is_empty() {
        return Err(format!("{data}: not a whole number of records").into());
    }
    let values = match network {
        Some(path) => evaluate(Nnue::new(Network::load(path)?.into()), records),
        None => evaluate(Handcrafted, records),
    };
    std::fs::write(out, values).map_err(|e| format!("{out}: {e}").into())
}

fn evaluate(mut evaluator: impl Evaluator, records: &[[u8; Sample::SIZE]]) -> Vec<u8> {
    records
        .iter()
        .flat_map(|r| (evaluator.evaluate::<White>(&Sample::from_bytes(r).board, 0) as i16).to_le_bytes())
        .collect()
}
