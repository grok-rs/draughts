//! Training data for the shashki engine.

mod evaluate;
mod generate;
mod sample;

use std::error::Error;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or_default();
    let result: Result<(), Box<dyn Error>> = match args.first().map(String::as_str) {
        Some("generate") => generate::run(rest),
        Some("evaluate") => evaluate::run(rest),
        _ => Err("usage: selfplay generate|evaluate [options]".into()),
    };
    if let Err(message) = result {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
