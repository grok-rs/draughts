//! Commands around the tables with men only; `men help` lists them.

use men::ask::Search;
use men::dense::Numbering;
use men::pack;
use men::parts::{Division, Part};
use men::pass::{Cut, Known, Pair, Pass, Progress};
use men::stand::Stand;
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
                     With --parts only these parts of ONE class, in files *.eqm: `--parts all` or `--parts 0-12,15`. A part needs 1.3 GB and the
                     files of everything it leads to; what is there is passed over, and a part that was cut off begins again
men parts CLASS      the parts of a class: positions, which parts each needs, and which are in --men
men plan CLASS       which sessions can build them: --sessions N (5) at a time, --hours H (11), --ns N (3000) of a thread for a position
men time CLASS...    how long that would take on this machine, from one set of men in --every. With --largest as if built in parts, from
                     --count of them (12) or from --parts, and with invented values for all smaller classes, --open (0.3) of them open: needs no files of ours.
                     --count-cells says how much of those a part looks at
men size CLASS...    how many positions that is; a pass takes three bits for each
men check CLASS...   --count random positions of each finished file: its value must follow from the values after one move.
                     With at most 9 pieces also against the published tables
men rows             16-byte records of our collection on stdin: how many with men only and no capture have an exact value, by number of pieces
men ask [CLASS...]   the same for --count of them with --pieces, or of these classes, by search down to the tables that are there, and what it costs
Options: --tables DIR (published files), --men DIR (our files), --border N (9: the published tables answer up to so many pieces),
         --largest N (2000: million positions in a part, the same for all parts of a class), --plies N (2: moves searched after a man became a king), --threads N (4), --hours H, --every N (400), --count N (1000000),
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
    count: Option<usize>,
    pieces: u32,
    nodes: u64,
    seconds: f64,
    huge: bool,
    parts: Option<String>,
    largest: Option<f64>,
    sessions: usize,
    ns: f64,
    open: f64,
    count_cells: bool,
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
        count: None,
        pieces: 10,
        nodes: 3_000_000,
        seconds: 60.0,
        huge: false,
        parts: None,
        largest: None,
        sessions: 5,
        ns: 3000.0,
        open: 0.3,
        count_cells: false,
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
            "--count" => o.count = Some(value()?.parse()?),
            "--pieces" => o.pieces = value()?.parse()?,
            "--nodes" => o.nodes = value()?.parse()?,
            "--seconds" => o.seconds = value()?.parse()?,
            "--huge" => o.huge = true,
            "--parts" => o.parts = Some(value()?),
            "--largest" => o.largest = Some(value()?.parse()?),
            "--sessions" => o.sessions = value()?.parse::<usize>()?.max(1),
            "--ns" => o.ns = value()?.parse()?,
            "--open" => o.open = value()?.parse()?,
            "--count-cells" => o.count_cells = true,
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
        Ok(Known { below, ours: self.ours()?, border: self.border, plies: self.plies, stand: None })
    }

    fn ours(&self) -> Result<Option<Solved>> {
        let Some(folder) = &self.men else { return Ok(None) };
        let some = std::fs::read_dir(folder)?.flatten().any(|f| f.path().extension().is_some_and(|e| e == "eq2" || e == "eqm"));
        let open = if self.parts.is_some() { Solved::open_some } else { Solved::open_all };
        Ok(if some { Some(open(std::slice::from_ref(folder), Memory::Shared, 1)?) } else { None })
    }

    /// The one class of the command, cut into parts.
    fn division(&self) -> Result<Division> {
        match self.classes()?[..] {
            [(own, enemy)] => Ok(Division::new(own, enemy, (1e6 * self.largest.unwrap_or(2000.0)) as u64)),
            _ => Err("parts are those of one class".into()),
        }
    }

    /// The parts that were asked for, in the order in which they are built.
    fn chosen(&self, division: &Division) -> Result<Vec<usize>> {
        let text = self.parts.as_deref().unwrap_or("all");
        if text == "all" {
            return Ok((0..division.len()).collect());
        }
        let mut list = Vec::new();
        for range in text.split(',') {
            let (from, to) = range.split_once('-').unwrap_or((range, range));
            let (from, to): (usize, usize) = (from.trim().parse()?, to.trim().parse()?);
            if from > to || to >= division.len() {
                return Err(format!("--parts {range}: {} has the parts 0 to {}", self.words[1], division.len() - 1).into());
            }
            list.extend(from..=to);
        }
        list.sort_unstable();
        list.dedup();
        Ok(list)
    }

    /// An error unless every smaller class that captures can lead to is whole. A class that is not there would make values vaguer,
    /// and a file that was cut off would stop the program after hours.
    fn smaller(&self, own: u32, enemy: u32, known: &Known) -> Result<()> {
        let few = (2..=self.border.min(8)).flat_map(Class::all).filter(|c| c.w + c.x <= 6 && c.b + c.y <= 6);
        // With 9 pieces not all classes are published, but those with men only are.
        let nine = (3..=6).filter(|_| self.border >= 9).map(|w| Class { w, x: 0, b: 9 - w, y: 0 });
        if let Some(class) = few.chain(nine).find(|c| !known.below.has(c)) {
            return Err(format!("{}: the published table {class} is missing", self.tables.display()).into());
        }
        let ours = known.ours.as_ref();
        let pairs = (1..=own).flat_map(|w| (1..=enemy).map(move |b| (w, b))).filter(|&p| p != (own, enemy));
        for (w, b) in pairs.flat_map(|(w, b)| [(w, b), (b, w)]).filter(|&(w, b)| !self.published(w, b) && (w, b) != (enemy, own))
        {
            let class = Class { w, x: 0, b, y: 0 };
            let ours = ours.filter(|o| o.has(&class)).ok_or_else(|| format!("{own}v{enemy} needs the files of {class}"))?;
            if let Some(split) = ours.split(&class) {
                split.whole().map_err(|e| format!("{own}v{enemy} needs all of a smaller class. {e}"))?;
            }
            ours.check(&class)?;
        }
        Ok(())
    }
}

