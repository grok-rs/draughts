//! Composes puzzles for Russian draughts, by type.
//!
//! ```text
//! puzzles fill [--minutes 2] [--threads 4] [--seed 1] [--out new.jsonl] [--floor 50] [--hard 0.2]
//!              [--quiet 0.5] [--network FILE] [--tables DIR] [--types "lock, quiet move + king given"] [--shortest 3] [--pieces 0]
//!              [--kings yes|no]
//! puzzles check FILE... --network FILE [--collection FILE] [--out good.jsonl] [--most 10000] [--threads 4] [--tables DIR]
//!               [--accepted FILE|FOLDER] [--by NAME] [--source program|person]
//! puzzles join COLLECTION PART... --network FILE [--floor 50] [--ceiling 500] [--threads 4] [--tables DIR]
//! puzzles rate FILE --network FILE [--tables DIR]
//! puzzles harden FILE... [--minutes 10] [--threads 4] [--pieces 14] [--count 5] [--network FILE] [--out hardest.jsonl]
//! puzzles solve FEN [MOVE...] [--network FILE] [--tables DIR]
//! ```
//!
//! White moves and wins: every black piece is taken or locked, whatever Black answers, or every move that Black has left
//! loses. Each puzzle that is written has exactly one winning move at each step of its solution, which is proved.

use puzzles::check::{Checker, WORK};
use puzzles::climb::BEHIND;
use puzzles::collection::{self, Collection, why_easy};
use puzzles::compose::{Composer, LONGEST, Order, Puzzle, STOPPED};
use puzzles::fill::Plan;
use puzzles::offer::{LINE, Offer, is_name, is_source};
use puzzles::rating::{DEEP, Rater, Seeker};
use puzzles::refute::{ATTEMPTS, Judge};
use puzzles::roots::Roots;
use puzzles::solve::{Solver, Step, replay};
use puzzles::types::{ALL, Types};
use puzzles::zugzwang::Look;
use puzzles::{position, quiet, texts};
use shashki::{Board, Color, Network, Position, Tables};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// A hard puzzle has a move that takes the engine more positions than this.
const SOON: u64 = 1_000;
/// What `solve` says of a line that wins, or was given, and has no proof.
const DOUBT: &str = "not proved to be the only solution";
/// Boards for each proof when `solve` chooses between two lines.
const QUICK: u64 = 100_000;

struct Arguments(HashMap<String, String>, Vec<String>);

impl Arguments {
    fn read() -> Arguments {
        let (mut named, mut plain) = (HashMap::new(), Vec::new());
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.strip_prefix("--") {
                Some(name) => {
                    let value = args.next().unwrap_or_else(|| fail(&format!("--{name} needs a value")));
                    named.insert(name.to_string(), value);
                }
                None => plain.push(a),
            }
        }
        Arguments(named, plain)
    }
    fn number<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.0.get(name).map_or(default, |v| v.parse().unwrap_or_else(|_| fail(&format!("--{name}: not a number: {v}"))))
    }
    fn threads(&self) -> usize {
        Some(self.number("threads", 4)).filter(|n| *n > 0).unwrap_or_else(|| fail("--threads 0 would do nothing"))
    }
    /// When the time is up that `--minutes` gives from now on.
    fn end(&self, default: f64) -> Instant {
        let minutes = self.number("minutes", default);
        let time = Duration::try_from_secs_f64(60.0 * minutes).ok();
        time.and_then(|t| Instant::now().checked_add(t))
            .unwrap_or_else(|| fail(&format!("--minutes {minutes} is no time to run")))
    }
    fn text(&self, name: &str, default: &str) -> String {
        self.0.get(name).cloned().unwrap_or_else(|| default.into())
    }
    fn tables(&self) -> Option<Arc<Tables>> {
        let tables = Tables::open(self.text("tables", "../shashki/db"));
        tables.map_err(|e| eprintln!("without endgame tables ({e}); fewer puzzles can be proved")).ok().map(Arc::new)
    }
    fn network(&self) -> Option<Arc<Network>> {
        self.0.get("network").map(|f| Arc::new(Network::load(f).unwrap_or_else(|e| fail(&format!("{f}: {e}")))))
    }
}

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2)
}

