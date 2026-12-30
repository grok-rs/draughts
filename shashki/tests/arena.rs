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

/// Official openings, flying men and random moves in one match: each part of it has its share of all, and none twice.
#[test]
fn kinds_of_openings_are_mixed() {
    let shashki = env!("CARGO_BIN_EXE_shashki");
    let play = |skip: &str, workers: &str| {
        let output = Command::new(shashki)
            .args(["arena", "--engine", shashki, "--engine", shashki, "--option1", "Hash=1", "--option2", "Hash=1"])
            .args(["--nodes", "1", "--table", "../play/women.json"])
            .args(["--flying", "149", "--random", "298", "--games", "80", "--skip", skip, "--concurrency", workers])
            .output()
            .unwrap();
        (String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap())
    };
    let (text, errors) = play("200", "3");
    assert!(errors.is_empty() && !text.contains("FAULTS"), "{errors}{text}");
    let report: Vec<_> = text[text.find("final:").expect(&text)..].lines().take(5).collect();
    assert_eq!(report[1], "openings: 40 different in 40 pairs");
    for (line, share) in report[2..].iter().zip(["  table: 20 games", "  flying: 20 games", "  random: 40 games"]) {
        assert!(line.starts_with(share), "{line}");
    }
    assert!(play("200", "1").0.contains(&report.join("\n")));
    let (text, errors) = play("580", "2");
    assert!(text.is_empty() && errors.contains("too few openings: 620 are needed"), "{errors}{text}");
}
