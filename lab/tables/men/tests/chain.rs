//! Small classes built on the published tables with two pieces, one on top of the other.

use men::ask::Search;
use men::pack;
use men::pass::{Cut, Known, Pair, Pass, Progress, index};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use stream::random::Random;
use stream::{Pos, Solved};

const TWO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../stream/tests/tables");

fn known(ours: Option<&Path>, plies: u8) -> Known {
    Known { below: Solved::open(TWO).unwrap(), ours: ours.map(|f| Solved::open(f).unwrap()), border: 2, plies }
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