fn main() {
    let a = Arguments::read();
    // Each command with the options that it knows. With another one it does not begin: a run with a mistyped option would look
    // like the one that was wanted.
    let command = a.1.first().map_or("", String::as_str);
    let (run, known): (fn(&Arguments), _) = match command {
        "fill" => (fill, "minutes threads seed out floor hard quiet network tables types shortest pieces kings"),
        "check" => (check, "network collection accepted by source out most threads tables"),
        "join" => (join, "network floor ceiling threads tables"),
        "rate" => (rate, "network tables"),
        "harden" => (harden, "minutes threads seed pieces count network tables out"),
        "solve" => (solve, "network tables"),
        _ => fail(
            "usage: puzzles fill [--minutes 2] [--out FILE] | check FILE... | join COLLECTION PART... | rate FILE | harden FILE... | solve FEN",
        ),
    };
    if let Some(name) = a.0.keys().filter(|name| !known.split(' ').any(|k| k == *name)).min() {
        fail(&format!("{command} has no option --{name}, only --{}", known.replace(' ', ", --")));
    }
    run(&a);
}

/// What `fill` is asked for: with no names each type by itself.
fn goals(names: &str) -> Vec<Types> {
    if names.is_empty() {
        return ALL.iter().map(|x| Types::of(&[x.0])).collect();
    }
    let one = |name: &str| {
        Types::named(name.trim()).unwrap_or_else(|| {
            fail(&format!("no type `{}`; there are: {}", name.trim(), ALL.iter().map(|x| x.1).collect::<Vec<_>>().join(", ")))
        })
    };
    names.split(',').map(|goal| Types(goal.split('+').fold(0, |set, name| set | one(name).0))).collect()
}

fn fill(a: &Arguments) {
    if let Some(word) = a.1.get(1) {
        fail(&format!("fill takes only options, not `{word}`; its file comes after --out"));
    }
    let end = a.end(2.0);
    let names = a.text("types", "");
    let mut goals = goals(&names);
    // Quiet play has its share if everything is wanted, and takes all lives for what only it can make.
    let calm = goals.iter().filter(|g| g.0 & STOPPED.0 != 0).count();
    let mut quiet = a.number("quiet", if calm == goals.len() { 1.0 } else { 0.5 * calm.min(1) as f64 });
    // What was named is wanted in any strength.
    let mut hard = a.number("hard", if names.is_empty() { 0.2 } else { 0.0 });
    let tables = a.tables().filter(|t| t.max_pieces() >= 4);
    if tables.is_none() && (hard > 0.0 || quiet > 0.0 || calm > 0) {
        eprintln!("without tables of four pieces: no hard strikes, no quiet play, and no zugzwang");
        (hard, quiet) = (0.0, 0.0);
        goals.retain(|g| g.0 & STOPPED.0 == 0);
        if goals.is_empty() {
            fail("nothing is left to compose");
        }
    }
    let kings = match &*a.text("kings", "yes") {
        "yes" => true,
        "no" => false,
        other => fail(&format!("--kings is yes or no, not {other}")),
    };
    let order = Order { shortest: a.number("shortest", 3), pieces: a.number("pieces", 0), kings, ..Order::default() };
    let (threads, seed, floor) = (a.threads() as u64, a.number("seed", 1), a.number("floor", 50));
    let plan = Plan { end, threads, seed, order, goals, floor, hard, quiet, tables, network: a.network() };
    // Only now, because it makes the file.
    let out = a.text("out", "new.jsonl");
    let collection = Collection::open(&out).unwrap_or_else(|e| fail(&e));
    let roots = Roots::beside(&out).unwrap_or_else(|e| fail(&format!("{out}.roots: {e}")));
    let before = collection.puzzles;
    let shelf = puzzles::fill::fill(collection, roots, &plan);
    for (goal, lives) in plan.goals.iter().zip(&shelf.lives) {
        println!("{:>5}  {} ({lives})", shelf.collection.with(*goal), goal.names().collect::<Vec<_>>().join(" + "));
    }
    let (new, lives) = (shelf.collection.puzzles - before, shelf.lives.iter().sum::<usize>());
    eprintln!("{new} new puzzles in {out}; {lives} lives, {} for hard strikes; {} boards tried", shelf.hard, shelf.tried);
}

