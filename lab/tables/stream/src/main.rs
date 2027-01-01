//! Commands; `stream help` lists them.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;
use stream::chunk::{self, Avoided, Source};
use stream::class::Class;
use stream::draw::{self, Classes, Pieces};
use stream::random::Random;
use stream::walk::{EVERY, Walks, Way};
use stream::{Interval, Memory, Pos, Solved, files, mark, text};

const HELP: &str = "\
stream draw --tables DIR [--men DIR] --how HOW --rows N [--seed S] [--threads N] [--skip CHUNKS] [--pieces 7-9]
    Writes rows to stdout, 1,048,576 in a chunk of 16 planes, for ever if N is 0. HOW:
    uniform       every position of the tables has the same chance
    like:FILE     classes with the weights of a text file, positions within them as before; `stream count` makes such a file
    walk:SHARDS   from rows of our own shards some moves on. SHARDS: files or folders with commas between them.
                  --start 7-10  pieces of those rows    --first 2  moves before the first row    --walk-rows 4  rows from one walk
                  --care 0.95  how often a move that lets the opponent capture is taken back
                  --men-first 0.5  chance of a man's move where kings can move too
                  --every 64  chunks after which the next file comes    --held 34,63,...  jobs that nothing may begin with
    --avoid FILE  boards that must not come: records of 16 bytes one after the other, as the rows of the truth set
    --pieces 7-9 allows only these numbers of pieces, --pieces 7:40,8:35,9:25 sets their shares.
stream mark --tables DIR [--men DIR] [--threads N] < PLANES > CODES
stream mark --tables DIR [--men DIR] [--threads N] SHARD CODES [SHARD CODES ...]
    One byte a row: 0 nothing, 1 lost, 2 drawn, 3 won, 4 draw or win, 5 loss or draw. SHARD: big-JOB-NN.zst or its planes
stream follow PIECES N --tables DIR [--men DIR] [--seed S]    N positions of each class: does every value follow from the next move?
stream count < PLANES    the weights of the classes with 2 to 9 pieces, for like:FILE
For all with tables: --memory shared | ready (default) | huge (a copy of our own, faster), --threads N (default: all processors)";

/// Jobs of the collection that are held back for the tests, see lab/tables/program.md.
const HELD: &str = "50111,50112,34,63";

struct Options {
    words: Vec<String>,
    named: Vec<(String, String)>,
}

impl Options {
    fn read() -> Options {
        const NAMES: [&str; 17] = [
            "tables", "men", "how", "rows", "seed", "threads", "skip", "pieces", "start", "first", "walk-rows", "care",
            "men-first", "every", "held", "memory", "avoid",
        ];
        let (mut o, mut args) = (Options { words: vec![], named: vec![] }, std::env::args().skip(1));
        while let Some(arg) = args.next() {
            match arg.strip_prefix("--") {
                Some(name) if NAMES.contains(&name) => {
                    let value = args.next().unwrap_or_else(|| fail(&format!("{arg} needs a value")));
                    o.named.push((name.into(), value));
                }
                Some(_) => fail(&format!("unknown option {arg}")),
                None => o.words.push(arg),
            }
        }
        o
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.named.iter().rev().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
    }

    fn number<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.text(name)
            .map_or(default, |t| t.replace('_', "").parse().unwrap_or_else(|_| fail(&format!("--{name} {t}: not a number"))))
    }

    fn threads(&self) -> usize {
        self.number("threads", std::thread::available_parallelism().map_or(1, |n| n.get()))
    }

    fn solved(&self) -> Solved {
        let memory = match self.text("memory").unwrap_or("ready") {
            "shared" => Memory::Shared,
            "ready" => Memory::Ready,
            "huge" => Memory::Huge,
            other => fail(&format!("--memory {other}: shared, ready or huge")),
        };
        let folders: Vec<PathBuf> = ["tables", "men"].iter().filter_map(|n| self.text(n)).map(PathBuf::from).collect();
        if self.text("tables").is_none() {
            fail("--tables DIR is missing");
        }
        let begin = Instant::now();
        let solved = good(Solved::open_all(&folders, memory, self.threads()));
        eprintln!("stream: {} tables in {:.1} s", solved.classes().len(), begin.elapsed().as_secs_f64());
        solved
    }
}

fn fail(message: &str) -> ! {
    eprintln!("stream: {message}");
    std::process::exit(2)
}

fn good<T, E: std::fmt::Display>(found: Result<T, E>) -> T {
    found.unwrap_or_else(|e| fail(&e.to_string()))
}

fn main() {
    let o = Options::read();
    match o.words.first().map(String::as_str) {
        Some("draw") => draw(&o),
        Some("mark") => marks(&o),
        Some("follow") if o.words.len() == 3 => follow(&o),
        Some("count") => count(),
        _ => println!("{HELP}"),
    }
}

