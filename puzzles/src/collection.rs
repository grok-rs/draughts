//! The collection: a file with one puzzle on each line, as JSON. It only grows, line by line, so that a run can stop at
//! any moment and another can go on.

use crate::compose::{End, Puzzle, Strike, beauty, from_corner, main_strike, opens, strike};
use crate::json::Json;
use crate::offer::is_name;
use crate::solve::{Quick, Step, replay};
use crate::types::{ALL, Type, Types};
use crate::zugzwang::differ;
use crate::{position, texts};
use shashki::bitboard::{Bits, FILE_OF, RANK_OF};
use shashki::{Board, Color, Move, Position};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::hash::{Hash, Hasher};
use std::io::{ErrorKind, Read, Write};

/// So many variations of one idea, and so many puzzles with one strike.
const VARIATIONS: usize = 3;
/// So many puzzles may end on the same board. Without a limit 115 of 1,281 ended with one and the same.
const ENDINGS: usize = 10;
/// So many moves may begin when Black has a single piece left. More of them are technique, which every such end repeats.
const CHASE: usize = 2;
/// A puzzle on a full board that is hard for people: this rating, so many pieces, and sides that differ by no more than this.
const HARD: u32 = 2_100;
pub const FULL: u32 = 12;
const UNEVEN: u32 = 2;
/// More than this share of the collection should not have the type, although it is what the composer likes to make.
const CEILINGS: [(Type, f64); 5] =
    [(Type::Lock, 0.25), (Type::InFlight, 0.4), (Type::LastStep, 0.4), (Type::BigStrike, 0.4), (Type::Loop, 0.25)];
/// The same for strikes that begin on h6, and for the shortest puzzles, which are for beginners.
const CORNERS: f64 = 0.15;
const SHORT: f64 = 0.15;
/// How a solution ends, by its name in the file.
const ENDS: [(End, &str); 3] = [(End::Taken, "taken"), (End::Locked, "locked"), (End::Zugzwang, "zugzwang")];
/// How a line begins.
const BEGIN: &str = "{\"id\":\"";

/// The fields that a puzzle has by itself. The collection adds the others.
pub fn fields(p: &Puzzle) -> String {
    let list = |items: Vec<&str>| format!("[\"{}\"]", items.join("\",\""));
    let (white, black, kings) = (p.board.white, p.board.black, p.board.kings);
    let last = position(&p.line[p.line.len() - 1].middle(), Color::Black);
    let answer = |&(black, white)| format!("\"{}\":\"{}\"", last.move_text(black), last.make(black).move_text(white));
    let answers = p.answers.iter().map(answer).collect::<Vec<_>>().join(",");
    format!(
        "\"fen\":\"{}\",\"moves\":{},\"end\":\"{}\",{}\"types\":{},\"white\":{},\"black\":{},\"kings\":[{},{}],\
         \"crowned\":[{},{}],\"length\":{},\"proof\":{},\"score\":{:.1}",
        position(&p.board, Color::White),
        list(texts(p).iter().map(|s| s.as_str()).collect()),
        ENDS.iter().find(|x| x.0 == p.end).expect("all are there").1,
        if answers.is_empty() { String::new() } else { format!("\"answers\":{{{answers}}},") },
        list(p.story.types.names().collect()),
        white.count_ones(),
        black.count_ones(),
        (white & kings).count_ones(),
        (black & kings).count_ones(),
        p.story.crowned[0],
        p.story.crowned[1],
        p.line.len(),
        p.proof,
        beauty(p),
    )
}

/// A line of the file.
#[derive(Clone)]
pub struct Entry {
    pub id: String,
    pub puzzle: Puzzle,
    pub rating: Option<u32>,
    pub family: u32,
    /// Fit for the shelf of the best: it begins without a capture and with a choice, the sides are nearly even, and when
    /// it came nothing like it was there. The others are for practice.
    pub best: bool,
    /// Who offered it, a name on GitHub, if somebody did and wants to be named.
    pub by: Option<String>,
}