fn main() -> std::process::ExitCode {
    let done = options().and_then(|o| match o.words.first().map(String::as_str) {
        Some("build") if o.parts.is_some() => build_parts(&o),
        Some("build") => build(&o),
        Some("parts") => parts(&o),
        Some("plan") => plan(&o),
        Some("time") if o.largest.is_some() || o.parts.is_some() => time_parts(&o),
        Some("time") => time(&o),
        Some("size") => {
            o.classes()?.into_iter().for_each(|(own, enemy)| println!("{own}v{enemy}: {} positions", positions(own, enemy)));
            Ok(true)
        }
        Some("check") if o.parts.is_some() => check_parts(&o),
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
        let there = |w, b| known.ours.as_ref().is_some_and(|o| o.split(&Class { w, x: 0, b, y: 0 }).is_some());
        if paths.iter().all(|p| p.exists()) || there(own, enemy) && there(enemy, own) {
            println!("{own}v{enemy}: there");
            continue;
        }
        if there(own, enemy) || there(enemy, own) {
            return Err(format!("{own}v{enemy}: one of its two classes is there in parts, the other is not").into());
        }
        known.ours = o.ours()?;
        o.smaller(own, enemy, &known)?;
        let begun = Instant::now();
        let pass_file = folder.join(format!("{own}v{enemy}.pass"));
        let mut pair = Pair::new(own, enemy);
        let mut progress = if pass_file.exists() { Progress::load(&known, &mut pair, &pass_file)? } else { Progress::new(&pair) };
        let from = progress.levels;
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

/// Builds some parts of a class. Each is written when it is done, so a session that goes on finds them and does the rest.
fn build_parts(o: &Options) -> Result<bool> {
    let folder = o.men.as_deref().ok_or("--men says where the files go")?;
    std::fs::create_dir_all(folder)?;
    let until = o.hours.map(|h| Instant::now() + Duration::from_secs_f64(3600.0 * h.max(0.0)));
    let (division, name) = (o.division()?, &o.words[1]);
    let chosen = o.chosen(&division)?;
    // A session that was killed between the two files of a part: one alone is made again.
    for files in chosen.iter().map(|&part| division.files(part, folder)).filter(|f| !f.iter().all(|f| f.exists())) {
        files.iter().filter(|f| f.exists()).try_for_each(std::fs::remove_file)?;
    }
    let mut known = o.known()?;
    let (own, enemy) = (division.own, division.enemy);
    if names(own, enemy).iter().any(|n| folder.join(n).exists()) {
        return Err(format!("{name} is there in one file, and parts of it would be a second one").into());
    }
    o.smaller(own, enemy, &known)?;
    division.agrees(&known)?;
    division.undamaged(&known)?;
    let todo: Vec<usize> = chosen.iter().copied().filter(|&i| !division.files(i, folder).iter().all(|f| f.exists())).collect();
    println!(
        "{name}: {} of its {} parts to build, {} of them are there",
        chosen.len(),
        division.len(),
        chosen.len() - todo.len()
    );
    // Before the first hour of work, not after it.
    for &part in &todo {
        let here = |need: &usize| todo.contains(need) && *need < part;
        if !division.needs(part).iter().all(here) {
            let later: Vec<usize> = division.needs(part).into_iter().filter(|i| !here(i)).collect();
            division.there(part, &later, known.ours.as_ref())?;
        }
    }
    let (mut pace, mut sums) = (None::<f64>, [0u64; 6]);
    for &part in &todo {
        let positions = division.sizes[part] as f64;
        // At the slowest pace so far, with a tenth to spare.
        let needed = Duration::from_secs_f64(1.1 * pace.unwrap_or(0.0) * positions);
        if until.is_some_and(|until| Instant::now() + needed >= until) {
            println!("{name}: stopped before part {part}");
            return Ok(false);
        }
        let begun = Instant::now();
        let Some(done) = (Part { known: &known, division: &division, part, every: 1 }).run(o.threads, until, 0.0) else {
            println!("{name}: stopped within part {part}, which has to begin again");
            return Ok(false);
        };
        let pass = begun.elapsed().as_secs_f64();
        let sizes = done.write(&known, &division, part, folder, o.threads)?;
        let seconds = begun.elapsed().as_secs_f64();
        let paths = division.files(part, folder);
        match &mut known.ours {
            Some(ours) => paths.iter().try_for_each(|p| ours.add(p))?,
            None => known.ours = Some(Solved::open_some(&[folder.to_path_buf()], Memory::Shared, 1)?),
        }
        pace = Some(pace.unwrap_or(0.0).max(seconds / positions));
        let tally = done.tallies.iter().fold([0; 6], |sum, t| std::array::from_fn(|i| sum[i] + t[i]));
        sums = std::array::from_fn(|i| sums[i] + tally[i]);
        let bytes: u64 = sizes.iter().sum();
        println!(
            "  {name} part {part}: {positions} positions, {pass:.0} s and {:.0} s for the files, {:.0} ns of a thread each; {bytes} bytes, {:.3} bits a position; {}",
            seconds - pass,
            1e9 * seconds * o.threads as f64 / positions,
            8.0 * bytes as f64 / positions,
            shares(&tally)
        );
    }
    println!("{name}: all {} parts are there; those of now: {}", chosen.len(), shares(&sums));
    Ok(true)
}

/// Numbers as `0-3,7`.
fn ranges(list: &[usize]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &i in list {
        match runs.last_mut() {
            Some(run) if run.1 + 1 == i => run.1 = i,
            _ => runs.push((i, i)),
        }
    }
    let text = |&(from, to): &(usize, usize)| if from == to { from.to_string() } else { format!("{from}-{to}") };
    runs.iter().map(text).collect::<Vec<String>>().join(",")
}

fn parts(o: &Options) -> Result<bool> {
    let division = o.division()?;
    for part in 0..division.len() {
        let size = division.sizes[part];
        let there = o.men.as_ref().is_some_and(|folder| division.files(part, folder).iter().all(|f| f.exists()));
        println!(
            "{part}: {size} positions, {:.2} GB, needs {}{}",
            size as f64 * 8.0 / 21.0 / 1e9,
            if part == 0 { "no other part".into() } else { ranges(&division.needs(part)) },
            if there { ", there" } else { "" }
        );
    }
    println!("{}: {} parts, {} positions", o.words[1], division.len(), division.sizes.iter().sum::<u64>());
    Ok(true)
}

/// Rounds of sessions that run side by side and see only what earlier rounds made. What is in --men is taken as done.
fn plan(o: &Options) -> Result<bool> {
    let division = o.division()?;
    let hours = |part: usize| division.sizes[part] as f64 * o.ns * 1e-9 / o.threads as f64 / 3600.0;
    let room = o.hours.unwrap_or(11.0);
    let mut done: Vec<bool> = (0..division.len())
        .map(|i| o.men.as_ref().is_some_and(|folder| division.files(i, folder).iter().all(|f| f.exists())))
        .collect();
    if let Some(part) = (0..division.len()).find(|&i| hours(i) > room) {
        return Err(format!("part {part} alone takes {:.1} hours", hours(part)).into());
    }
    let needs: Vec<Vec<usize>> = (0..division.len()).map(|i| division.needs(i)).collect();
    let (mut round, mut sessions, mut sum) = (0, 0, 0.0);
    while done.contains(&false) {
        round += 1;
        // A part goes to the session that has what it needs. If nobody has to have anything, it goes to the one that got the part before
        // it, until that has `full` hours: of several limits the one that gives this round the most work.
        let assign = |full: f64| {
            let (mut loads, mut lists) = (vec![0.0; o.sessions], vec![Vec::new(); o.sessions]);
            let (mut by, mut latest) = (vec![None; division.len()], 0);
            for part in (0..division.len()).filter(|&i| !done[i]) {
                let needs = &needs[part];
                let fits = |s: &usize| loads[*s] + hours(part) <= room && needs.iter().all(|&i| done[i] || by[i] == Some(*s));
                let free = needs.iter().all(|&i| done[i]);
                let least = (0..o.sessions).filter(fits).min_by(|&a, &b| loads[a].total_cmp(&loads[b]));
                let session = if free && loads[latest] < full && fits(&latest) { Some(latest) } else { least };
                let Some(session) = session else { continue };
                loads[session] += hours(part);
                lists[session].push(part);
                (by[part], latest) = (Some(session), session);
            }
            (lists, loads)
        };
        let rounds = (0..=20).map(|i| assign(room * i as f64 / 20.0));
        let (lists, loads) = rounds.max_by(|a, b| a.1.iter().sum::<f64>().total_cmp(&b.1.iter().sum())).unwrap();
        for (list, load) in lists.iter().zip(&loads).filter(|(list, _)| !list.is_empty()) {
            println!("round {round}: --parts {}   {load:.1} hours", ranges(list));
            list.iter().for_each(|&i| done[i] = true);
            (sessions, sum) = (sessions + 1, sum + load);
        }
    }
    println!("{}: {round} rounds, {sessions} sessions, {sum:.0} hours at {} ns of a thread for a position", o.words[1], o.ns);
    Ok(true)
}

fn time_parts(o: &Options) -> Result<bool> {
    let folder = std::env::temp_dir().join(format!("men-stand-{}", std::process::id()));
    let stand = Stand::new(&folder, o.open, o.count_cells, o.threads)?;
    std::fs::remove_dir_all(&folder)?;
    let known = Known { ours: None, stand: Some(stand), ..o.known()? };
    let division = o.division()?;
    // Parts at even distances, each for the positions around it.
    let wanted = o.count.unwrap_or(12).clamp(1, division.len());
    let whole: u64 = division.sizes.iter().sum();
    let (mut seconds, mut positions, mut quiet) = (0.0, 0, 0);
    let mut sum = 0;
    let add = |size: &u64| {
        sum += size;
        sum
    };
    let ends: Vec<u64> = division.sizes.iter().map(add).collect();
    let mut some: Vec<usize> =
        (0..wanted as u64).map(|i| ends.partition_point(|&end| end <= (2 * i + 1) * (whole / (2 * wanted as u64)))).collect();
    some.dedup();
    if o.parts.is_some() {
        some = o.chosen(&division)?;
    }
    for part in some {
        let size = &division.sizes[part];
        let done = Part { known: &known, division: &division, part, every: o.every }.run(o.threads, None, o.open).unwrap();
        let took = done.busy * o.every as f64;
        let calm = done.tallies.iter().flatten().sum::<u64>() * o.every as u64;
        println!(
            "  part {part}: {size} positions, {:.1}% with a move and no capture, {:.0} ns of a thread a position",
            100.0 * calm as f64 / *size as f64,
            1e9 * took / *size as f64
        );
        (seconds, positions, quiet) = (seconds + took, positions + size, quiet + calm);
    }
    println!(
        "{}: {whole} positions in {} parts, {:.1}% with a move and no capture, about {:.0} hours and {:.0} ns of a thread a position without the files",
        o.words[1],
        division.len(),
        100.0 * quiet as f64 / positions as f64,
        seconds / positions as f64 * whole as f64 / o.threads as f64 / 3600.0,
        1e9 * seconds / positions as f64
    );
    if o.count_cells {
        cells(&known.stand.unwrap());
    }
    Ok(true)
}

/// Which share of the lookups goes to how large a part of the finished classes: the cells asked for most often for their size come first.
fn cells(stand: &Stand) {
    let mut asked = stand.asked();
    asked.sort_by(|a, b| (b.2 as f64 / b.1 as f64).total_cmp(&(a.2 as f64 / a.1 as f64)));
    let all: u64 = asked.iter().map(|a| a.2).sum();
    let (mut positions, mut seen) = (0, 0);
    let mut marks = [0.5, 0.8, 0.9, 0.95, 0.99, 0.999, 0.9999, 1.0].iter().peekable();
    for (_, size, n) in &asked {
        (positions, seen) = (positions + size, seen + n);
        while marks.next_if(|&&m| seen as f64 >= m * all as f64).is_some_and(|m| {
            println!(
                "  {:.2}% of {all} lookups in {:.1} billion positions, {:.1} GB at 0.3 bits",
                100.0 * m,
                positions as f64 / 1e9,
                positions as f64 * 0.3 / 8e9
            );
            true
        }) {}
    }
}

/// The check of some parts: what they lead to has to be there, nothing else of the class.
fn check_parts(o: &Options) -> Result<bool> {
    let (known, division) = (o.known()?, o.division()?);
    let ours = known.ours.as_ref().ok_or("no files in --men")?;
    o.smaller(division.own, division.enemy, &known)?;
    division.agrees(&known)?;
    let none = Pair { tables: vec![] };
    let pass = Pass { known: &known, pair: &none, every: 1 };
    let chosen = o.chosen(&division)?;
    for &part in &chosen {
        division.there(part, &[part], Some(ours))?;
        division.ready(part, Some(ours))?;
    }
    division.undamaged(&known)?;
    let count = o.count.unwrap_or(1_000_000) / chosen.len().max(1);
    let (next, sums) = (AtomicUsize::new(0), Mutex::new([0u64; 2]));
    std::thread::scope(|scope| {
        for _ in 0..o.threads {
            scope.spawn(|| {
                let mut n = [0; 2];
                while let Some(&part) = chosen.get(next.fetch_add(1, Relaxed)) {
                    division.draw(part, count, &mut Random::new(part as u64 + 1), |p| {
                        n[0] += 1;
                        n[1] += (pass.follows(p) != ours.stored(p)) as u64;
                    });
                }
                sums.lock().unwrap().iter_mut().zip(n).for_each(|(sum, n)| *sum += n);
            });
        }
    });
    let [quiet, wrong] = sums.into_inner()?;
    println!(
        "{} parts {}: {quiet} random positions without a capture, {wrong} do not follow from their moves",
        o.words[1],
        ranges(&chosen)
    );
    if wrong > 0 { Err(format!("{wrong} positions are wrong").into()) } else { Ok(true) }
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
        ours.check(&class)?;
        let drawer = Drawer::new(&class);
        // Quiet positions, others than the file says, exact in both, contradictions.
        let sums = Mutex::new([0u64; 4]);
        std::thread::scope(|scope| {
            for thread in 0..o.threads {
                let (sums, drawer, pass, known) = (&sums, &drawer, &pass, &known);
                scope.spawn(move || {
                    let (mut random, mut n) = (Random::new(thread as u64 + 1), [0u64; 4]);
                    for _ in 0..o.count.unwrap_or(1_000_000) / o.threads {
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
    let count = o.count.unwrap_or(1_000_000);
    let name = if classes.is_empty() { format!("{} pieces", o.pieces) } else { o.words[1..].join(" ") };
    let chosen: Vec<&(Pos, i16)> = all.iter().step_by((all.len() / count.max(1)).max(1)).take(count).collect();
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