fn draw(o: &Options) {
    let solved = o.solved();
    let (seed, skip) = (o.number("seed", 0u64), o.number("skip", 0));
    let how = o.text("how").unwrap_or("uniform");
    let pieces = o.text("pieces").map(|t| good(Pieces::parse(t)));
    if how == "uniform" {
        let all = pieces.unwrap_or(Pieces { weights: [1.0; 25], shares: false });
        send(&good(Classes::new(&solved, &all, seed, |_, positions| positions)), o);
    } else if let Some(path) = how.strip_prefix("like:") {
        let all = pieces.unwrap_or(Pieces { weights: [1.0; 25], shares: false });
        let list = good(draw::weights(&good(std::fs::read_to_string(path))));
        let weight = |class: &_| list.iter().filter(|(c, _)| c == class).map(|(_, w)| w).sum::<f64>();
        send(&good(Classes::new(&solved, &all, seed, |class, _| weight(class))), o);
    } else if let Some(shards) = how.strip_prefix("walk:") {
        let range = o.text("start").unwrap_or("7-10");
        let ends = range.split_once('-').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
        let (from, to) = ends.unwrap_or_else(|| fail(&format!("--start {range}: like 7-10")));
        let way = Way {
            start: from..=to,
            first: o.number("first", 2),
            rows: o.number("walk-rows", 4.0),
            care: o.number("care", 0.95),
            men: o.number("men-first", 0.5),
        };
        let pieces = pieces.unwrap_or_else(|| good(Pieces::parse("7-24")));
        let found = begun_with(shards, o.text("held").unwrap_or(HELD));
        send(&good(Walks::new(&solved, found, way, &pieces, o.number("every", EVERY), seed, skip)), o);
    } else {
        fail(&format!("--how {how}: uniform, like:FILE or walk:SHARDS"));
    }
}

/// The shards that walks begin with: never those of a job that is held back.
fn begun_with(shards: &str, held: &str) -> Vec<PathBuf> {
    let held: Vec<u32> = held
        .split(',')
        .filter(|t| !t.is_empty() && *t != "none")
        .map(|t| good(t.trim().parse::<u32>().map_err(|e| format!("--held {t}: {e}"))))
        .collect();
    let job = |p: &Path| p.file_name()?.to_str()?.strip_prefix("big-")?.split(['-', '.']).next()?.parse::<u32>().ok();
    let mut found = Vec::new();
    for path in shards.split(',').map(Path::new) {
        if path.is_dir() {
            good(files(
                path,
                &mut |p| p.extension().is_some_and(|e| e == "zst") && job(p).is_some_and(|j| !held.contains(&j)),
                &mut found,
            ));
        } else if job(path).is_some_and(|j| held.contains(&j)) {
            fail(&format!("{}: this job is held back", path.display()));
        } else {
            found.push(path.into());
        }
    }
    // A file that lies in two places is one file.
    found.sort_by_key(|p| p.file_name().map(|n| n.to_owned()));
    found.dedup_by_key(|p| p.file_name().map(|n| n.to_owned()));
    eprintln!("stream: {} shards to begin with", found.len());
    found
}

fn send(source: &impl Source, o: &Options) {
    let avoided =
        Avoided::new(&o.text("avoid").map_or(vec![], |path| good(std::fs::read(path).map_err(|e| format!("{path}: {e}")))));
    if !avoided.is_empty() {
        eprintln!("stream: {} boards to avoid", avoided.len());
    }
    let (rows, threads, begin) = (o.number("rows", 0u64), o.threads(), Instant::now());
    good(chunk::write(source, &avoided, rows, o.number("skip", 0), threads, output()));
    if rows > 0 {
        let seconds = begin.elapsed().as_secs_f64();
        eprintln!(
            "stream: {rows} rows in {seconds:.2} s, {:.2} million a second with {threads} threads",
            rows as f64 / seconds / 1e6
        );
    }
}

/// Standard output without a buffer in between: what is written is large.
fn output() -> std::fs::File {
    #[cfg(unix)]
    return good(std::os::fd::AsFd::as_fd(&std::io::stdout()).try_clone_to_owned()).into();
    #[cfg(windows)]
    return good(std::os::windows::io::AsHandle::as_handle(&std::io::stdout()).try_clone_to_owned()).into();
}