impl Entry {
    /// Reads a line. What the board and the moves tell has to be right, or it is no puzzle; for the rest see `check`.
    pub fn read(text: &str) -> Option<Entry> {
        let json = Json::read(text)?;
        let board = json.get("fen")?.text()?.parse::<Position>().ok()?.board;
        let moves = json.get("moves")?.list()?.iter().map(Json::text).collect::<Option<Vec<_>>>()?;
        let mut puzzle = Puzzle::new(replay(&board, moves)?);
        ENDS.iter().find(|x| x.0 == puzzle.end && json.get("end").and_then(Json::text) == Some(x.1))?;
        if json.get("types")?.list()?.iter().any(|t| t.text().and_then(Types::named) == Some(Types::of(&[Type::Mutual]))) {
            puzzle.story.types.0 |= Types::of(&[Type::Mutual]).0;
        }
        let last = position(&puzzle.line[puzzle.line.len() - 1].middle(), Color::Black);
        if let Some(Json::Map(answers)) = json.get("answers") {
            for (black, white) in answers {
                let black = last.parse_move(black).ok()?;
                puzzle.answers.push((black, last.make(black).parse_move(white.text()?).ok()?));
            }
        }
        let is_answered = |m: &Move| puzzle.answers.iter().filter(|a| a.0 == *m).count() == 1;
        if puzzle.answers.len() != last.legal_moves().len() || !last.legal_moves().iter().all(is_answered) {
            return None;
        }
        puzzle.proof = json.get("proof")?.number()? as usize;
        Some(Entry {
            id: json.get("id")?.text()?.into(),
            puzzle,
            rating: json.get("rating").and_then(Json::number).map(|r| r as u32),
            family: json.get("family")?.number()? as u32,
            best: json.get("best") == Some(&Json::Word("true".into())),
            by: match json.get("by") {
                None => None,
                Some(name) => Some(name.text().filter(|t| is_name(t))?.into()),
            },
        })
    }
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{BEGIN}{}\",{}", self.id, fields(&self.puzzle))?;
        if let Some(rating) = self.rating {
            write!(f, ",\"rating\":{rating}")?;
        }
        write!(f, ",\"family\":{}{}", self.family, if self.best { ",\"best\":true" } else { "" })?;
        if let Some(by) = &self.by {
            write!(f, ",\"by\":\"{by}\"")?;
        }
        write!(f, "}}")
    }
}

/// Whether it is one for beginners. After a solution that stops early the solver still has to see why it wins.
pub fn is_short(line: &[Step]) -> bool {
    line.len() < 4 && line[line.len() - 1].replies == 0
}

/// Whether it is hard, full and even.
pub fn is_hard(p: &Puzzle, rating: u32) -> bool {
    why_easy(p, rating).is_none()
}

/// What it lacks for that.
pub fn why_easy(p: &Puzzle, rating: u32) -> Option<String> {
    let (white, black) = (p.board.white.count_ones(), p.board.black.count_ones());
    if rating < HARD {
        Some(format!("less than {HARD}"))
    } else if white + black < FULL {
        Some(format!("but fewer than {FULL} pieces"))
    } else {
        (white.abs_diff(black) > UNEVEN).then(|| format!("but the sides differ by more than {UNEVEN} pieces"))
    }
}

/// Whether it drags on against the last piece.
fn is_chase(line: &[Step]) -> bool {
    line.iter().filter(|s| s.before.black.count_ones() == 1).count() > CHASE
}

/// The last board.
fn ending(line: &[Step]) -> Board {
    line[line.len() - 1].middle()
}

/// White moves by origin and destination, with what they take.
type Moves = Vec<(usize, u32)>;

/// Why a puzzle finds no place.
#[derive(Debug, PartialEq)]
pub enum Refusal {
    /// The same puzzle is there, perhaps with other pieces around it.
    Same(String),
    /// The same one is there, shifted or mirrored.
    Copy(String),
    /// It is what is left of that one after some moves.
    Part(String),
    /// One like it is there, and its family is full or has all that this one shows.
    Like(String),
    Strike,
    Ending,
    Chase,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refusal::Same(id) => write!(f, "the same as {id}"),
            Refusal::Copy(id) => write!(f, "{id} shifted or mirrored"),
            Refusal::Part(id) => write!(f, "a part of {id}"),
            Refusal::Like(id) => write!(f, "too much like {id}"),
            Refusal::Strike => write!(f, "{VARIATIONS} others have the same strike"),
            Refusal::Ending => write!(f, "{ENDINGS} others end on the same board"),
            Refusal::Chase => write!(f, "more than {CHASE} moves against the last piece"),
        }
    }
}

/// What tells one puzzle from another.
struct Idea {
    id: String,
    board: Board,
    /// The white moves up to the strike, by origin and destination. What comes later is often the same technique.
    moves: Moves,
    /// The last three, or all of them if there are no more.
    last: Moves,
    strike: Option<Strike>,
    /// The last board, if Black still has moves there.
    end: Option<Board>,
}

impl Idea {
    fn of(id: &str, p: &Puzzle) -> Idea {
        let moves = |line: &[Step]| line.iter().map(|s| (s.white.from_to(), s.white.captured())).collect();
        let last = p.line[p.line.len() - 1];
        Idea {
            id: id.into(),
            board: p.board,
            moves: moves(&p.line[..=strike(&p.line)]),
            last: moves(&p.line[p.line.len().saturating_sub(3)..]),
            strike: main_strike(&p.line),
            end: (last.replies > 0).then(|| ending(&p.line)),
        }
    }

    /// Whether it is the same puzzle, perhaps with other pieces around it.
    fn same(&self, other: &Idea) -> bool {
        self.board == other.board || self.moves == other.moves && self.last == other.last
    }

