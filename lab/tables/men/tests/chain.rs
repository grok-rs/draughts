//! Small classes built on the published tables with two pieces, one on top of the other.

use men::ask::Search;
use men::dense::Numbering;
use men::pack;
use men::parts::{Division, Part};
use men::pass::{Cut, Known, Pair, Pass, Progress, index};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use stream::class::Class;
use stream::random::Random;
use stream::{Memory, Pos, Solved};

const TWO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../stream/tests/tables");

fn known(ours: Option<&Path>, plies: u8) -> Known {
    Known { below: Solved::open(TWO).unwrap(), ours: ours.map(|f| Solved::open(f).unwrap()), border: 2, plies, stand: None }
}

/// Random positions with men only, a move and no capture.
fn some(own: u32, enemy: u32, count: usize) -> Vec<Pos> {
    let mut random = Random::new(3);
    let mut men = |count: u32| {
        let mut set = 0u32;
        while set.count_ones() < count {
            set |= 1 << random.below(28);
        }
        set
    };
    let any = std::iter::repeat_with(|| Pos { own: men(own), enemy: men(enemy).reverse_bits(), kings: 0 });
    any.filter(|p| p.own & p.enemy == 0 && !p.has_capture() && p.has_quiet()).take(count).collect()
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("men-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn files_built_on_files_say_what_a_search_finds() {
    let folder = folder("chain");
    for (own, enemy) in [(2, 1), (3, 1), (2, 2), (3, 2)] {
        let known_now = known((own + enemy > 3).then_some(&folder), 2);
        let pair = Pair::new(own, enemy);
        let mut progress = Progress::new(&pair);
        assert!(Pass { known: &known_now, pair: &pair, every: 1 }.run(&mut progress, 2, None));
        for table in &pair.tables {
            pack::write(&folder.join(format!("{}.eq2", table.numbers.class)), table, 2).unwrap();
        }
    }
    let (all, nothing) = (known(Some(&folder), 2), known(None, 2));
    let none = Pair { tables: vec![] };
    let pass = Pass { known: &all, pair: &none, every: 1 };
    let mut search = Search::new(&nothing, u64::MAX);
    let mut seen = [0; 6];
    for (own, enemy) in [(2, 1), (1, 2), (2, 2), (3, 2), (2, 3)] {
        for p in some(own, enemy, 300) {
            let value = all.ours.as_ref().unwrap().stored(&p);
            assert_eq!(value, pass.follows(&p), "{p:?}");
            assert_eq!(Some(value), search.value(&p), "{p:?}");
            seen[index(value) as usize] += 1;
        }
    }
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The same value without tables of ours, without memory and without any cut.
fn slow(p: &Pos, plies: u8, known: &Known) -> (u8, u8) {
    if p.own == 0 || p.enemy == 0 {
        return if p.own == 0 { (0, 0) } else { (2, 2) };
    }
    if p.pieces() <= known.border {
        return known.below.value(p);
    }
    let plies = if p.kings == 0 { known.plies } else { plies };
    let quiet = !p.has_capture();
    if quiet && p.kings != 0 && plies == 0 && p.has_quiet() {
        return (0, 2);
    }
    let left = if quiet && p.kings != 0 { plies.saturating_sub(1) } else { plies };
    p.successors()
        .iter()
        .map(|q| slow(q, left, known))
        .fold((0, 0), |best, (low, high)| (best.0.max(2 - high), best.1.max(2 - low)))
}

#[test]
fn cuts_change_no_value() {
    let known = known(None, 3);
    let pair = Pair::new(2, 1);
    let pass = Pass { known: &known, pair: &pair, every: 1 };
    assert!(pass.run(&mut Progress::new(&pair), 2, None));
    // Men that have come far, so that there is little to search.
    let near = |p: &Pos| p.own & 0xFFF == 0 && p.enemy & 0xFFF0_0000 == 0;
    let list: Vec<Pos> = some(2, 1, 4000).into_iter().filter(near).take(60).collect();
    assert!(list.len() == 60);
    for p in list {
        assert_eq!(pass.value(&p, 3, Cut::NONE), slow(&p, 3, &known), "{p:?}");
    }
}

#[test]
fn a_pass_that_was_stopped_goes_on() {
    let folder = folder("stop");
    let known = known(None, 1);
    let whole = Pair::new(2, 1);
    let mut progress = Progress::new(&whole);
    assert!(Pass { known: &known, pair: &whole, every: 1 }.run(&mut progress, 2, None));
    let path = folder.join("2v1.pass");
    let (mut levels, mut turns) = (0, 0);
    loop {
        let mut pair = Pair::new(2, 1);
        let mut now = if turns == 0 { Progress::new(&pair) } else { Progress::load(&known, &mut pair, &path).unwrap() };
        assert_eq!(now.levels, levels);
        let done = Pass { known: &known, pair: &pair, every: 1 }.run(&mut now, 2, Some(Instant::now()));
        (levels, turns) = (now.levels, turns + 1);
        if done {
            assert_eq!(now.tallies, progress.tallies);
            for (one, other) in pair.tables.iter().zip(&whole.tables) {
                assert!((0..one.numbers.count()).all(|i| one.get(i) == other.get(i)));
            }
            break;
        }
        now.save(&known, &pair, &path).unwrap();
    }
    assert!(turns > 5);
    assert!(Progress::load(&self::known(None, 2), &mut Pair::new(2, 1), &path).is_err(), "goes on with other plies");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Five men cannot all stand on one row, so the first and the last level of such a class have no positions, and no pace can be taken from them.
#[test]
fn levels_without_positions_do_not_disturb_the_time() {
    let folder = folder("empty");
    for own in 2..=5 {
        let (known, pair) = (known((own > 2).then_some(&folder), 1), Pair::new(own, 1));
        let day = Instant::now() + Duration::from_secs(86_400);
        assert!(Pass { known: &known, pair: &pair, every: 1 }.run(&mut Progress::new(&pair), 2, Some(day)));
        for table in &pair.tables {
            pack::write(&folder.join(format!("{}.eq2", table.numbers.class)), table, 1).unwrap();
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

fn class(own: u32, enemy: u32) -> Class {
    Class { w: own, x: 0, b: enemy, y: 0 }
}

/// Builds a class in one piece into a folder.
fn whole(own: u32, enemy: u32, known: &Known, folder: &Path) {
    let pair = Pair::new(own, enemy);
    assert!(Pass { known, pair: &pair, every: 1 }.run(&mut Progress::new(&pair), 2, None));
    for table in &pair.tables {
        pack::write(&folder.join(format!("{}.eq2", table.numbers.class)), table, 2).unwrap();
    }
}

/// Builds the next parts of a class, as many as are asked for, with what is in the folder.
fn parts(division: &Division, which: std::ops::Range<usize>, plies: u8, folder: &Path) {
    for part in which {
        let ours = Solved::open_some(&[folder.to_path_buf()], Memory::Shared, 1).ok();
        let known = Known { ours, ..known(None, plies) };
        division.ready(part, known.ours.as_ref()).unwrap();
        let work = Part { known: &known, division, part, every: 1 };
        assert!(work.run(2, Some(Instant::now()), 0.0).is_none(), "a part that was cut off is taken for a whole one");
        let done = work.run(2, None, 0.0).unwrap();
        assert_eq!(done.tables.iter().map(|t| t.numbers.count()).sum::<u64>(), division.sizes[part]);
        done.write(&known, division, part, folder, 2).unwrap();
    }
}

/// All positions of a class with a move and no capture have the same value in both folders.
fn same(own: u32, enemy: u32, one: &Solved, other: &Solved) {
    for class in [class(own, enemy), class(enemy, own)] {
        let (places, mut seen) = (class.parts(), [0; 6]);
        for p in (0..places[25]).map(|i| class.position(i, &places)).filter(|p| !p.has_capture() && p.has_quiet()) {
            let value = one.stored(&p);
            assert_eq!(value, other.stored(&p), "{p:?}");
            seen[index(value) as usize] += 1;
        }
        assert!(seen.iter().filter(|&&n| n > 0).count() > 2, "{class}: {seen:?}");
    }
}

/// Everything in parts, each class on the parts of the smaller ones, against everything in one piece.
#[test]
fn classes_in_parts_have_the_values_of_whole_ones() {
    let (one, other) = (folder("whole"), folder("parts"));
    for (own, enemy) in [(2, 1), (3, 1), (2, 2), (3, 2)] {
        whole(own, enemy, &known((own + enemy > 3).then_some(&one), 2), &one);
        let size = class(own, enemy).parts()[25];
        let division = Division::new(own, enemy, size / 6);
        assert!(division.len() > 5);
        assert_eq!(division.sizes.iter().sum::<u64>(), if own == enemy { size } else { 2 * size });
        assert!((0..division.len()).all(|i| division.needs(i).iter().all(|&n| n < i)));
        parts(&division, 0..division.len(), 2, &other);
        same(own, enemy, &Solved::open(&one).unwrap(), &Solved::open(&other).unwrap());
    }
    // The rows of our own and the check go through the same door as the other files.
    let all = known(Some(&other), 2);
    let none = Pair { tables: vec![] };
    let pass = Pass { known: &all, pair: &none, every: 1 };
    for p in some(3, 2, 300) {
        assert_eq!(all.ours.as_ref().unwrap().stored(&p), pass.follows(&p), "{p:?}");
    }
    std::fs::remove_dir_all(&one).unwrap();
    std::fs::remove_dir_all(&other).unwrap();
}

/// Runs the program itself.
fn men(words: &[&str], folder: &Path) -> (i32, String) {
    men_on(TWO, words, folder)
}

fn men_on(tables: &str, words: &[&str], folder: &Path) -> (i32, String) {
    let common = ["--tables", tables, "--men", folder.to_str().unwrap(), "--border", "2", "--threads", "2"];
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_men")).args(words).args(common).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
}

fn files(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let list = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap());
    let mut list: Vec<_> = list.map(|f| (f.file_name().into_string().unwrap(), std::fs::read(f.path()).unwrap())).collect();
    list.sort();
    list
}

#[test]
fn a_build_in_parts_goes_on_and_never_guesses() {
    let (one, other) = (folder("once"), folder("again"));
    let cut = ["--largest", "0.02"];
    let build =
        |parts: &str, more: &[&str], folder: &Path| men(&[&["build", "2v2", "--parts", parts], &cut[..], more].concat(), folder);
    // Without the smaller class it does not begin.
    let (status, text) = build("all", &[], &one);
    assert!(status == 1 && text.contains("2v2 needs the files of"), "{text}");
    for folder in [&one, &other] {
        let (status, text) = men(&[&["build", "2v1", "--parts", "all"], &cut[..]].concat(), folder);
        assert_eq!(status, 0, "{text}");
    }
    let (status, text) = build("all", &[], &one);
    assert_eq!(status, 0, "{text}");
    let count = files(&one).iter().filter(|(name, _)| name.starts_with("2m0k.2m0k.")).count();
    assert!(count > 5, "{count}");

    // No time, a part before its turn, other parts than those that are there, one after the other, and a file that was lost.
    assert_eq!(build("all", &["--hours", "0"], &other).0, 3);
    let (status, text) = build("3", &[], &other);
    assert!(status == 1 && text.contains("part 3 needs the files of the parts"), "{text}");
    assert_eq!(build("0-2", &[], &other).0, 0);
    let (status, text) = men(&["build", "2v2", "--parts", "3", "--largest", "0.03"], &other);
    assert!(status == 1 && text.contains("have --largest 0.02"), "{text}");
    let (status, text) = men(&["build", "2v2", "--parts", "3", "--largest", "0.02", "--plies", "1"], &other);
    assert!(status == 1 && text.contains("--plies 2"), "{text}");
    let (status, text) = men(&["check", "2v2"], &other);
    assert!(status == 1 && text.contains("parts are missing"), "{text}");
    assert!(Solved::open(&other).is_err(), "half a class is read as if it were whole");
    assert_eq!(men(&[&["check", "2v2", "--parts", "0-2", "--count", "20000"], &cut[..]].concat(), &other).0, 0);
    assert_eq!(build("all", &[], &other).0, 0);
    assert!(files(&one) == files(&other), "a build that went on made other files");
    std::fs::remove_file(other.join("2m0k.2m0k.001.eqm")).unwrap();
    assert!(Solved::open(&other).is_err());
    assert_eq!(men(&["rows"], &other).0, 1);
    assert_eq!(build("1", &[], &other).0, 0);
    assert!(files(&one) == files(&other));
    let (status, text) = men(&["check", "2v2", "--count", "20000"], &other);
    assert!(status == 0 && text.contains(" 0 do not follow"), "{text}");
    std::fs::remove_dir_all(&one).unwrap();
    std::fs::remove_dir_all(&other).unwrap();
}

/// Each of these gave a table that was right and knew less, and nothing said so.
#[test]
fn a_smaller_table_that_is_missing_is_an_error() {
    let (ours, published) = (folder("lost"), folder("published"));
    for class in ["2v1", "3v1", "2v2"] {
        assert_eq!(men(&["build", class], &ours).0, 0);
    }
    for name in ["2m0k.1m0k.eq2", "1m0k.2m0k.eq2"] {
        std::fs::remove_file(ours.join(name)).unwrap();
    }
    // Two captures from 3 against 2 lead there.
    let (status, text) = men(&["build", "3v2"], &ours);
    assert!(status == 1 && text.contains("3v2 needs the files of"), "{text}");

    for (name, bytes) in files(Path::new(TWO)).iter().filter(|(name, _)| name != "1m0k.0m1k.eq2") {
        std::fs::write(published.join(name), bytes).unwrap();
    }
    for more in [&[][..], &["--parts", "all", "--largest", "0.02"]] {
        let (status, text) = men_on(published.to_str().unwrap(), &[&["build", "2v1"], more].concat(), &ours);
        assert!(status == 1 && text.contains("published table 1m0k.0m1k is missing"), "{text}");
    }
    std::fs::remove_dir_all(&ours).unwrap();
    std::fs::remove_dir_all(&published).unwrap();
}

/// A lookup behind the end stops the program, but perhaps after hours, and a lookup before it does not.
#[test]
fn a_file_that_was_cut_off_is_found_before_the_work() {
    let folder = folder("cut");
    let build = |class: &str, parts: &str| men(&["build", class, "--parts", parts, "--largest", "0.02"], &folder);
    assert_eq!(build("2v1", "all").0, 0);
    assert_eq!(build("2v2", "0-2").0, 0);
    for name in ["2m0k.1m0k.000.eqm", "2m0k.2m0k.000.eqm"] {
        let (path, before) = (folder.join(name), files(&folder).len());
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() - 8]).unwrap();
        let (status, text) = build("2v2", "3");
        assert!(status == 1 && text.contains("the data have another length"), "{text}");
        assert_eq!(files(&folder).len(), before);
        std::fs::write(&path, bytes).unwrap();
    }
    assert_eq!(build("2v2", "3").0, 0);
    std::fs::remove_dir_all(&folder).unwrap();
}
