//! `shashki arena`, with the program itself on both sides.

use std::process::{Command, Output};

fn arena(random_plies: &str, workers: &str) -> Output {
    let shashki = env!("CARGO_BIN_EXE_shashki");
    Command::new(shashki)
        .args(["arena", "--engine", shashki, "--engine", shashki, "--option1", "Hash=1", "--option2", "Hash=1"])
        .args(["--games", "400", "--nodes", "1", "--random-plies", random_plies, "--concurrency", workers])
        .output()
        .unwrap()
}

/// With a fixed number of nodes the same opening is the same pair of games, and the margin would count it again.
#[test]
fn no_opening_comes_twice() {
    let match_of = |workers| {
        let text = String::from_utf8(arena("6", workers).stdout).unwrap();
        text[text.find("final:").expect(&text)..].lines().take(2).collect::<Vec<_>>().join("\n")
    };
    let one = match_of("1");
    assert!(one.ends_with("openings: 200 different in 200 pairs"), "{one}");
    // The seed alone decides which openings these are, so the games are the same, too.
    assert_eq!(one, match_of("3"));
}

#[test]
fn too_few_openings_are_noticed_before_the_first_game() {
    let output = arena("2", "2");
    assert!(!output.status.success() && output.stdout.is_empty(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("too few openings: 200 are needed"), "{output:?}");
}