    /// Whether two puzzles are the same thing in different clothes: the same strike of three or more, the same
    /// last three moves, nearly the same board at the start or at a calm end, or three of four moves in common. (With three of five, which is right for
    /// some hundreds, a collection of 2,500 turned away nine of ten new puzzles.)
    fn alike(&self, other: &Idea) -> bool {
        let common = self.moves.iter().filter(|m| other.moves.iter().any(|o| o.0 == m.0)).count();
        self.strike == other.strike && self.strike.is_some_and(|s| s.0.count_ones() >= 3)
            || self.last == other.last
            || differ(&self.board, &other.board) <= 4.max(self.board.piece_count().min(other.board.piece_count()) / 3)
            || self.end.zip(other.end).is_some_and(|(a, b)| differ(&a, &b) <= 4)
            || common >= 2 && 4 * common >= 3 * self.moves.len().max(other.moves.len())
    }
}

/// The white moves of an idea as a picture that can lie anywhere on the board: the origin, the destination and what is taken,
/// counted from the left and the lower edge of all of them, or from the right one if that comes first. Men go on in the same way in
/// both, so what is won by the same picture is the same puzzle.
type Shape = Vec<Vec<(u32, u32)>>;

fn shape(idea: &Idea) -> Shape {
    let place = |s: u32| (FILE_OF[s as usize] as u32, RANK_OF[s as usize] as u32);
    let squares = |&(from_to, taken): &(usize, u32)| {
        let ends = [from_to as u32 / 32, from_to as u32 % 32];
        ends.into_iter().chain(Bits(taken)).map(place).collect::<Vec<_>>()
    };
    let moves: Shape = idea.moves.iter().chain(&idea.last).map(squares).collect();
    let all = || moves.iter().flatten();
    let edge = |x: Option<u32>| x.expect("a move");
    let (left, right) = (edge(all().map(|p| p.0).min()), edge(all().map(|p| p.0).max()));
    let low = edge(all().map(|p| p.1).min());
    let laid = |file: &dyn Fn(u32) -> u32| -> Shape {
        let lay = |m: &Vec<(u32, u32)>| {
            let mut m: Vec<_> = m.iter().map(|p| (file(p.0), p.1 - low)).collect();
            m[2..].sort_unstable();
            m
        };
        moves.iter().map(lay).collect()
    };
    laid(&|x| x - left).min(laid(&|x| right - x))
}

#[derive(Default)]
struct Family {
    members: Vec<Idea>,
    /// The types of all of them.
    types: Types,
}

pub struct Collection {
    /// `None` if it is only looked at.
    file: Option<File>,
    families: BTreeMap<u32, Family>,
    ids: HashSet<String>,
    /// The highest number in the file.
    number: u32,
    /// How many families have each type. Variations count once.
    pub counts: [usize; ALL.len()],
    pub puzzles: usize,
    /// How many have each main strike.
    pub strikes: HashMap<Strike, usize>,
    /// How many have each last board.
    endings: HashMap<Board, usize>,
    corners: usize,
    short: usize,
    /// The puzzle with each shape, and the one that comes by each board after its first.
    shapes: HashMap<Shape, String>,
    parts: HashMap<Board, String>,
    /// The puzzle that begins with each board.
    boards: HashMap<Board, String>,
}

impl Collection {
    /// Opens a file and reads what is in it. Nobody else can open it until this one is gone: two programs that write to
    /// one file would not see each other's puzzles. Half a line, left by a program that was stopped, goes.
    pub fn open(path: &str) -> Result<Collection, String> {
        let wrong = |e: std::io::Error| format!("{path}: {e}");
        let mut file = OpenOptions::new().read(true).append(true).create(true).open(path).map_err(wrong)?;
        // Where files cannot be locked there is no such help.
        if let Err(TryLockError::WouldBlock) = file.try_lock() {
            return Err(format!("{path}: another program is writing to it"));
        }
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(wrong)?;
        let (own, length) = entries(path, &text)?;
        if length < text.len() {
            eprintln!("{path}: the last line is cut off, and goes");
            file.set_len(length as u64).map_err(wrong)?;
        } else if !text.is_empty() && !text.ends_with('\n') {
            file.write_all(b"\n").map_err(wrong)?;
        }
        Ok(Collection::of(Some(file), &own))
    }

    /// Reads what is in a file, and leaves it as it is.
    pub fn look(path: &str) -> Result<Collection, String> {
        Ok(Collection::of(None, &read(path)?))
    }

    /// With these puzzles, and in no file if there is none.
    pub fn of(file: Option<File>, own: &[Entry]) -> Collection {
        let mut c = Collection {
            file,
            families: BTreeMap::new(),
            ids: HashSet::new(),
            number: 0,
            counts: [0; ALL.len()],
            puzzles: 0,
            strikes: HashMap::new(),
            endings: HashMap::new(),
            corners: 0,
            short: 0,
            shapes: HashMap::new(),
            parts: HashMap::new(),
            boards: HashMap::new(),
        };
        own.iter().for_each(|e| c.count(e));
        c
    }

