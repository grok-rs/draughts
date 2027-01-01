//! Commands around the tables with men only; `men help` lists them.

use men::ask::Search;
use men::pack;
use men::pass::{Cut, Known, Pair, Pass, Progress};
use std::error::Error;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use stream::class::{Class, Drawer};
use stream::random::Random;
use stream::{Memory, Pos, Solved, UNKNOWN};

const HELP: &str = "\
men build CLASS...   makes the tables of classes like 5v5 6v4 (both sides to move), in this order, as files *.eq2 in --men. A class
                     whose files are there is passed over, and one that does not fit into --hours goes on from its *.pass the next time.
                     Exit status 3: the time was over. Writing the files of the last class comes on top.
men time CLASS...    how long that would take on this machine, from one set of men in --every
men size CLASS...    how many positions that is; a pass takes three bits for each
men check CLASS...   --count random positions of each finished file: its value must follow from the values after one move.
                     With at most 9 pieces also against the published tables
men rows             16-byte records of our collection on stdin: how many with men only and no capture have an exact value, by number of pieces
men ask [CLASS...]   the same for --count of them with --pieces, or of these classes, by search down to the tables that are there, and what it costs
Options: --tables DIR (published files), --men DIR (our files), --border N (9: the published tables answer up to so many pieces),
         --plies N (2: moves searched after a man became a king), --threads N (4), --hours H, --every N (400), --count N (1000000),
         --pieces N, --nodes N (3000000: limit of a search), --seconds S (60: limit of ask), --huge (a copy of the tables in huge pages: faster, 12 GB)";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Options {
    words: Vec<String>,
    tables: PathBuf,
    men: Option<PathBuf>,
    border: u32,
    plies: u8,
    threads: usize,
    hours: Option<f64>,
    every: usize,
    count: usize,
    pieces: u32,
    nodes: u64,
    seconds: f64,
    huge: bool,
}

fn options() -> Result<Options> {
    let mut o = Options {
        words: vec![],
        tables: "tables".into(),
        men: None,
        border: 9,
        plies: 2,
        threads: 4,
        hours: None,
        every: 400,
        count: 1_000_000,
        pieces: 10,
        nodes: 3_000_000,
        seconds: 60.0,
        huge: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--tables" => o.tables = value()?.into(),
            "--men" => o.men = Some(value()?.into()),
            "--border" => o.border = value()?.parse()?,
            "--plies" => o.plies = value()?.parse()?,
            "--threads" => o.threads = value()?.parse::<usize>()?.max(1),
            "--hours" => o.hours = Some(value()?.parse()?),
            "--every" => o.every = value()?.parse::<usize>()?.max(1),
            "--count" => o.count = value()?.parse()?,
            "--pieces" => o.pieces = value()?.parse()?,
            "--nodes" => o.nodes = value()?.parse()?,
            "--seconds" => o.seconds = value()?.parse()?,
            "--huge" => o.huge = true,
            _ if arg.starts_with("--") => return Err(format!("unknown option {arg}").into()),
            _ => o.words.push(arg),
        }
    }
    Ok(o)
}

impl Options {
    fn classes(&self) -> Result<Vec<(u32, u32)>> {
        let class = |word: &String| {
            let (own, enemy) = word.split_once('v')?;
            let (own, enemy): (u32, u32) = (own.parse().ok()?, enemy.parse().ok()?);
            ((1..=12).contains(&own) && (1..=12).contains(&enemy) && !self.published(own, enemy)).then_some((own, enemy))
        };
        self.words[1..]
            .iter()
            .map(|w| class(w).ok_or_else(|| format!("{w}: not a class that we make above {} pieces", self.border).into()))
            .collect()
    }

    /// Whether the published tables answer for men like these.
    fn published(&self, own: u32, enemy: u32) -> bool {
        own + enemy <= self.border && own.max(enemy) <= 6
    }

    /// The published tables and ours, if there are any.
    fn known(&self) -> Result<Known> {
        let memory = if self.huge { Memory::Huge } else { Memory::Shared };
        let below = Solved::open_all(std::slice::from_ref(&self.tables), memory, self.threads)?;
        Ok(Known { below, ours: self.ours()?, border: self.border, plies: self.plies })
    }