fn marks(o: &Options) {
    let (solved, threads) = (o.solved(), o.threads());
    let one = |planes: &[u8], rows: usize, name: &str| {
        let begin = Instant::now();
        let codes = mark::mark(&solved, planes, rows, threads);
        let mut seen = [0u64; 6];
        codes.iter().for_each(|&c| seen[c as usize] += 1);
        eprintln!(
            "stream: {name}: {rows} rows in {:.2} s: nothing {}, lost {}, drawn {}, won {}, draw or win {}, loss or draw {}",
            begin.elapsed().as_secs_f64(),
            seen[0],
            seen[1],
            seen[2],
            seen[3],
            seen[4],
            seen[5]
        );
        codes
    };
    if o.words.len() == 1 {
        let mut planes = Vec::new();
        good(std::io::stdin().lock().read_to_end(&mut planes));
        if !planes.len().is_multiple_of(16) {
            fail("the input does not end with a whole row");
        }
        good(output().write_all(&one(&planes, planes.len() / 16, "stdin")));
    }
    if o.words.len().is_multiple_of(2) {
        fail("a file for the codes of every shard");
    }
    for pair in o.words[1..].chunks(2) {
        let (planes, rows) = good(chunk::shard(Path::new(&pair[0]), 12));
        // Under another name first, so that a file with the right name is whole.
        let part = format!("{}.part", pair[1]);
        good(std::fs::write(&part, one(&planes, rows, &pair[0])));
        good(std::fs::rename(&part, &pair[1]));
    }
}

fn count() {
    let mut planes = Vec::new();
    good(std::io::stdin().lock().read_to_end(&mut planes));
    let rows = planes.len() / 16;
    let mut seen = std::collections::BTreeMap::new();
    for row in 0..rows {
        let p = text::from_record(&std::array::from_fn::<u8, 16, _>(|i| planes[i * rows + row]));
        if p.pieces() <= 9 {
            let c = Class::of(&p);
            *seen.entry((c.pieces(), c.w, c.x, c.b, c.y)).or_insert(0u64) += 1;
        }
    }
    println!("# own men, own kings, enemy men, enemy kings, rows");
    seen.into_iter().for_each(|((_, w, x, b, y), n)| println!("{w} {x} {b} {y} {n}"));
}

/// Runs `f` for the numbers below `n` in pieces on several threads, and returns what each piece gave.
fn pieces<T: Send>(threads: usize, n: u64, piece: u64, f: impl Fn(std::ops::Range<u64>) -> T + Sync) -> Vec<T> {
    let next = AtomicU64::new(0);
    let run = || {
        let mut found = Vec::new();
        loop {
            let from = next.fetch_add(piece, Relaxed);
            if from >= n {
                return found;
            }
            found.push(f(from..n.min(from + piece)));
        }
    };
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.max(1)).map(|_| scope.spawn(run)).collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    })
}

/// A random position without a capture and with a move. A few classes have hardly any.
fn quiet_position(class: &Class, parts: &[u64; 26], random: &mut Random) -> Option<Pos> {
    (0..1000).map(|_| class.position(random.below(parts[25]), parts)).find(|p| !p.has_capture() && p.has_quiet())
}

/// The test of the paper. Every claim of an entry has to follow from the values one move later.
fn follow(o: &Options) {
    let number = |i: usize| good(o.words[i].replace('_', "").parse::<u64>().map_err(|_| format!("not a number: {}", o.words[i])));
    let (wanted, n, seed) = (number(1) as u32, number(2), o.number("seed", 1u64));
    let solved = o.solved();
    let start = Instant::now();
    let (mut all, mut wrong, mut looser, mut unknown, mut exact) = (0, 0, 0, 0, 0);
    let classes: Vec<Class> = solved.classes().into_iter().filter(|c| c.pieces() == wanted).collect();
    if classes.is_empty() {
        fail("no table with so many pieces");
    }
    for class in &classes {
        good(solved.check(class));
        let (slot, parts) = (class.slot().unwrap() as u64, class.parts());
        let found = pieces(o.threads(), n, 1024, |range| {
            let mut random = Random::new(seed << 48 ^ slot << 32 ^ range.start);
            let (mut bad, mut sum) = (Vec::new(), [0u64; 4]);
            for _ in range {
                let Some(p) = quiet_position(class, &parts, &mut random) else { continue };
                let (has, follows): (Interval, Interval) = (solved.stored(&p), solved.one_move_later(&p));
                sum[0] += 1;
                sum[1] += (has == (0, 2)) as u64;
                sum[2] += (has.0 == has.1) as u64;
                if has.0 > follows.0 || has.1 < follows.1 {
                    bad.push((p, has, follows));
                } else if has != follows {
                    sum[3] += 1;
                }
            }
            (sum, bad)
        });
        for (sum, bad) in found {
            (all, unknown, exact, looser) = (all + sum[0], unknown + sum[1], exact + sum[2], looser + sum[3]);
            for (p, has, follows) in bad {
                wrong += 1;
                if wrong <= 20 {
                    println!("{} {}: stored {has:?}, from the next move {follows:?}", class, text::show(&p));
                }
            }
        }
    }
    println!(
        "{wanted} pieces: {} classes whole, {all} random positions without a capture ({exact} exact, {unknown} unknown), {wrong} do not follow, {looser} could be tighter; {:.1} s",
        classes.len(),
        start.elapsed().as_secs_f64()
    );
    if wrong > 0 {
        std::process::exit(1);
    }
}