    pub fn count(&mut self, e: &Entry) {
        let p = &e.puzzle;
        self.ids.insert(e.id.clone());
        self.number = self.number.max(e.id.parse().unwrap_or(0));
        self.puzzles += 1;
        self.corners += from_corner(&p.line) as usize;
        self.short += is_short(&p.line) as usize;
        *self.endings.entry(ending(&p.line)).or_default() += 1;
        let (f, idea) = (self.families.entry(e.family).or_default(), Idea::of(&e.id, p));
        for (t, _) in ALL {
            self.counts[*t as usize] += (p.story.types.has(*t) && !f.types.has(*t)) as usize;
        }
        f.types.0 |= p.story.types.0;
        self.shapes.entry(shape(&idea)).or_insert_with(|| e.id.clone());
        self.boards.entry(p.board).or_insert_with(|| e.id.clone());
        for s in &p.line[1..] {
            self.parts.entry(s.before).or_insert_with(|| e.id.clone());
        }
        if let Some(strike) = idea.strike {
            *self.strikes.entry(strike).or_default() += 1;
        }
        f.members.push(idea);
    }

    /// Counts a puzzle as if it were there, also if there is no place for it: somebody has accepted it.
    pub fn accept(&mut self, puzzle: Puzzle, id: String) {
        let next = self.families.last_key_value().map_or(1, |(last, _)| last + 1);
        let family = self.place(&puzzle).map_or(next, |x| x.0);
        self.count(&Entry { id, puzzle, rating: None, family, best: false, by: None });
    }

    /// The families with each of these types at once.
    pub fn with(&self, types: Types) -> usize {
        if types.0.is_power_of_two() {
            return self.counts[types.0.trailing_zeros() as usize];
        }
        self.families.values().filter(|f| f.types.has_all(types)).count()
    }

    /// Types of which there is too much.
    pub fn plenty(&self) -> Types {
        let most = |share: f64| (share * self.families.len() as f64) as usize;
        let full = CEILINGS.iter().filter(|(t, share)| self.families.len() >= 20 && self.counts[*t as usize] > most(*share));
        Types(full.fold(0, |set, (t, _)| set | Types::of(&[*t]).0))
    }

    pub fn corners_full(&self) -> bool {
        self.puzzles >= 20 && self.corners as f64 > CORNERS * self.puzzles as f64
    }

    /// Whether there are too many short puzzles for one more.
    pub fn short_full(&self) -> bool {
        self.puzzles >= 20 && self.short as f64 > SHORT * self.puzzles as f64
    }

    /// The family that a puzzle belongs to, if there is a place in it: the first of a family has one, and a variation if
    /// it shows something new, also next to other families that are like it. Whether it is the first comes with it.
    pub fn place(&self, p: &Puzzle) -> Option<(u32, bool)> {
        self.seek(p).ok()
    }

    /// The same, or why there is none. The same puzzle is a better reason than any other.
    pub fn room(&self, p: &Puzzle) -> Result<(u32, bool), Refusal> {
        self.seek(p).map_err(|why| {
            let idea = Idea::of("", p);
            let same = self.families.values().flat_map(|f| &f.members).find(|m| m.same(&idea));
            same.map_or(why, |m| Refusal::Same(m.id.clone()))
        })
    }

    /// The boards on which the puzzles begin.
    pub fn boards(&self) -> impl Iterator<Item = Board> {
        self.boards.keys().copied()
    }

    /// The puzzle that is there already and begins after some moves of this one, with the step where it begins. The longer
    /// one may be the better, so that is for people to say.
    pub fn inside(&self, p: &Puzzle) -> Option<(usize, &str)> {
        p.line.iter().enumerate().skip(1).find_map(|(i, s)| Some((i, self.boards.get(&s.before)?.as_str())))
    }

    fn seek(&self, p: &Puzzle) -> Result<(u32, bool), Refusal> {
        if let Some(id) = self.parts.get(&p.board) {
            return Err(Refusal::Part(id.clone()));
        }
        let idea = Idea::of("", p);
        if let Some(id) = self.shapes.get(&shape(&idea)) {
            return Err(Refusal::Copy(id.clone()));
        }
        if is_chase(&p.line) {
            return Err(Refusal::Chase);
        }
        if self.endings.get(&ending(&p.line)).is_some_and(|n| *n >= ENDINGS) {
            return Err(Refusal::Ending);
        }
        if idea.strike.is_some_and(|s| self.strikes.get(&s).is_some_and(|n| *n >= VARIATIONS)) {
            return Err(Refusal::Strike);
        }
        let mut first = None;
        for (&number, f) in &self.families {
            let Some(near) = f.members.iter().find(|m| m.alike(&idea)) else { continue };
            if f.members.len() >= VARIATIONS || f.types.has_all(p.story.types) || f.members.iter().any(|m| m.same(&idea)) {
                return Err(Refusal::Like(near.id.clone()));
            }
            first = first.or(Some(number));
        }
        let next = self.families.last_key_value().map_or(1, |(last, _)| last + 1);
        Ok((first.unwrap_or(next), first.is_none()))
    }