    fn ours(&self) -> Result<Option<Solved>> {
        let Some(folder) = &self.men else { return Ok(None) };
        let some = std::fs::read_dir(folder)?.flatten().any(|f| f.path().extension().is_some_and(|e| e == "eq2"));
        Ok(if some { Some(Solved::open(folder)?) } else { None })
    }
}

fn main() -> std::process::ExitCode {
    let done = options().and_then(|o| match o.words.first().map(String::as_str) {
        Some("build") => build(&o),
        Some("time") => time(&o),
        Some("size") => {
            o.classes()?.into_iter().for_each(|(own, enemy)| println!("{own}v{enemy}: {} positions", positions(own, enemy)));
            Ok(true)
        }
        Some("check") => check(&o),
        Some("rows") => rows(&o),
        Some("ask") => ask(&o),
        _ => {
            println!("{HELP}");
            Ok(true)
        }
    });
    match done {
        Ok(true) => 0.into(),
        Ok(false) => 3.into(),
        Err(e) => {
            eprintln!("men: {e}");
            1.into()
        }
    }
}

fn positions(own: u32, enemy: u32) -> u64 {
    let count = |w, b| Class { w, x: 0, b, y: 0 }.parts()[25];
    if own == enemy { count(own, enemy) } else { 2 * count(own, enemy) }
}

fn names(own: u32, enemy: u32) -> Vec<String> {
    let name = |w, b| format!("{}.eq2", Class { w, x: 0, b, y: 0 });
    if own == enemy { vec![name(own, enemy)] } else { vec![name(own, enemy), name(enemy, own)] }
}

fn build(o: &Options) -> Result<bool> {
    let folder = o.men.as_deref().ok_or("--men says where the files go")?;
    std::fs::create_dir_all(folder)?;
    let until = o.hours.map(|h| Instant::now() + Duration::from_secs_f64(3600.0 * h.max(0.0)));
    let mut known = o.known()?;
    for (own, enemy) in o.classes()? {
        let paths: Vec<PathBuf> = names(own, enemy).iter().map(|n| folder.join(n)).collect();
        if paths.iter().all(|p| p.exists()) {
            println!("{own}v{enemy}: there");
            continue;
        }
        // Without these the table would be right, and know less.
        for (w, b) in [(own, enemy - 1), (own - 1, enemy)] {
            if w > 0 && b > 0 && !o.published(w, b) && !names(w, b).iter().all(|n| folder.join(n).exists()) {
                return Err(format!("{own}v{enemy} needs the files of {w}v{b}").into());
            }
        }
        let begun = Instant::now();
        let pass_file = folder.join(format!("{own}v{enemy}.pass"));
        let mut pair = Pair::new(own, enemy);
        let mut progress = if pass_file.exists() { Progress::load(&known, &mut pair, &pass_file)? } else { Progress::new(&pair) };
        let from = progress.levels;
        known.ours = o.ours()?;
        let whole = Pass { known: &known, pair: &pair, every: 1 }.run(&mut progress, o.threads, until);
        let seconds = begun.elapsed().as_secs_f64();
        if !whole {
            progress.save(&known, &pair, &pass_file)?;
            println!("{own}v{enemy}: stopped after {} levels, {from} of them from before, {seconds:.0} s", progress.levels);
            return Ok(false);
        }
        let positions = positions(own, enemy);
        println!(
            "{own}v{enemy}: {positions} positions, {seconds:.0} s, {:.0} ns of a thread each{}",
            1e9 * seconds * o.threads as f64 / positions as f64,
            if from > 0 { format!(" without the first {from} levels") } else { String::new() }
        );
        for ((table, tally), path) in pair.tables.iter().zip(&progress.tallies).zip(&paths) {
            let begun = Instant::now();
            let size = pack::write(path, table, o.threads)?;
            println!(
                "  {}: {}; {size} bytes, {:.3} bits a position, {:.0} s",
                table.numbers.class,
                shares(tally),
                8.0 * size as f64 / table.numbers.count() as f64,
                begun.elapsed().as_secs_f64()
            );
        }
        if pass_file.exists() {
            std::fs::remove_file(pass_file)?;
        }
    }
    Ok(true)
}

