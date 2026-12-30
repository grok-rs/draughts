//! What the programs say to options, before they do anything.

use std::process::Command;

const PUZZLES: &str = env!("CARGO_BIN_EXE_puzzles");
const PROVE: &str = env!("CARGO_BIN_EXE_prove");

/// Runs a program in an empty folder. Returns its status, what it says there, and the files that it leaves.
fn run(program: &str, words: &str) -> (Option<i32>, String, Vec<String>) {
    let name: String = words.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let folder = std::env::temp_dir().join(format!("options-{}-{name}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let output = Command::new(program).args(words.split(' ')).current_dir(&folder).output().unwrap();
    let files = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    std::fs::remove_dir_all(&folder).unwrap();
    (output.status.code(), String::from_utf8(output.stderr).unwrap(), files)
}

/// None of them begins, or leaves a file.
#[test]
fn what_cannot_be_meant_is_refused() {
    for (program, words, why) in [
        (PUZZLES, "fill --minutes 0 --thread 1", "fill has no option --thread,"),
        (PUZZLES, "fill --minutes 0 --count 3", "fill has no option --count"),
        (PUZZLES, "join new.jsonl part.jsonl --minutes 1", "join has no option --minutes"),
        (PUZZLES, "fill --minutes 0 -threads 1", "not `-threads`"),
        (PUZZLES, "fill --minutes -1", "--minutes -1"),
        (PUZZLES, "harden --minutes -1", "--minutes -1"),
        (PUZZLES, "fill --minutes 0 --threads 0", "--threads 0"),
        (PUZZLES, "harden --minutes 0 --threads 0", "--threads 0"),
        (PUZZLES, "fill --minutes 0 --seed one", "--seed"),
        (PUZZLES, "fill --minutes 0 --kings none", "--kings"),
        (PUZZLES, "fill --minutes 0 --network nothing.bin", "nothing.bin"),
        (PUZZLES, "harden nothing.jsonl --minutes 0", "nothing.jsonl"),
        (PUZZLES, "rate nothing.jsonl --network nothing.bin", "nothing.jsonl"),
        (PUZZLES, "check --network nothing.bin", "check needs a file"),
        (PUZZLES, "check nothing.jsonl --network nothing.bin", "nothing.jsonl"),
        (PUZZLES, "check /dev/null", "check needs --network"),
        (PUZZLES, "check /dev/null --out /dev/null", "would write over"),
        (PROVE, "positions.txt --tabels here", "no option --tabels"),
        (PROVE, "one.txt two.txt", "one file"),
        (PROVE, "positions.txt --threads 0", "--threads 0"),
    ] {
        let (status, text, files) = run(program, words);
        assert_eq!(status, Some(2), "{words}: {text}");
        assert!(text.contains(why), "{words}: {text}");
        assert!(files.is_empty(), "{words}: {files:?}");
    }
}

/// Every other option is taken: these end at a file that is missing, which is looked for after the options.
#[test]
fn what_a_command_knows_is_taken() {
    for (program, words) in [
        (
            PUZZLES,
            "fill --minutes 1 --threads 1 --seed 1 --out new.jsonl --floor 1 --hard 0.1 --quiet 0.9 --tables here --types lock \
             --shortest 3 --pieces 4 --kings no --network nothing",
        ),
        (PUZZLES, "join new.jsonl nothing --floor 1 --ceiling 2 --threads 1 --tables here --network here"),
        (PUZZLES, "rate nothing --network here --tables here"),
        (PUZZLES, "check nothing --network here --collection here --out good --most 1 --threads 1 --tables here"),
        (PUZZLES, "harden nothing --minutes 1 --threads 1 --seed 1 --pieces 4 --count 1 --tables here --out new.jsonl"),
        (PUZZLES, "harden --network nothing"),
        (PUZZLES, "solve W:Wc3:Bd4 --tables here --network nothing"),
        (PROVE, "nothing --ms 1 --threads 1 --network here --endings here --tables here --truth here"),
    ] {
        let (_, text, files) = run(program, words);
        assert!(!text.contains("no option") && files.is_empty(), "{words}: {text}");
    }
}

#[test]
fn a_new_collection_is_announced() {
    let (status, text, files) = run(PUZZLES, "join new.jsonl --threads 1");
    assert!(status == Some(0) && text.contains("a new collection begins"), "{text}");
    assert_eq!(files, ["new.jsonl"]);
}

/// A copy, a false rating, a wrong line and what is no line, by the program as a whole. The answer is the same with any
/// number of threads, and only what is good is written.
#[test]
fn check_tells_good_from_bad() {
    let (network, tables) = ("../shashki/nets/champion.bin", "../shashki/db");
    if !std::path::Path::new(network).exists() || !std::path::Path::new(tables).join("4.tbl").exists() {
        return eprintln!("skipped: no network or no tables");
    }
    let folder = std::env::temp_dir().join(format!("check-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let (file, good) = (folder.join("new.jsonl"), folder.join("good.jsonl"));
    let all: Vec<&str> = include_str!("../collection.jsonl").lines().collect();
    let easy = all[0].replace("\"rating\":1515", "\"rating\":9999");
    assert_ne!(easy, all[0]);
    let two = r#"{"fen":"W:Wc3,e3:Bd4","moves":["c3:e5"]}"#;
    let deep = "[".repeat(1_000_000);
    std::fs::write(&file, [all[52], all[52], "", &easy, two, &deep, "no"].join("\n")).unwrap();
    let check = |more: &[&str]| {
        let mut command = Command::new(PUZZLES);
        command.arg("check").arg(&file).args(["--network", network, "--tables", tables]).args(more);
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stdout).unwrap()
    };
    let text = check(&["--threads", "3", "--out", good.to_str().unwrap()]);
    assert_eq!(text, check(&["--threads", "1"]));
    let blocks: Vec<&str> = text.trim().split("\n\n").collect();
    let whys =
        ["new            yes", "no: the same as", "no: rating 1515", "no: 1.e3:c5 wins as well", "more than 4096", "no JSON"];
    assert_eq!(blocks.len(), whys.len(), "{text}");
    for (block, why) in blocks.iter().zip(whys) {
        assert!(block.contains(why), "{why}: {block}");
    }
    let written = std::fs::read_to_string(&good).unwrap();
    assert!(written.lines().count() == 1 && all[52].contains(&written[1..60]), "{written}");
    assert!(check(&["--collection", "collection.jsonl"]).contains("the same as 53"));
    // A king takes e5 on its way to others.
    let along = r#"{"fen":"W:Wb2,g3,b4,c5,a7:Ba3,e3,h4,e5,g5,b6,f6,c7","moves":["b2-c3", "b6:d4:b2", "a7-b8", "h4:f2", "b8:d6:f4:h6", "a3:c5", "h6:c1:a3:e7:h4:e1"]}"#;
    std::fs::write(&file, along).unwrap();
    assert!(check(&[]).contains("spare pieces   yes: W:Wb2,g3,b4,c5,a7:Ba3,e3,h4,g5,b6,f6,c7 has"));
    std::fs::remove_dir_all(&folder).unwrap();
}

/// From the hand of somebody into the collection, with the name. What was accepted before keeps the same puzzle away.
#[test]
fn an_offer_is_checked_and_joined() {
    let (network, tables) = ("../shashki/nets/champion.bin", "../shashki/db");
    if !std::path::Path::new(network).exists() || !std::path::Path::new(tables).join("4.tbl").exists() {
        return eprintln!("skipped: no network or no tables");
    }
    let folder = std::env::temp_dir().join(format!("offer-{}", std::process::id()));
    let offers = folder.join("offers");
    std::fs::create_dir_all(&offers).unwrap();
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    let all: Vec<&str> = include_str!("../collection.jsonl").lines().collect();
    let others: Vec<&str> = all.iter().enumerate().filter(|x| x.0 != 52).map(|x| *x.1).collect();
    std::fs::write(path("collection.jsonl"), others.join("\n") + "\n").unwrap();
    std::fs::write(path("new.jsonl"), all[52]).unwrap();
    std::fs::write(offers.join("README.md"), "no puzzle").unwrap();
    let run = |words: &[&str]| {
        let output = Command::new(PUZZLES).args(words).args(["--network", network, "--tables", tables]).output().unwrap();
        (output.status.code(), String::from_utf8(output.stdout).unwrap() + &String::from_utf8(output.stderr).unwrap())
    };
    let (new, whole, folder_of, first) = (path("new.jsonl"), path("collection.jsonl"), path("offers"), path("offers/a-1.jsonl"));
    let check = ["check", &new, "--collection", &whole, "--accepted", &folder_of];
    let (status, text) = run(&[&check[..], &["--by", "octo-cat", "--source", "program", "--out", &first]].concat());
    assert_eq!(status, Some(0), "{text}");
    let written = std::fs::read_to_string(&first).unwrap();
    assert!(written.contains(r#","by":"octo-cat","source":"program"}"#), "{written}");
    let (status, text) = run(&check);
    assert!(status == Some(1) && text.contains("new            no: the same as") && text.contains("a-1.jsonl:1"), "{text}");
    let (status, text) = run(&[&check[..], &["--by", "<b>"]].concat());
    assert!(status == Some(2) && text.contains("--by <b>"), "{text}");

    // A second time it is there already, and that is said.
    let join = ["join", &whole, &first];
    let (status, text) = run(&join);
    assert_eq!(status, Some(0), "{text}");
    let joined = std::fs::read_to_string(&whole).unwrap();
    assert!(joined.lines().count() == all.len() && joined.trim_end().ends_with(r#","by":"octo-cat"}"#), "{text}");
    let (status, text) = run(&join);
    assert!(status == Some(1) && text.contains("left out: ") && text.contains("a-1.jsonl:1: the same as"), "{text}");
    assert_eq!(std::fs::read_to_string(&whole).unwrap(), joined);
    // Of two people with the same puzzle one is named, and the other hears of it.
    std::fs::write(&whole, others.join("\n") + "\n").unwrap();
    std::fs::write(offers.join("b-1.jsonl"), &written).unwrap();
    let (status, text) = run(&["join", &whole, &first, &path("offers/b-1.jsonl")]);
    assert!(status == Some(1) && text.contains("1 of 2 are new") && text.contains("b-1.jsonl:1: the same as"), "{text}");
    std::fs::remove_dir_all(&folder).unwrap();
}
