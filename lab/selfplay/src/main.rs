//! Training data for the shashki engine.

mod boards;
mod evaluate;
mod game;
mod generate;
mod repair;
mod rescore;
mod sample;
mod teacher;

use std::error::Error;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or_default();
    let result: Result<(), Box<dyn Error>> = match args.first().map(String::as_str) {
        Some("generate") => generate::run(rest),
        Some("evaluate") => evaluate::run(rest),
        Some("repair") => repair::run(rest),
        Some("rescore") => rescore::run(rest),
        Some("teacher") => teacher::run(rest),
        _ => Err("usage: selfplay generate|evaluate|repair|rescore|teacher [options]".into()),
    };
    if let Err(message) = result {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