    /// The line for a puzzle, if there is a place for it.
    pub fn entry(&self, puzzle: Puzzle, rating: Option<u32>, id: String) -> Option<Entry> {
        let (family, first) = self.place(&puzzle)?;
        let best = first && opens(&puzzle) && puzzle.board.white.count_ones().abs_diff(puzzle.board.black.count_ones()) <= 2;
        Some(Entry { id, puzzle, rating, family, best, by: None })
    }

    /// Writes a new puzzle to the file, if there is a place for it. It has a name made from the board; only `join` gives
    /// numbers.
    pub fn add(&mut self, puzzle: Puzzle, rating: Option<u32>) -> std::io::Result<bool> {
        let name = self.name(&puzzle.board);
        let Some(e) = self.entry(puzzle, rating, name) else { return Ok(false) };
        self.file.as_mut().ok_or(ErrorKind::ReadOnlyFilesystem)?.write_all(format!("{e}\n").as_bytes())?;
        self.count(&e);
        Ok(true)
    }

    /// Six digits of a hash, or more if they are taken or look like a number.
    fn name(&self, b: &Board) -> String {
        let mut hash = Quick::default();
        b.hash(&mut hash);
        let digits = format!("{:016x}", hash.finish());
        let is_free = |name: &&str| !self.ids.contains(*name) && name.parse::<u32>().is_err();
        (6..=16).map(|n| &digits[..n]).find(is_free).unwrap_or(&digits).into()
    }

    /// Chooses from what a farm has found, and counts it as if it were there. First come the hard ones on full boards, all
    /// that find a place: an easy relative would take it from them. Then every type gets its floor of families,
    /// those types first that have the fewest puzzles to choose from; then up to the ceiling, unless a puzzle has a type of
    /// which there is too much. So nothing is taken for the sake of a type that has reached the ceiling, but such a type
    /// comes along with others.
    fn choose(&mut self, found: &[Entry], floor: usize, ceiling: usize) -> Vec<Entry> {
        // The hard and beautiful ones choose first where only one can have the place, and even forces are worth something.
        let worth = |e: &Entry| beauty(&e.puzzle) + e.rating.unwrap_or(0) as f64 / 40.0 + if e.best { 10.0 } else { 0.0 };
        let mut left: Vec<&Entry> = found.iter().collect();
        left.sort_by_cached_key(|e| (-(1000.0 * worth(e)) as i64, position(&e.puzzle.board, Color::White).to_string()));
        let mut left: Vec<Option<&Entry>> = left.into_iter().map(Some).collect();
        let has = |e: &Option<&Entry>, t: Type| e.is_some_and(|e| e.puzzle.story.types.has(t));
        let mut types: Vec<Type> = ALL.iter().map(|x| x.0).collect();
        types.sort_by_cached_key(|t| left.iter().filter(|e| has(e, *t)).count());
        let mut chosen = Vec::new();
        for place in left.iter_mut().filter(|e| e.is_some_and(|e| is_hard(&e.puzzle, e.rating.unwrap_or(0)))) {
            self.choice(place, &mut chosen);
        }
        for most in [floor, ceiling] {
            for &t in &types {
                for place in left.iter_mut().filter(|e| has(e, t)) {
                    if self.counts[t as usize] >= most {
                        break;
                    }
                    let p = &place.expect("it has the type").puzzle;
                    if most > floor && (p.story.types.0 & self.plenty().0 != 0 || is_short(&p.line) && self.short_full()) {
                        continue;
                    }
                    self.choice(place, &mut chosen);
                }
            }
        }
        chosen
    }

    /// Takes one of those that are left. Whether it finds a place or not, it has had its chance: families only fill up.
    fn choice(&mut self, place: &mut Option<&Entry>, chosen: &mut Vec<Entry>) {
        let e = place.take().expect("it is left");
        if let Some(new) = self.entry(e.puzzle.clone(), e.rating, (self.number + 1).to_string()) {
            let e = Entry { by: e.by.clone(), ..new };
            self.count(&e);
            chosen.push(e);
        }
    }
}

/// The puzzles of a text, and how much of it they take: less than all if a program was stopped in the middle of the last
/// line. A last line that is whole and only has no end counts. Anything else is not ours, and nobody may write over it.
fn entries(path: &str, text: &str) -> Result<(Vec<Entry>, usize), String> {
    let start = text.rfind('\n').map_or(0, |i| i + 1);
    let last = &text[start..];
    let is_cut = Entry::read(last).is_none() && (last.starts_with(BEGIN) || BEGIN.starts_with(last));
    let length = if is_cut { start } else { text.len() };
    let read = |(i, line)| Entry::read(line).ok_or_else(|| format!("{path}, line {}: no puzzle", i + 1));
    Ok((text[..length].lines().enumerate().map(read).collect::<Result<_, _>>()?, length))
}