/// Does something with each of many, with a worker for every thread, and hands over the results in their order.
fn each<T: Sync, R: Send, W: FnMut(&T) -> R>(all: &[T], threads: usize, worker: impl Fn() -> W + Sync, mut take: impl FnMut(R)) {
    let (next, (send, receive)) = (AtomicUsize::new(0), mpsc::channel());
    std::thread::scope(|scope| {
        for _ in 0..threads.min(all.len()) {
            let (next, worker, send) = (&next, &worker, send.clone());
            scope.spawn(move || {
                let mut work = worker();
                loop {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(x) = all.get(i) else { break };
                    if send.send((i, work(x))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        let (mut waiting, mut at) = (BTreeMap::new(), 0);
        for (i, result) in receive {
            waiting.insert(i, result);
            while let Some(result) = waiting.remove(&at) {
                take(result);
                at += 1;
            }
        }
    });
}

/// The lines of a file, each with its place. A line that is too long is cut there, and `Offer::read` refuses it.
/// The file itself, or the .jsonl files of a folder by their names.
fn data(path: &str) -> Vec<String> {
    if !std::path::Path::new(path).is_dir() {
        return vec![path.into()];
    }
    let all = std::fs::read_dir(path).and_then(Iterator::collect::<Result<Vec<_>, _>>);
    let all = all.unwrap_or_else(|e| fail(&format!("{path}: {e}")));
    let mut files: Vec<_> =
        all.iter().map(|f| f.path().to_string_lossy().into_owned()).filter(|f| f.ends_with(".jsonl")).collect();
    files.sort();
    files
}
fn lines(file: &str, most: usize, all: &mut Vec<(String, String)>) {
    let wrong = |e: std::io::Error| -> ! { fail(&format!("{file}: {e}")) };
    let mut text = BufReader::new(std::fs::File::open(file).unwrap_or_else(|e| wrong(e)));
    for number in 1.. {
        let mut line = Vec::new();
        if text.by_ref().take(LINE as u64 + 2).read_until(b'\n', &mut line).unwrap_or_else(|e| wrong(e)) == 0 {
            break;
        }
        if line.last() != Some(&b'\n') && line.len() > LINE {
            text.skip_until(b'\n').unwrap_or_else(|e| wrong(e));
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        if all.len() == most {
            fail(&format!("more than {most} lines; --most allows more"));
        }
        all.push((format!("{file}:{number}"), String::from_utf8_lossy(&line).trim_end().into()));
    }
}

/// Says of every puzzle in files from anybody whether it has one solution, is hard and is new. What the files say about
/// that is not believed.
fn check(a: &Arguments) {
    let [_, files @ ..] = &a.1[..] else { fail("check needs a file") };
    if files.is_empty() {
        fail("check needs a file");
    }
    let mut all = Vec::new();
    files.iter().for_each(|file| lines(file, a.number("most", 10_000), &mut all));
    let compared = a.0.get("collection");
    let mut c = compared.map_or_else(|| Collection::of(None, &[]), |f| Collection::look(f).unwrap_or_else(|e| fail(&e)));
    if let Some(out) = a.0.get("out").filter(|out| files.contains(out) || compared == Some(out)) {
        fail(&format!("--out {out} would write over what is read"));
    }
    // What others have offered before, and people have taken.
    if let Some(file) = a.0.get("accepted") {
        let mut before = Vec::new();
        data(file).iter().for_each(|file| lines(file, usize::MAX, &mut before));
        for (place, line) in before {
            let offer = Offer::read(&line).unwrap_or_else(|why| fail(&format!("{place}: {why}")));
            c.accept(offer.puzzle, place);
        }
    }
    // For the entries that do not say it themselves.
    let own = |name: &str, is_good: fn(&str) -> bool| {
        let text = a.0.get(name).cloned();
        text.inspect(|t| {
            if !is_good(t) {
                fail(&format!("--{name} {t} is not what it has to be"))
            }
        })
    };
    let (by, source) = (own("by", is_name), own("source", is_source));
    let network = a.network().unwrap_or_else(|| fail("check needs --network"));
    let tables = a.tables();
    let (mut good, mut counts) = (String::new(), [0; 4]);
    let worker = || {
        let (tables, mut rater) = (tables.clone(), Rater::new(Some(network.clone())));
        let mut seeker = Seeker::new(network.clone());
        move |(place, line): &(String, String)| {
            // A new one for each: what is left of others can lead a search astray, and the work is counted.
            let mut checker = Checker::patient(tables.clone());
            let offer = Offer::read(line).map(|mut offer| {
                let proof = checker.examine(&mut offer.puzzle).and_then(|()| {
                    let line = &offer.puzzle.line;
                    let (rating, cut) = checker.rating(line, &mut rater);
                    let hardest = seeker.hardest(&line[..cut.map_or(line.len(), |i| i + 1)]);
                    if checker.gave_up() {
                        return Err("given up while it was rated".into());
                    }
                    let spare = checker.spare(&offer.puzzle);
                    Ok((rating, cut, hardest, (spare, checker.gave_up())))
                });
                (offer, proof)
            });
            (place.clone(), offer)
        }
    };
    each(&all, a.threads(), worker, |(place, offer)| {
        let (offer, proof) = match offer {
            Ok(x) => x,
            Err(why) => return println!("{place}\nnot read       {why}\n"),
        };
        let p = &offer.puzzle;
        counts[0] += 1;
        println!("{place}  {}", position(&p.board, Color::White));
        let (rating, cut, (positions, step), spare) = match proof {
            Ok(x) => x,
            Err(why) => return println!("one solution   no: {why}\n"),
        };
        println!("one solution   yes, proved with {} positions", p.proof);
        match &spare {
            (None, true) => println!("spare pieces   not known: given up after {WORK} positions"),
            (None, false) => println!("spare pieces   none"),
            (Some(q), _) => {
                println!("spare pieces   yes: {} has the same solution, {}", position(&q.board, Color::White), texts(q).join(" "))
            }
        }
        let found = |n: u64| {
            if n < DEEP { format!("is found after {n} positions") } else { format!("is not found within {DEEP} positions") }
        };
        let soon = || format!(", and the engine finds every move within {SOON} positions");
        let easy = why_easy(p, rating).map(|why| format!(", {why}")).or_else(|| (positions <= SOON).then(soon));
        let is_hard = easy.is_none();
        let end = cut.map_or(String::new(), |i| format!(", counted up to the zugzwang after move {}", i + 1));
        println!(
            "hard           {}: rating {rating}{end}{}",
            if is_hard { "yes" } else { "no" },
            easy.unwrap_or_else(|| format!(", and move {} {}", step + 1, found(positions)))
        );
        let room = c.room(p);
        let others = if compared.is_some() { "" } else { ", as far as these files go; --collection compares with more" };
        match &room {
            Ok(_) if let Some((i, id)) = c.inside(p) => {
                println!("new            in part: from move {} on it is {id}, so a person should look{others}\n", i + 1)
            }
            Ok((_, true)) => println!("new            yes{others}\n"),
            Ok((family, _)) => println!("new            yes, a variation in family {family}{others}\n"),
            Err(why) => println!("new            no: {why}\n"),
        }
        counts[1] += 1;
        counts[2] += is_hard as usize;
        // Only what is good keeps others away.
        if is_hard && matches!(spare, (None, false)) && room.is_ok() {
            let e = c.entry(p.clone(), Some(rating), place).expect("there is a place");
            c.count(&e);
            counts[3] += 1;
            let (by, source) = (offer.by.clone().or(by.clone()), offer.source.clone().or(source.clone()));
            good += &format!("{}\n", Offer { by, source, ..offer });
        }
    });
    if let Some(out) = a.0.get("out") {
        std::fs::write(out, good).unwrap_or_else(|e| fail(&format!("{out}: {e}")));
    }
    let [read, proved, hard, taken] = counts;
    eprintln!(
        "{} lines: {read} read, {proved} proved, {hard} of them hard, {taken} good: also new and without a spare piece",
        all.len()
    );
    if taken < all.len() {
        std::process::exit(1);
    }
}

/// Takes what is new and wanted from the parts of a farm into the collection, after a proof of its own.
fn join(a: &Arguments) {
    let [_, file, parts @ ..] = &a.1[..] else { fail("join needs the collection and the new parts") };
    let (tables, threads) = (a.tables(), a.threads());
    let (mut found, mut offers) = (Vec::new(), Vec::new());
    for part in parts {
        // The lines of a composer have a family, and those that people send do not.
        let text = std::fs::read(part).unwrap_or_else(|e| fail(&format!("{part}: {e}")));
        let first = text.trim_ascii_start().split(|&b| b == b'\n').next().unwrap_or_default();
        if first.is_empty() || first.windows(9).any(|w| w == b"\"family\":") {
            found.extend(collection::read(part).unwrap_or_else(|e| fail(&e)));
        } else {
            lines(part, usize::MAX, &mut offers);
        }
    }
    let offered = found.len() + offers.len();
    let mut refused = Vec::new();
    let examine = || {
        |(place, line): &(String, String)| {
            let offer = Offer::read(line).and_then(|mut o| Checker::patient(tables.clone()).examine(&mut o.puzzle).map(|()| o));
            (place.clone(), offer)
        }
    };
    let mut places = Vec::new();
    each(&offers, threads, examine, |(place, offer)| match offer {
        Ok(Offer { puzzle, by, .. }) => {
            places.push((place.clone(), puzzle.clone()));
            found.push(collection::Entry { id: place, puzzle, rating: None, family: 0, best: false, by });
        }
        Err(why) => refused.push(format!("{place}: {why}")),
    });
    // Hard ones choose first, so the rating has to be ours.
    let network = (offered > 0).then(|| a.network().unwrap_or_else(|| fail("join needs --network for the ratings")));
    let mut ratings = Vec::new();
    let rate = || {
        let (tables, mut rater) = (tables.clone(), Rater::new(network.clone()));
        move |e: &collection::Entry| Checker::patient(tables.clone()).rating(&e.puzzle.line, &mut rater).0
    };
    each(&found, threads, rate, |rating| ratings.push(rating));
    found.iter_mut().zip(ratings).for_each(|(e, rating)| e.rating = Some(rating));
    let check = |puzzles: &[&Puzzle]| {
        let mut proofs = Vec::new();
        // A new one for each: what is left of others can lead a search astray.
        let worker = || {
            |p: &&Puzzle| {
                let mut checker = Checker::patient(tables.clone());
                checker.is_true(p).filter(|_| checker.spare(p).is_none())
            }
        };
        each(puzzles, threads, worker, |proof| proofs.push(proof));
        proofs
    };
    let before = std::fs::read_to_string(file).map_or(0, |text| text.lines().count());
    let old: HashSet<Board> = if before == 0 {
        HashSet::new()
    } else {
        collection::read(file).unwrap_or_else(|e| fail(&e)).iter().map(|e| e.puzzle.board).collect()
    };
    if before == 0 {
        eprintln!("{file} has no puzzles yet: a new collection begins");
    }
    let (c, wrong) =
        collection::join(file, found, [a.number("floor", 50), a.number("ceiling", 500)], check).unwrap_or_else(|e| fail(&e));
    for ((_, name), families) in ALL.iter().zip(c.counts) {
        println!("{families:>5}  {name}");
    }
    eprintln!("{} of {offered} are new in {file}, which has {} now", c.puzzles - before, c.puzzles);
    // Whoever has sent a puzzle wants to know why it is not there.
    let mut taken: HashSet<Board> = c.boards().filter(|b| !old.contains(b)).collect();
    for (place, p) in places.iter().filter(|x| wrong.iter().all(|e| e.id != x.0) && !taken.remove(&x.1.board)) {
        refused
            .push(format!("{place}: {}", c.room(p).err().map_or("there is enough of its types".into(), |why| why.to_string())));
    }
    for why in &refused {
        eprintln!("left out: {why}");
    }
    for e in &wrong {
        eprintln!("not proved or with a spare piece, and left out: {e}");
    }
    if !wrong.is_empty() || !refused.is_empty() {
        std::process::exit(1);
    }
}

/// Adds the rating to the lines that have none.
fn rate(a: &Arguments) {
    let [_, file] = &a.1[..] else { fail("rate needs a file") };
    // `open` would make one.
    std::fs::metadata(file).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    // Not while another program writes to it.
    drop(Collection::open(file).unwrap_or_else(|e| fail(&e)));
    let mut rater = Rater::new(Some(a.network().unwrap_or_else(|| fail("rate needs --network"))));
    let (mut out, tables) = (String::new(), a.tables());
    for mut e in collection::read(file).unwrap_or_else(|e| fail(&e)) {
        e.rating = e.rating.or_else(|| Some(Checker::patient(tables.clone()).rating(&e.puzzle.line, &mut rater).0));
        out += &format!("{e}\n");
    }
    // First beside it, so that nothing is lost if this is stopped.
    let new = format!("{file}.new");
    std::fs::write(&new, out).and_then(|_| std::fs::rename(&new, file)).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
}

/// Makes puzzles harder for an engine, starting from those in files.
fn harden(a: &Arguments) {
    let tables = a.tables();
    let (threads, seed, count): (usize, u64, usize) = (a.threads(), a.number("seed", 1), a.number("count", 5));
    let end = a.end(10.0);
    let network = a.network();
    let mut first = Vec::new();
    for file in &a.1[1..] {
        let text = std::fs::read_to_string(file).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
        // Positions begin with W:W wherever they stand in the file.
        for part in text.split("W:W").skip(1) {
            let end = part.find(|c: char| !c.is_ascii_alphanumeric() && !":,".contains(c)).unwrap_or(part.len());
            first.extend(format!("W:W{}", &part[..end]).parse::<Position>().map(|p| p.board));
        }
    }
    let order = Order { pieces: a.number("pieces", 14), hard: true, ..Order::default() };
    let mut collection = Collection::open(&a.text("out", "hardest.jsonl")).unwrap_or_else(|e| fail(&e));
    let composer = |t: usize, hash_kb: usize| {
        let judge = Judge::new(tables.clone()).with_solvers(network.clone(), hash_kb);
        Composer::new(seed.wrapping_mul(1_000_003) + ((t as u64) << 32), judge, order)
    };
    let all: Mutex<Vec<Puzzle>> = Mutex::default();
    // The best of each thread, for the others.
    let shared: Mutex<Vec<Vec<Puzzle>>> = Mutex::new(vec![Vec::new(); threads]);
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (all, shared, first, composer) = (&all, &shared, &first, &composer);
            scope.spawn(move || {
                let mut c = composer(t, 16 << 10);
                for b in first.iter().skip(t).step_by(threads) {
                    if let Some(p) = c.puzzle(*b) {
                        c.keep(p);
                    }
                }
                while Instant::now() < end {
                    let told = Instant::now();
                    c.search(u64::MAX, || Instant::now() >= end || told.elapsed() > Duration::from_secs(45));
                    c.settle(3);
                    let mut shared = shared.lock().unwrap();
                    shared[t] = c.best().into_iter().filter(|p| p.proof > 0).take(20).collect();
                    if t == 0
                        && let Some(p) = shared.iter().flatten().max_by(|x, y| x.score.total_cmp(&y.score))
                    {
                        let (nodes, fen) = (p.effort.nodes, position(&p.board, Color::White));
                        eprintln!("{:.1} {nodes} {} {fen} | tried {} kinds {}", p.score, p.line.len(), c.tried, c.kinds.len());
                    }
                    let others: Vec<Puzzle> = shared.iter().flatten().cloned().collect();
                    drop(shared);
                    others.into_iter().for_each(|p| c.keep(p));
                }
                let full = c.best().into_iter().filter(|p| p.board.piece_count() >= order.pieces);
                all.lock().unwrap().extend(full.take(60));
            });
        }
    });
    let mut found = all.into_inner().unwrap();
    found.sort_by(|x, y| y.score.total_cmp(&x.score));
    let waiting = Mutex::new(found.into_iter());
    // Polished, measured again and proved, the hardest first, until there are enough.
    let done: Mutex<Vec<Puzzle>> = Mutex::default();
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (waiting, done, composer) = (&waiting, &done, &composer);
            scope.spawn(move || {
                let mut c = composer(t, 32 << 10);
                loop {
                    let Some(p) = waiting.lock().unwrap().next() else { break };
                    if done.lock().unwrap().iter().filter(|q| q.score > p.score).count() >= 4 * count {
                        break;
                    }
                    let Some(p) = c.puzzle(p.board) else { continue };
                    let mut p = c.polish(p);
                    c.judge.forget();
                    if p.board.piece_count() >= order.pieces
                        && order.fits(&p)
                        && let Some(proof) = c.prove(&p, ATTEMPTS.len())
                    {
                        p.proof = proof;
                        let p = c.measured(p);
                        done.lock().unwrap().push(p);
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by(|x, y| y.score.total_cmp(&x.score));
    let (mut rater, mut checker) = (network.map(|n| Rater::new(Some(n))), Checker::patient(a.tables()));
    let before = collection.puzzles;
    for p in done {
        let rating = rater.as_mut().map(|r| checker.rating(&p.line, r).0);
        if collection.puzzles < before + count
            && collection.add(p.clone(), rating).unwrap_or_else(|e| fail(&format!("cannot write: {e}")))
        {
            let e = p.effort;
            println!("{:.1}  {} positions{}, depth {}", p.score, e.nodes, if e.found { "" } else { " and more" }, e.depth);
            println!("{}\n{}    {}\n", position(&p.board, Color::White), p.board.diagram(), texts(&p).join(" "));
        }
    }
}

/// A line with the number of positions in its proof, or with what to say without one.
type Answer = (Vec<Step>, Result<usize, &'static str>);

fn proved(checker: &mut Checker, line: Vec<Step>, doubt: &'static str) -> Answer {
    let proof = checker.whole(&line).ok_or(doubt);
    (line, proof)
}

/// The line that looks right, or, if a short try proves only this one, a line with another answer of Black: after one of two
/// captures it can be hard to tell whether White has a second way.
fn likely(board: &Board, tables: &Arc<Tables>, effort: u64) -> Option<Vec<Step>> {
    let (mut look, mut quick) = (Look::new(tables.clone()), Checker::new(Some(tables.clone()), QUICK, &[]));
    look.set_clear(-BEHIND);
    look.effort = effort;
    let first = quiet::solution(board, &mut look, None)?;
    let mut open = |line: &[Step]| line.len() - quick.steps(line).len();
    // Every line has the first move, so there is no way around the board before it.
    let place = open(&first).checked_sub(1).filter(|i| *i > 0).map(|i| first[i].before);
    let other = place.and_then(|b| quiet::solution(board, &mut look, Some(b)));
    other.filter(|line| open(line) == 0).or(Some(first))
}

/// Looks for the solution of a board: a strike, and then whatever looks right. If no line is proved, a strike is better than
/// a guess.
fn answer(board: &Board, tables: Option<Arc<Tables>>, checker: &mut Checker) -> Option<Answer> {
    // As free as for hard puzzles: with 2 it misses an eighth of the strikes in the collection.
    let mut solver = Solver::new(3);
    solver.budget(1_000_000);
    let strike = solver.solution(board, LONGEST).ok().flatten().map(|line| proved(checker, line, DOUBT));
    let is_good = |a: &Option<Answer>| a.as_ref().is_some_and(|a| a.1.is_ok());
    if is_good(&strike) {
        return strike;
    }
    let mut quiet: Option<Answer> = None;
    for effort in [1, 10] {
        let line = tables.as_ref().and_then(|t| likely(board, t, effort));
        // The same line would have no proof once more.
        if line.as_ref() != quiet.as_ref().map(|a| &a.0) {
            quiet = line.map(|line| {
                proved(checker, line, "this is a guess: it is not proved that White wins, nor that he has no other way")
            });
        }
        if is_good(&quiet) {
            return quiet;
        }
    }
    strike.or(quiet)
}

/// Solves a position. Moves that follow it are taken for the solution, and only proved.
fn solve(a: &Arguments) {
    let [_, fen, moves @ ..] = &a.1[..] else { fail("solve needs a position") };
    let first: Position = fen.parse().unwrap_or_else(|e| fail(&format!("{e}")));
    if first.side != Color::White {
        fail("White has to be the side to move");
    }
    let (board, tables) = (first.board, a.tables());
    print!("{}", board.diagram());
    let mut checker = Checker::patient(tables.clone());
    let found = if moves.is_empty() {
        answer(&board, tables, &mut checker)
    } else {
        let line = replay(&board, moves.iter().flat_map(|m| m.split_whitespace())).filter(|l| l[l.len() - 1].black.is_none());
        let line = line.unwrap_or_else(|| fail("these are not legal moves from there that begin and end with White"));
        Some(proved(&mut checker, line, DOUBT))
    };
    let Some((line, proof)) = found else {
        return println!(
            "no solution found, which does not mean that there is none: quiet play is looked for with short looks only, and \
             only with endgame tables. Moves that follow the position are proved."
        );
    };
    let p = Puzzle::new(line);
    println!("{}\n{}", texts(&p).join(" "), p.story.types.names().collect::<Vec<_>>().join(", "));
    if let Some(network) = a.network() {
        println!("about {} for people", checker.rating(&p.line, &mut Rater::new(Some(network))).0);
    }
    match proof {
        Ok(n) => println!("the only solution, proved with {n} positions"),
        Err(doubt) => println!("{doubt}"),
    }
}