/// Counts of intervals in words.
fn shares(tally: &[u64; 6]) -> String {
    let sum = tally.iter().sum::<u64>().max(1) as f64;
    let [loss, not_won, open, draw, not_lost, win] = tally.map(|n| 100.0 * n as f64 / sum);
    format!(
        "{sum} with a move and no capture, exact {:.2}% (lost {loss:.2}, drawn {draw:.2}, won {win:.2}), draw or win {not_lost:.2}, loss or draw {not_won:.2}, open {open:.2}",
        loss + draw + win
    )
}

fn time(o: &Options) -> Result<bool> {
    let known = o.known()?;
    for (own, enemy) in o.classes()? {
        let pair = Pair::pretended(own, enemy);
        let begun = Instant::now();
        let mut progress = Progress::new(&pair);
        Pass { known: &known, pair: &pair, every: o.every }.run(&mut progress, o.threads, None);
        let seconds = begun.elapsed().as_secs_f64();
        let positions = positions(own, enemy);
        let quiet = progress.tallies.iter().flatten().sum::<u64>() as f64 * o.every as f64 / positions as f64;
        println!(
            "{own}v{enemy}: {positions} positions, {:.1}% with a move and no capture, {seconds:.1} s for one in {}, so about {:.2} hours and {:.0} ns of a thread a position",
            100.0 * quiet,
            o.every,
            seconds * o.every as f64 / 3600.0,
            1e9 * seconds * (o.every * o.threads) as f64 / positions as f64
        );
    }
    Ok(true)
}

fn check(o: &Options) -> Result<bool> {
    let known = o.known()?;
    let none = Pair { tables: vec![] };
    let pass = Pass { known: &known, pair: &none, every: 1 };
    let ours = known.ours.as_ref().ok_or("no files in --men")?;
    let mut bad = 0;
    for (own, enemy) in o.classes()?.into_iter().flat_map(|(w, b)| if w == b { vec![(w, b)] } else { vec![(w, b), (b, w)] }) {
        let class = Class { w: own, x: 0, b: enemy, y: 0 };
        let table = ours.table(&class).ok_or_else(|| format!("{class}: no file"))?;
        table.check()?;
        let drawer = Drawer::new(&class);
        // Quiet positions, others than the file says, exact in both, contradictions.
        let sums = Mutex::new([0u64; 4]);
        std::thread::scope(|scope| {
            for thread in 0..o.threads {
                let (sums, drawer, pass, known) = (&sums, &drawer, &pass, &known);
                scope.spawn(move || {
                    let (mut random, mut n) = (Random::new(thread as u64 + 1), [0u64; 4]);
                    for _ in 0..o.count / o.threads {
                        let p = drawer.draw(&mut random).0;
                        if p.has_capture() || !p.has_quiet() {
                            continue;
                        }
                        let value = ours.stored(&p);
                        n[0] += 1;
                        n[1] += (pass.follows(&p) != value) as u64;
                        if own + enemy <= 9 && own <= 6 && enemy <= 6 {
                            let true_value = known.below.value(&p);
                            n[2] += (value.0 == value.1 && value == true_value) as u64;
                            n[3] += (value.0 > true_value.1 || value.1 < true_value.0) as u64;
                        }
                    }
                    sums.lock().unwrap().iter_mut().zip(n).for_each(|(sum, n)| *sum += n);
                });
            }
        });
        let [quiet, wrong, exact, against] = sums.into_inner()?;
        println!("{class}: {quiet} random positions without a capture, {wrong} do not follow from their moves");
        if exact > 0 {
            println!("  against the published tables: exact and the same {exact}, contradictions {against}");
        }
        bad += wrong + against;
    }
    if bad > 0 { Err(format!("{bad} positions are wrong").into()) } else { Ok(true) }
}