/// Takes the puzzles of a farm into the collection. `check` proves each again that is chosen, and gives the boards in the
/// proof. Where it says no, the choice is made once more without those puzzles, and `join` returns them.
pub fn join(
    path: &str,
    mut found: Vec<Entry>,
    [floor, ceiling]: [usize; 2],
    mut check: impl FnMut(&[&Puzzle]) -> Vec<Option<usize>>,
) -> Result<(Collection, Vec<Entry>), String> {
    let mut proofs: HashMap<Board, Option<usize>> = HashMap::new();
    let mut wrong = Vec::new();
    loop {
        let mut c = Collection::open(path)?;
        let mut chosen = c.choose(&found, floor, ceiling);
        let new: Vec<&Puzzle> = chosen.iter().map(|e| &e.puzzle).filter(|p| !proofs.contains_key(&p.board)).collect();
        proofs.extend(new.iter().map(|p| p.board).zip(check(&new)));
        if chosen.iter().all(|e| proofs[&e.puzzle.board].is_some()) {
            let mut text = String::new();
            for e in &mut chosen {
                e.puzzle.proof = proofs[&e.puzzle.board].expect("just seen");
                text += &format!("{e}\n");
            }
            c.file.as_mut().expect("it is open").write_all(text.as_bytes()).map_err(|e| format!("{path}: {e}"))?;
            return Ok((c, wrong));
        }
        wrong.extend(found.extract_if(.., |e| proofs.get(&e.puzzle.board) == Some(&None)));
    }
}

