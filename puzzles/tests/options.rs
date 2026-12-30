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
        (PUZZLES, "join new.jsonl nothing --floor 1 --ceiling 2 --threads 1 --tables here"),
        (PUZZLES, "rate nothing --network here"),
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