/// Our records with men only, a move and no capture, with the score.
fn records() -> Result<Vec<(Pos, i16)>> {
    let mut bytes = Vec::new();
    std::io::stdin().lock().read_to_end(&mut bytes)?;
    let all = bytes.as_chunks::<16>().0.iter().map(|r| (stream::text::from_record(r), i16::from_le_bytes([r[12], r[13]])));
    Ok(all.filter(|(p, _)| p.kings == 0 && !p.has_capture() && p.has_quiet()).collect())
}

fn rows(o: &Options) -> Result<bool> {
    let known = o.known()?;
    let none = Pair { tables: vec![] };
    let pass = Pass { known: &known, pair: &none, every: 1 };
    let mut tallies = [[0u64; 6]; 25];
    for (p, _) in records()? {
        let value = if p.pieces() <= o.border {
            known.below.value(&p)
        } else {
            known.ours.as_ref().map_or(UNKNOWN, |_| pass.value(&p, o.plies, Cut::NONE))
        };
        tallies[p.pieces() as usize][men::pass::index(value) as usize] += 1;
    }
    for (pieces, tally) in tallies.iter().enumerate().filter(|(_, t)| t.iter().sum::<u64>() > 0) {
        println!("{pieces} pieces: {}", shares(tally));
    }
    Ok(true)
}

fn ask(o: &Options) -> Result<bool> {
    let known = o.known()?;
    let classes = o.classes()?;
    let wanted = |p: &Pos| {
        let (own, enemy) = (p.own.count_ones(), p.enemy.count_ones());
        if classes.is_empty() { own + enemy == o.pieces } else { classes.iter().any(|&c| c == (own, enemy) || c == (enemy, own)) }
    };
    let all: Vec<(Pos, i16)> = records()?.into_iter().filter(|(p, _)| wanted(p)).collect();
    let name = if classes.is_empty() { format!("{} pieces", o.pieces) } else { o.words[1..].join(" ") };
    let chosen: Vec<&(Pos, i16)> = all.iter().step_by((all.len() / o.count.max(1)).max(1)).take(o.count).collect();
    let (next, begun) = (AtomicUsize::new(0), Instant::now());
    // For all rows, and for those with a difference of at most one man and a small score.
    let sums = Mutex::new(([[0u64; 6]; 2], [0u64; 2], Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..o.threads {
            scope.spawn(|| {
                let mut search = Search::new(&known, o.nodes);
                let (mut tallies, mut struck, mut times) = ([[0u64; 6]; 2], [0u64; 2], Vec::new());
                while begun.elapsed().as_secs_f64() < o.seconds
                    && let Some((p, score)) = chosen.get(next.fetch_add(1, Relaxed))
                {
                    let begun = Instant::now();
                    let value = search.value(p);
                    times.push(1e3 * begun.elapsed().as_secs_f64());
                    let close = p.own.count_ones().abs_diff(p.enemy.count_ones()) <= 1 && score.unsigned_abs() <= 100;
                    for i in 0..=close as usize {
                        match value {
                            Some(v) => tallies[i][men::pass::index(v) as usize] += 1,
                            None => struck[i] += 1,
                        }
                    }
                }
                let mut sums = sums.lock().unwrap();
                sums.0.iter_mut().flatten().zip(tallies.iter().flatten()).for_each(|(sum, n)| *sum += n);
                sums.1.iter_mut().zip(struck).for_each(|(sum, n)| *sum += n);
                sums.2.extend(times);
            });
        }
    });
    let (tallies, struck, mut times) = sums.into_inner()?;
    times.sort_by(f64::total_cmp);
    for ((tally, struck), which) in tallies.iter().zip(struck).zip(["all", "close"]) {
        println!("{name}, {which}: {}; not finished {struck}", shares(tally));
    }
    let at = |share: f64| times.get((share * times.len() as f64) as usize).copied().unwrap_or(0.0);
    println!(
        "  milliseconds a row: mean {:.3}, half {:.3}, 90% {:.3}, 99% {:.1}",
        times.iter().sum::<f64>() / times.len().max(1) as f64,
        at(0.5),
        at(0.9),
        at(0.99)
    );
    Ok(true)
}