/// All puzzles of a file.
pub fn read(path: &str) -> Result<Vec<Entry>, String> {
    Ok(entries(path, &std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The collection that comes with the program.
    const FIRST: &str = include_str!("../collection.jsonl");

    fn entry(line: &str) -> Entry {
        Entry::read(line).unwrap_or_else(|| panic!("no puzzle: {line}"))
    }

    /// What stands in each line is what the program says about it.
    #[test]
    fn every_line_is_what_the_program_says() {
        let mut ids = HashSet::new();
        for (i, line) in FIRST.lines().enumerate() {
            let e = entry(line);
            assert_eq!(e.to_string(), line);
            assert_eq!(e.id, (i + 1).to_string());
            assert!(ids.insert(e.id) && e.rating.is_some() && e.puzzle.proof > 0, "{line}");
        }
    }

    /// The website still reads the first puzzles from a file of its own.
    #[test]
    fn both_files_begin_alike() {
        let Some(Json::List(all)) = Json::read(include_str!("../puzzles.json")) else { panic!("no list") };
        for (old, line) in all.iter().zip(FIRST.lines()) {
            let new = Json::read(line).unwrap();
            assert!(old.get("fen") == new.get("fen") && old.get("moves") == new.get("moves"), "{line}");
        }
    }

    /// A file of its own for a test, which is gone afterwards.
    struct Scratch(String);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            Scratch(std::env::temp_dir().join(format!("puzzles-{}-{name}", std::process::id())).to_str().unwrap().into())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            _ = std::fs::remove_file(&self.0);
        }
    }

    /// Puzzles go to a file, and another run goes on from it, also if the last line was cut off.
    #[test]
    fn a_run_goes_on_from_the_file_of_another() {
        let path = Scratch::new("run");
        let mut out = Collection::open(&path.0).unwrap();
        for line in FIRST.lines().take(30) {
            let p = entry(line).puzzle;
            let new = out.place(&p).is_some();
            assert_eq!(out.add(p.clone(), Some(1500)).unwrap(), new);
            assert!(!out.add(p, None).unwrap(), "twice: {line}");
        }
        assert!(out.puzzles > 20);
        write!(out.file.as_mut().unwrap(), "{{\"id\":\"cut").unwrap();
        assert!(Collection::open(&path.0).is_err_and(|e| e.contains("another program")));
        out.file.as_mut().unwrap().unlock().unwrap();
        assert_eq!(read(&path.0).unwrap().len(), out.puzzles);
        let again = Collection::open(&path.0).unwrap();
        assert_eq!((again.puzzles, again.counts, again.corners), (out.puzzles, out.counts, out.corners));
        let text = std::fs::read_to_string(&path.0).unwrap();
        assert!(text.ends_with("}\n"));
        // Names are no numbers, not even next to puzzles that have some.
        assert!(text.lines().all(|line| entry(line).id.parse::<u32>().is_err()));
    }

    /// An editor may leave out the last line end. That is no reason to lose a puzzle, and a file of another kind stays.
    #[test]
    fn a_last_line_is_not_lost() {
        let path = Scratch::new("last");
        let two = FIRST.lines().take(2).collect::<Vec<_>>().join("\n");
        std::fs::write(&path.0, &two).unwrap();
        assert_eq!(read(&path.0).unwrap().len(), 2);
        assert_eq!(Collection::open(&path.0).unwrap().puzzles, 2);
        assert_eq!(std::fs::read_to_string(&path.0).unwrap(), two + "\n");
        for other in ["[1, 2, 3]", "[1, 2, 3]\n"] {
            std::fs::write(&path.0, other).unwrap();
            assert!(Collection::open(&path.0).is_err() && read(&path.0).is_err());
            assert_eq!(std::fs::read_to_string(&path.0).unwrap(), other);
        }
    }

    /// Also if another family that is like it has a place.
    #[test]
    fn no_board_comes_twice() {
        let path = Scratch::new("twice");
        let mut c = Collection::open(&path.0).unwrap();
        let first = || entry(FIRST.lines().next().unwrap());
        let mut other = first();
        other.puzzle.story.types = Types::default();
        // Its solution stops earlier, so it is another puzzle, and like the first.
        other.puzzle.board = crate::without(&other.puzzle.board, other.puzzle.board.white.trailing_zeros());
        other.puzzle.line.pop();
        c.count(&other);
        assert_eq!(c.place(&first().puzzle), Some((1, false)));
        c.count(&Entry { family: 2, ..first() });
        assert_eq!(c.place(&first().puzzle), None);
    }

    #[test]
    fn a_refusal_names_the_puzzle_that_is_there() {
        let first = || entry(FIRST.lines().next().unwrap());
        let mut c = Collection::of(None, &[first()]);
        assert_eq!(c.room(&first().puzzle), Err(Refusal::Same("1".into())));
        // Also if there is another reason.
        c.strikes.insert(main_strike(&first().puzzle.line).unwrap(), VARIATIONS);
        assert_eq!(c.room(&first().puzzle), Err(Refusal::Same("1".into())));
        assert!(c.add(entry(FIRST.lines().nth(1).unwrap()).puzzle, None).is_err(), "there is no file");
    }

    /// Puzzles that begin somewhere in one of the collection, or lie elsewhere on the board, find no place.
    #[test]
    fn parts_and_copies_are_refused() {
        let all: Vec<Entry> = FIRST.lines().map(entry).collect();
        let c = Collection::of(None, &all);
        let (mut parts, mut copies) = (0, 0);
        for e in all.iter().step_by(7) {
            let p = &e.puzzle;
            for i in 1..p.line.len() {
                assert!(c.room(&Puzzle::new(p.line[i..].to_vec())).is_err(), "{e} from move {}", i + 1);
                parts += 1;
            }
            // Two files or ranks away, or one of each, and as in a mirror.
            for (x, y, mirror) in [(2, 0, 1), (0, 2, 1), (-1, 1, 1), (0, -2, 1), (7, 1, -1), (6, 0, -1), (8, 0, -1), (7, -1, -1)]
            {
                let square = |s: u32| {
                    let (file, rank) = (mirror * FILE_OF[s as usize] as i32 + x, RANK_OF[s as usize] as i32 + y);
                    let is_there = (0..8).contains(&file) && (0..8).contains(&rank);
                    is_there.then(|| (0..32).find(|&t| (FILE_OF[t] as i32, RANK_OF[t] as i32) == (file, rank)).unwrap() as u32)
                };
                let laid = |all: u32| Bits(all).map(|s| square(s).map(|t| 1 << t)).sum::<Option<u32>>();
                let (Some(white), Some(black), Some(kings)) = (laid(p.board.white), laid(p.board.black), laid(p.board.kings))
                else {
                    continue;
                };
                let mut at = position(&Board { white, black, kings }, Color::White);
                let mut line: Vec<Step> = Vec::new();
                // The same moves there, as far as they are legal.
                let is_whole = p.line.iter().flat_map(|s| [Some(s.white), s.black]).flatten().all(|m| {
                    let ends = m.from_to() as u32;
                    let (Some(from), Some(to), Some(taken)) = (square(ends / 32), square(ends % 32), laid(m.captured())) else {
                        return false;
                    };
                    let is_it = |n: &&Move| n.from_to() as u32 == 32 * from + to && n.captured() == taken;
                    let Some(&n) = at.legal_moves().iter().find(is_it) else { return false };
                    if at.side == Color::White {
                        line.push(Step::new(at.board, n));
                    } else {
                        line.last_mut().unwrap().black = Some(n);
                    }
                    at = at.make(n);
                    true
                });
                if is_whole {
                    let why = c.room(&Puzzle::new(line)).unwrap_err();
                    assert!(matches!(why, Refusal::Copy(_) | Refusal::Same(_)), "{e}: {why}");
                    copies += 1;
                }
            }
        }
        assert!(parts > 1_000 && copies > 20, "{parts} {copies}");
        // One with moves before a puzzle that is there is no copy, and it is seen.
        let late = Collection::of(None, &[Entry { puzzle: Puzzle::new(all[0].puzzle.line[1..].to_vec()), ..all[0].clone() }]);
        assert_eq!(late.inside(&all[0].puzzle), Some((1, "1")));
        assert!(late.seek(&all[0].puzzle) != Err(Refusal::Part("1".into())) && c.inside(&all[1].puzzle).is_none());
    }

    /// A hunt for the last piece finds no place, and neither does one more puzzle with an end that many have.
    #[test]
    fn ends_do_not_repeat_for_ever() {
        let path = Scratch::new("ends");
        let mut c = Collection::open(&path.0).unwrap();
        let board = "W:Wa1,c1:Bh8".parse::<Position>().unwrap().board;
        let puzzle = |moves: &str| Puzzle::new(replay(&board, moves.split(' ')).unwrap());
        let (long, short) = (puzzle("a1-b2 h8-g7 b2-a3 g7-h6 c1-d2"), puzzle("a1-b2 h8-g7 b2-a3"));
        assert!(c.place(&long).is_none() && c.place(&short).is_some());
        c.endings.insert(ending(&short.line), ENDINGS - 1);
        assert!(c.place(&short).is_some());
        c.endings.insert(ending(&short.line), ENDINGS);
        assert!(c.place(&short).is_none());
    }

    #[test]
    fn a_line_with_a_calm_end_is_read_and_written() {
        let line = |end: &str, answers: &str| {
            format!(
                "{BEGIN}3f9c1b\",\"fen\":\"W:Wc1,h2,b4,f4:Bc5,e5,d6,g7\",\"moves\":[\"f4-g5\",\"c5:a3\",\"g5-f6\",\"g7-h6\",\"f6:d4\",\"h6-g5\",\
                 \"h2-g3\"],\"end\":\"{end}\",\"answers\":{{{answers}}},\"types\":[\"zugzwang\"],\"proof\":7,\"family\":4,\"best\":true}}"
            )
        };
        let four = "\"d6-c5\":\"d4:b6\",\"g5-f4\":\"g3:e5:c7\",\"d6-e5\":\"d4:f6:h4\",\"g5-h4\":\"g3-f4\"";
        let all = format!("{four},\"a3-b2\":\"c1:a3\"");
        let e = entry(&line("zugzwang", &all));
        assert!(e.puzzle.end == End::Zugzwang && e.puzzle.story.types.has(Type::Mutual) && e.best);
        assert_eq!(entry(&e.to_string()).to_string(), e.to_string());
        // Another end, an answer missing, one twice, one that is no move.
        let twice = format!("{all},\"a3-b2\":\"c1:a3\"");
        for wrong in
            [line("taken", &all), line("zugzwang", four), line("zugzwang", &twice), line("zugzwang", "\"b4-c4\":\"a3-b4\"")]
        {
            assert!(Entry::read(&wrong).is_none(), "{wrong}");
        }
    }

    /// The collection keeps what it has. The new ones get the next numbers, near repeats stay out, every type gets its
    /// floor before others get more, and what is not proved stays out.
    #[test]
    fn parts_are_joined() {
        // Not all lines of the collection: it grows.
        let (base, all) = (Scratch::new("base"), FIRST.lines().take(53).collect::<Vec<_>>());
        let first = all[..20].join("\n") + "\n";
        let new = || all.iter().map(|line| entry(line)).chain(all[20..].iter().map(|line| entry(line))).collect::<Vec<Entry>>();
        std::fs::write(&base.0, &first).unwrap();
        let good = |new: &[&Puzzle]| vec![Some(77); new.len()];
        let (c, wrong) = join(&base.0, new(), [1, 1], good).unwrap();
        let few = c.puzzles;
        assert!(wrong.is_empty());
        for (t, name) in ALL {
            assert!(c.counts[*t as usize] > 0 || new().iter().all(|e| !e.puzzle.story.types.has(*t)), "{name}");
        }
        drop(c);
        // Again from the start, and one of those just chosen has no proof now.
        let last = std::fs::read_to_string(&base.0).unwrap().lines().last().map(|line| entry(line).puzzle.board);
        let bad = last.unwrap();
        std::fs::write(&base.0, &first).unwrap();
        let one_is_wrong = |new: &[&Puzzle]| new.iter().map(|p| (p.board != bad).then_some(77)).collect();
        let (c, wrong) = join(&base.0, new(), [50, 50], one_is_wrong).unwrap();
        assert!(20 < few && few < c.puzzles && c.puzzles <= 52, "{few} {}", c.puzzles);
        assert!(!wrong.is_empty() && wrong.iter().all(|e| e.puzzle.board == bad));
        drop(c);
        let text = std::fs::read_to_string(&base.0).unwrap();
        assert!(text.starts_with(&first));
        let boards: HashSet<Board> = text.lines().map(|line| entry(line).puzzle.board).collect();
        assert!(boards.len() == text.lines().count() && !boards.contains(&bad));
        assert!(text.lines().enumerate().all(|(i, line)| entry(line).id == (i + 1).to_string()));
        assert!(text.lines().skip(20).all(|line| entry(line).puzzle.proof == 77));
    }
}
