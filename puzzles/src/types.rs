//! The types of combinations, each read from the board and the moves of a solution.
//!
//! The catalogue is put together from the Russian textbooks, the named strikes of the board of a hundred squares, the
//! rules of composition, and what stands out in solutions. White carries them out. A type is a fact about squares and
//! moves, not a matter of taste; what it is worth stands in `compose`.
//!
//! Words used below. The *strike* is the white capture that takes the most, the later one if two take the same. A *gift*
//! is a white move without a capture that Black answers by a capture. Black is *free* when he need not capture.

use crate::solve::{Step, moves_of_black, moves_of_white};
use crate::{neighbour, without};
use shashki::bitboard::{Bits, RANK_1, RANK_8, RANK_OF};
use shashki::board::{Black, White};
use shashki::movegen::{captures, has_capture, has_move};
use shashki::moves::MoveList;
use shashki::{Board, Move};

macro_rules! types {
    ($($(#[$doc:meta])* $id:ident = $name:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Type { $($(#[$doc])* $id,)* }
        pub const ALL: &[(Type, &str)] = &[$((Type::$id, $name),)*];
    };
}

types! {
    // How the strike is built.
    /// A black piece captures and is taken, or locked, on the square where it lands.
    Lure = "lure",
    /// A strike of three or more, and every piece in it got to its square by a capture.
    AllLured = "every piece lured",
    /// A strike (two pieces taken or more) passes over or lands on a square that a black piece has left by a capture.
    TakeAway = "take away",
    /// White crowns on a square that a black piece has left by a capture.
    OpenDoor = "open door",
    /// A strike passes over or lands on a square where a white piece stood from the start, until Black took it.
    Clearing = "clearing the way",
    /// The same for two squares or more of one strike.
    ClearingTwice = "clearing twice",
    /// An earlier white capture takes a piece from a square that the strike needs empty.
    Perforating = "perforating strike",

    // Time.
    /// Black must capture already; White moves something else, and Black makes the same capture, of the same pieces.
    FreeTempo = "free tempo",
    /// Black attacks a piece; White offers another, and after that capture the first piece is still attacked.
    TempoKept = "tempo kept",
    /// Two or more of these in one solution.
    TempoTwice = "two tempi",
    /// A free tempo that leaves Black fewer captures to choose from.
    Switch = "choice removed",
    /// Black attacks at the start, and White begins with a free tempo or keeps it.
    CounterBlow = "counter-blow",

    // Black is free.
    /// Before the strike White makes a quiet move and Black is free: he has no capture and two moves or more. Whether a
    /// pass would save him, which makes it a zugzwang, only a search can tell.
    Quiet = "quiet move",
    /// The same, and White threatens to capture at once.
    Threat = "quiet threat",
    /// Two or more quiet moves before the strike.
    QuietTwice = "two quiet moves",
    /// A white man crowns by a quiet move and makes the strike, of two or more, as a king.
    Breakthrough = "breakthrough",
    /// A white king makes a quiet move, and its next move is the strike, of two or more.
    FiringSquare = "firing square",
    /// A white king goes back along its line and then captures forward along it, a piece that has come there since.
    Ambush = "ambush",
    /// A black king could capture; a white piece steps into the way, and Black has nothing to capture.
    ShutLine = "line shut",
    /// A white piece goes between two black ones and attacks both; Black has nothing to capture.
    Fork = "fork (lyubki)",
    /// An attacked man runs by a quiet move and is taken later in a capture of two or more.
    Chase = "chase",
    /// Black offers by a quiet move a piece that White could not take before, White takes it, and Black strikes back.
    CounterGift = "counter-combination",
    /// Up to the strike: a white man could crown, and another move is right.
    CrownRefused = "crown refused",
    /// The same, and that man crowns later.
    CrownDelayed = "crown delayed",

    // A black king.
    /// A black man becomes a king and is taken.
    CrownCaught = "crowned and caught",
    /// A black man becomes a king by a quiet move.
    CrownByMove = "free crowning",
    /// A black king captures twice or more and is taken.
    Leash = "king on a leash",
    /// White takes two black kings or more.
    TwoKings = "two kings caught",
    /// A capture takes a king, another king takes the piece that made it, and the next capture takes that king.
    Staircase = "staircase of kings",
    /// A black king has only one square behind the last piece it takes, because a black man stands on the next, and is
    /// taken there at once.
    Barrier = "barrier",
    /// A black king has to stop because of pieces that it has taken and that are still on the board, and is taken.
    Turkish = "Turkish strike",
    /// A black king captures two or more, and White makes a free move while it has to capture again.
    Arch = "arch",
    /// The strike, of two or more, takes a man one step before it would crown. The way was free, and no capture had
    /// brought the man there.
    LastStep = "stopped at the last step",
    /// At the end a black king is on the board and cannot move.
    WalledKing = "walled-in king",

    // A white king.
    /// A white man becomes a king.
    NewKing = "new king",
    /// A white man becomes a king in the middle of a capture and goes on as one.
    InFlight = "king in mid-capture",
    /// A white king is taken.
    KingGiven = "king given",
    /// A white king offers itself by a quiet move.
    KingBait = "king as bait",
    /// A white king is taken, and another man crowns later.
    Phoenix = "phoenix",
    /// Two white men or more become kings.
    TwoCrowned = "two men crowned",
    /// Three white men or more become kings.
    ThreeCrowned = "three men crowned",

    // White's captures.
    /// Up to the strike: the right capture takes fewer pieces than another one.
    Smaller = "smaller capture",
    /// Up to the strike: a capture of the same pieces could end on another square, and the line goes on.
    Landing = "exact landing",
    /// A piece could capture, another one moves first, and then it takes the same and more.
    Refusal = "not yet",
    /// White captures before the strike, which takes two or more.
    Between = "capture in between",
    /// Two captures of three or more.
    TwoStrikes = "two strikes",
    /// The same piece captures in two turns running, the second time two or more.
    SameTwice = "one piece strikes twice",
    /// White captures, Black takes that piece, and the very next white move, a strike, takes the taker with another.
    Rebound = "rebound",

    // A black piece is led about, or let through.
    /// A black man captures; its next move is a capture that begins the other way (up or down) than the last jump went.
    Recall = "recall",
    /// The later capture comes back to a square of the earlier one.
    RoundTrip = "there and back",
    /// One black piece captures in three turns running.
    Walk = "walk",
    /// A black man captures backwards and lands before the white man that begins with it.
    Bridge = "bridge",
    /// White steps aside by a quiet move, and Black's answer captures another piece over the empty square.
    Hatch = "open hatch",
    /// The same for a black king that flies over the empty square.
    KingLine = "line opened to a king",
    /// The same, but a white man leaves the square by a capture backwards.
    Heel = "heel strike",
    /// A capture takes a white piece, and the next one, by another black piece, goes over the hole.
    HoleLeft = "hole left by a gift",
    /// One black capture takes three or more.
    BigGift = "big gift",
    /// Five gifts running, or more.
    LongRow = "long row of gifts",
    /// Two black pieces can take the piece that White offers.
    TwoTakers = "two takers",
    /// One black piece can capture two ways, with nothing in common.
    EitherWay = "either way",

    // The shape of the strike.
    /// It takes five or more.
    BigStrike = "big strike",
    /// It crosses its own way.
    Loop = "loop",
    /// It ends where it began.
    Circle = "circle",
    /// It takes three or more, turns after each, and uses two directions.
    Stairs = "stairs",
    /// A man takes three or more in one direction.
    Arrow = "arrow",
    /// A man takes two or more, always backwards.
    Backwards = "backwards",

    // The end.
    /// Black has pieces and no move.
    Lock = "lock",
    /// The same, and a black piece that came by a capture stands in the way of another.
    OwnJailer = "own jailer",
    /// Black, with two pieces or more, can move, and every move lets White capture.
    Zugzwang = "zugzwang finish",
    /// The same with one piece against one. (An opposition in the books is two men that face each other on a file.)
    Opposition = "one against one",
    /// After the strike a white king makes two quiet moves or more.
    KingHunt = "king hunt",
    /// Black answers the strike, of two or more, by taking two or more himself, or by a new king.
    ReturnFire = "return fire",
    /// One white piece is left of four or more.
    LastOne = "all but one given",
    /// Every black move loses, and if White had to move, White would not win. A line does not show this, only a proof
    /// does, so `tell` never says it.
    Mutual = "zugzwang",
}

/// A set of types.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Types(pub u128);

impl Types {
    pub const fn of(types: &[Type]) -> Types {
        let (mut set, mut i) = (0, 0);
        while i < types.len() {
            set |= 1 << types[i] as u8;
            i += 1;
        }
        Types(set)
    }

    /// The type with this name; small and capital letters are the same.
    pub fn named(name: &str) -> Option<Types> {
        ALL.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|(t, _)| Types::of(&[*t]))
    }

    pub fn has(self, t: Type) -> bool {
        self.0 >> t as u8 & 1 != 0
    }

    pub fn has_all(self, other: Types) -> bool {
        other.0 & !self.0 == 0
    }

    pub fn names(self) -> impl Iterator<Item = &'static str> {
        ALL.iter().filter(move |(t, _)| self.has(*t)).map(|(_, n)| *n)
    }
}

/// What happens in a solution. Sets of squares are those of the first board.
#[derive(Clone, Copy, Debug, Default)]
pub struct Story {
    pub types: Types,
    /// White pieces given away.
    pub given: u32,
    /// Answers of Black besides the one in the line. They all lose, too.
    pub branches: u32,
    /// Men of White and of Black that become kings.
    pub crowned: [u32; 2],
    /// Pieces that move or are taken, and the white ones that move.
    pub busy: u32,
    pub actors: u32,
    /// How many the strike takes.
    pub strike: u32,
}

/// A move with what happened on the way.
struct Ply {
    m: Move,
    /// The piece, by its square on the first board.
    who: u32,
    before: Board,
    after: Board,
    /// It was a king before the move.
    king: bool,
    /// It became one after this many jumps.
    crowned: Option<usize>,
    /// How many jumps, and for each its direction, the piece taken and the square after it. `stop[0]` is the start.
    jumps: usize,
    dir: [u8; 12],
    over: [u8; 12],
    stop: [u8; 13],
    /// Squares passed over or landed on, without the start and the pieces taken.
    passed: u32,
    crosses: bool,
}

impl Ply {
    fn takes(&self) -> u32 {
        self.m.captured().count_ones()
    }

    fn quiet(&self) -> bool {
        !self.m.is_capture()
    }

    fn landed(&self) -> u32 {
        self.stop[1..=self.jumps].iter().fold(0, |set, &s| set | 1 << s)
    }

    fn last_dir(&self) -> u32 {
        self.dir[self.jumps - 1] as u32
    }
}

fn on(set: u32, s: u32) -> bool {
    s < 32 && set >> s & 1 != 0
}

fn up(d: u32) -> bool {
    d < 2
}

fn back(d: u32) -> u32 {
    (d + 2) % 4
}

/// Finds the way of a capture. Pieces taken stay in the way until the end.
fn follow(ply: &mut Ply, at: u32, king: bool, taken: u32, enemy: u32, last: u32) -> bool {
    if taken == ply.m.captured() {
        return at == ply.m.to();
    }
    let occupied = ply.before.occupied() & !ply.m.from_bit();
    for d in 0..4 {
        let mut o = neighbour(at, d);
        while king && o < 32 && !on(occupied, o) {
            o = neighbour(o, d);
        }
        if !on(enemy & ply.m.captured() & !taken, o) {
            continue;
        }
        let mut t = neighbour(o, d);
        while t < 32 && !on(occupied, t) {
            let j = ply.jumps;
            (ply.dir[j], ply.over[j], ply.stop[j + 1], ply.jumps) = (d as u8, o as u8, t as u8, j + 1);
            let crowns = !king && on(last, t);
            if crowns {
                ply.crowned = Some(j + 1);
            }
            if follow(ply, t, king || crowns, taken | 1 << o, enemy, last) {
                return true;
            }
            ply.jumps = j;
            if crowns {
                ply.crowned = None;
            }
            if !king {
                break;
            }
            t = neighbour(t, d);
        }
    }
    false
}

fn ply(before: Board, m: Move, white: bool, who: u32) -> Ply {
    let after = if white { before.make::<White>(m) } else { before.make::<Black>(m) };
    let king = before.kings & m.from_bit() != 0;
    let mut p = Ply {
        m,
        who,
        before,
        after,
        king,
        crowned: None,
        jumps: 0,
        dir: [0; 12],
        over: [32; 12],
        stop: [32; 13],
        passed: 0,
        crosses: false,
    };
    p.stop[0] = m.from() as u8;
    if m.is_capture() {
        let (enemy, last) = if white { (before.black, RANK_8) } else { (before.white, RANK_1) };
        let found = follow(&mut p, m.from(), king, 0, enemy, last);
        debug_assert!(found, "no way for {m:?}");
        let mut seen = m.from_bit();
        for j in 0..p.jumps {
            let mut s = p.stop[j] as u32;
            while s != p.stop[j + 1] as u32 {
                s = neighbour(s, p.dir[j] as u32);
                p.crosses |= seen >> s & 1 != 0;
                seen |= 1 << s;
            }
        }
        p.passed = seen & !m.captured() & !m.from_bit();
    } else {
        for d in 0..4 {
            let (mut s, mut line) = (neighbour(m.from(), d), 0);
            while s < 32 {
                line |= 1 << s;
                if s == m.to() {
                    (p.dir[0], p.passed) = (d as u8, line);
                    break;
                }
                s = neighbour(s, d);
            }
        }
        if !king && m.king_after() != 0 {
            p.crowned = Some(0);
        }
    }
    p
}

/// How a square became empty.
#[derive(PartialEq)]
enum Why {
    /// A black piece left it by a capture, or by a quiet move.
    Drawn,
    Left,
    /// A white piece was taken from it, or left it.
    Given,
    Stepped,
    /// A black piece was taken from it.
    Taken,
}

/// The last time before move `k` that a square became empty.
fn emptied(p: &[Ply], q: u32, k: usize) -> Option<(usize, Why)> {
    let j = (0..k).rev().find(|&j| on(p[j].before.occupied(), q) && !on(p[j].after.occupied(), q))?;
    let taken = on(p[j].m.captured(), q);
    Some((
        j,
        match (j % 2 == 0, taken) {
            (true, true) => Why::Taken,
            (true, false) => Why::Stepped,
            (false, true) => Why::Given,
            (false, false) if p[j].quiet() => Why::Left,
            (false, false) => Why::Drawn,
        },
    ))
}

fn captures_of_black(b: &Board) -> MoveList {
    let mut list = MoveList::new();
    captures::<Black>(b, &mut list);
    list
}

fn victims(list: &MoveList) -> u32 {
    list.iter().fold(0, |set, m| set | m.captured())
}

/// Whether a black king on `s` can capture.
fn king_captures(b: &Board, s: u32) -> bool {
    (0..4).any(|d| {
        let mut o = neighbour(s, d);
        while o < 32 && !on(b.occupied(), o) {
            o = neighbour(o, d);
        }
        let behind = neighbour(o, d);
        on(b.white, o) && behind < 32 && !on(b.occupied(), behind)
    })
}

/// Reads a solution. It ends with a white move.
pub fn tell(line: &[Step]) -> Story {
    use Type::*;
    let mut story = Story { branches: line.iter().map(|s| s.replies.saturating_sub(1) as u32).sum(), ..Story::default() };
    let mut set = 0u128;
    let mut add = |t: Type| set |= 1 << t as u8;
    let mut p: Vec<Ply> = Vec::with_capacity(2 * line.len());
    let first = line[0].before;
    let mut who = [32u8; 32];
    // The move that took each piece, by its first square.
    let mut gone = [usize::MAX; 33];
    Bits(first.occupied()).for_each(|s| who[s as usize] = s as u8);
    for step in line {
        for (m, white) in [(Some(step.white), true), (step.black, false)] {
            let Some(m) = m else { continue };
            let id = who[m.from() as usize];
            for s in Bits(m.captured()) {
                gone[who[s as usize] as usize] = p.len();
            }
            who[m.from() as usize] = 32;
            who[m.to() as usize] = id;
            p.push(ply(if white { step.before } else { step.middle() }, m, white, id as u32));
        }
    }
    let n = p.len() - (1 - p.len() % 2);
    let p = &p[..n];
    let end = p[n - 1].after;
    // The main strike is the last of the largest white captures. One piece taken is no strike and has no shape, but
    // moves still come before it: a zugzwang often ends so. Without any capture everything comes before.
    let most = (0..n).step_by(2).map(|i| p[i].takes()).max().unwrap_or(0);
    let s = (0..n).step_by(2).rev().find(|&i| most >= 1 && p[i].takes() == most).unwrap_or(n);
    let strike = (most >= 2).then_some(s);
    let last_move = |id: u32, k: usize| (0..k).rev().find(|&j| p[j].who == id);

    for (i, x) in p.iter().enumerate() {
        let white = i % 2 == 0;
        story.busy |= 1 << x.who | Bits(first.occupied()).filter(|&q| gone[q as usize] == i).fold(0, |set, q| set | 1 << q);
        story.crowned[!white as usize] += x.crowned.is_some() as u32;
        if white { story.actors |= 1 << x.who } else { story.given += x.takes() }
    }
    if let Some(s) = strike {
        let q = &p[s];
        story.strike = q.takes();
        let turns = q.dir[..q.jumps].windows(2).filter(|w| w[0] != w[1]).count();
        let used = q.dir[..q.jumps].iter().fold(0u32, |set, d| set | 1 << d).count_ones();
        if q.takes() >= 3 {
            let lured = |o: &u8| (0..s).rev().find(|&j| p[j].m.to() == *o as u32).is_some_and(|j| j % 2 == 1 && !p[j].quiet());
            if q.over[..q.jumps].iter().all(lured) {
                add(AllLured);
            }
            if turns + 1 == q.jumps && used == 2 {
                add(Stairs);
            }
            if used == 1 && !q.king {
                add(Arrow);
            }
        }
        if q.takes() >= 2 && !q.king && q.dir[..q.jumps].iter().all(|&d| !up(d as u32)) {
            add(Backwards);
        }
        if q.takes() >= 5 {
            add(BigStrike);
        }
        if q.crosses {
            add(Loop);
        }
        if q.m.to() == q.m.from() {
            add(Circle);
        }
        if Bits(q.passed).any(|s2| emptied(p, s2, s).is_some_and(|e| e.1 == Why::Taken)) {
            add(Perforating);
        }
        if Bits(q.m.captured() & !q.before.kings & RANK_2).any(|o| {
            let free = |d| neighbour(o, d) < 32 && !on(q.before.occupied(), neighbour(o, d));
            // It stood there from the start or went there by itself.
            (free(2) || free(3)) && (0..s).rev().find(|&j| p[j].m.to() == o).is_none_or(|j| p[j].quiet())
        }) {
            add(LastStep);
        }
        // Any of the largest captures will do here.
        for i in (0..=s).step_by(2).filter(|&i| p[i].takes() == most && p[i].king) {
            if last_move(p[i].who, i).is_some_and(|j| p[j].quiet() && p[j].king) {
                add(FiringSquare);
            }
            if (0..i).step_by(2).any(|k| p[k].who == p[i].who && p[k].quiet() && p[k].crowned.is_some()) {
                add(Breakthrough);
            }
        }
        if let Some(r) = p.get(s + 1)
            && (r.takes() >= 2 || r.crowned.is_some())
        {
            add(ReturnFire);
        }
        if (s + 1..n).filter(|&i| i % 2 == 0 && p[i].king && p[i].quiet()).count() >= 2 {
            add(KingHunt);
        }
        if (0..s).step_by(2).any(|i| !p[i].quiet()) {
            add(Between);
        }
    }

    let (mut tempi, mut quiet, mut row, mut crowned, mut strikes, mut kings) = (0, 0, 0, 0, 0, 0);
    let mut king_given = false;
    for i in (0..n).step_by(2) {
        let x = &p[i];
        let (reply, next) = (p.get(i + 1), p.get(i + 2));
        let taken_back = reply.is_some_and(|r| on(r.m.captured(), x.m.to()));
        if let Some(j) = x.crowned {
            crowned += 1;
            if j < x.jumps {
                add(InFlight);
            }
            if king_given {
                add(Phoenix);
            }
            let square = if x.quiet() { x.m.to() } else { x.stop[j] as u32 };
            if emptied(p, square, i).is_some_and(|e| e.1 == Why::Drawn) {
                add(OpenDoor);
            }
        }
        if let Some(r) = reply {
            king_given |= r.m.captured() & r.before.kings != 0;
        }
        if i <= s {
            // Moves that White leaves alone.
            let all = moves_of_white(&x.before);
            for c in all.iter() {
                let crowns = c.king_after() != 0 && x.before.kings & c.from_bit() == 0;
                if crowns && x.crowned.is_none() {
                    add(CrownRefused);
                    let id = (0..i).rev().find(|&j| p[j].m.to() == c.from()).map_or(c.from(), |j| p[j].who);
                    if (i + 2..n).step_by(2).any(|k| p[k].who == id && p[k].crowned.is_some()) {
                        add(CrownDelayed);
                    }
                }
                if !c.is_capture() {
                    continue;
                }
                if c.captured().count_ones() > x.takes() {
                    add(Smaller);
                }
                if i + 1 < n && c.captured() == x.m.captured() && c.from() == x.m.from() && c.to() != x.m.to() {
                    add(Landing);
                }
                if let Some(q) = next
                    && c.from() == q.m.from()
                    && c.from() != x.m.from()
                    && c.captured() & !q.m.captured() == 0
                    && q.takes() > c.captured().count_ones()
                {
                    add(Refusal);
                }
            }
        }
        if x.quiet() {
            let Some(r) = reply else { continue };
            row = if r.quiet() { 0 } else { row + 1 };
            if row >= 5 {
                add(LongRow);
            }
            let ready = captures_of_black(&x.before);
            if !r.quiet() {
                let now = captures_of_black(&x.after);
                let begins = |c: &Move| c.from() == r.m.from() && on(c.captured(), r.over[0] as u32);
                let captures_again = i > 0 && p[i - 1].who == r.who && r.king && p[i - 1].takes() >= 2;
                if captures_again && !taken_back && ready.iter().any(begins) {
                    add(Arch);
                }
                if !taken_back && ready.contains(&r.m) {
                    tempi += 1;
                    add(FreeTempo);
                    if i == 0 {
                        add(CounterBlow);
                    }
                    if now.len() < ready.len() {
                        add(Switch);
                    }
                } else if taken_back && victims(&ready) & victims(&captures_of_black(&r.after)) != 0 {
                    tempi += 1;
                    add(TempoKept);
                    if i == 0 {
                        add(CounterBlow);
                    }
                }
                if !taken_back && on(r.passed, x.m.from()) {
                    add(if r.king && !on(r.landed(), x.m.from()) { KingLine } else { Hatch });
                }
                if taken_back {
                    if x.king {
                        add(KingBait);
                    }
                    let mut others = now.iter().filter(|c| c.from() != r.m.from() && on(c.captured(), x.m.to()));
                    if others.next().is_some() {
                        add(TwoTakers);
                    }
                }
                if now.iter().any(|c| c.from() == r.m.from() && c.captured() & r.m.captured() == 0) {
                    add(EitherWay);
                }
            } else {
                let attacked = moves_of_white(&x.after).iter().fold(0, |set, m| set | m.captured());
                // With one move only he is not free.
                if i < s && moves_of_black(&x.after).len() >= 2 {
                    quiet += 1;
                    add(Quiet);
                    if attacked != 0 {
                        add(Threat);
                    }
                }
                if ready.iter().any(|c| on(x.before.kings, c.from())) && has_capture::<Black>(&without(&x.after, x.m.to())) {
                    add(ShutLine);
                }
                let between = |d| {
                    let (a, b) = (neighbour(x.m.to(), d), neighbour(x.m.to(), back(d)));
                    let (a2, b2) = (neighbour(a, d), neighbour(b, back(d)));
                    let free = |t| t < 32 && !on(x.after.occupied(), t);
                    on(x.after.black, a) && on(x.after.black, b) && free(a2) && free(b2)
                };
                if between(0) || between(1) {
                    add(Fork);
                }
                let caught = p.get(gone[r.who as usize]);
                if on(attacked, r.m.from()) && !r.king && caught.is_some_and(|q| q.takes() >= 2) {
                    add(Chase);
                }
            }
            continue;
        }
        // White captures.
        row = 0;
        if x.king
            && let Some(j) = last_move(x.who, i)
            && p[j].quiet()
            && p[j].king
            && p[j].passed.count_ones() >= 2
            && x.dir[0] as u32 == back(p[j].dir[0] as u32)
            && !on(p[j].before.black, x.over[0] as u32)
        {
            add(Ambush);
        }
        strikes += (x.takes() >= 3) as u32;
        kings += (x.m.captured() & x.before.kings).count_ones();
        if i > 0 && x.takes() >= 2 {
            for q in Bits(x.passed) {
                if emptied(p, q, i).is_some_and(|e| e.1 == Why::Drawn) {
                    add(TakeAway);
                }
            }
            let own = |q: &u32| {
                on(first.white, *q)
                    && emptied(p, *q, i).is_some_and(|(j, w)| w == Why::Given && p[..j].iter().all(|y| y.m.from() != *q))
            };
            let own = Bits(x.passed).filter(own).count();
            if own >= 1 {
                add(Clearing);
            }
            if own >= 2 {
                add(ClearingTwice);
            }
            let r = &p[i - 1];
            if !x.king && !r.quiet() && r.m.king_after() == 0 && r.m.to() == x.over[0] as u32 && up(r.last_dir()) {
                let came = r.stop[r.jumps - 1] as usize;
                if RANK_OF[came] < RANK_OF[x.m.from() as usize] {
                    add(Bridge);
                }
            }
        }
        let id_taken = |id: u32, k: usize| gone[id as usize] == k;
        if next.is_some_and(|q| q.who == x.who && q.takes() >= 2) {
            add(SameTwice);
        }
        if let (Some(r), Some(q)) = (reply, next)
            && !r.quiet()
        {
            if on(r.passed, x.m.from()) && !taken_back && !x.king && !up(x.dir[0] as u32) {
                add(Heel);
            }
            if q.takes() >= 2 && taken_back && id_taken(r.who, i + 2) {
                add(Rebound);
            }
            if x.m.captured() & x.before.kings != 0 && r.king && taken_back && id_taken(r.who, i + 2) {
                add(Staircase);
            }
        }
    }

    for i in (1..n).step_by(2) {
        let x = &p[i];
        if x.crowned.is_some() {
            if x.quiet() {
                add(CrownByMove);
            }
            if gone[x.who as usize] < n {
                add(CrownCaught);
            }
        }
        if x.quiet() {
            // An offer: White could take none of these pieces before.
            if p.get(i + 2).is_some_and(|b| !b.quiet())
                && on(p[i + 1].m.captured(), x.m.to())
                && moves_of_white(&x.before).iter().all(|m| m.captured() & (p[i + 1].m.captured() | x.m.from_bit()) == 0)
            {
                add(CounterGift);
            }
            continue;
        }
        if x.m.captured() & x.before.kings != 0 {
            add(KingGiven);
        }
        if x.takes() >= 3 {
            add(BigGift);
        }
        let moved_on = (i + 2..n).step_by(2).find(|&j| p[j].who == x.who);
        let dead = gone[x.who as usize];
        let caught = dead < n && moved_on.is_none_or(|j| j > dead);
        if caught || dead > n && moved_on.is_none() && !has_move::<Black>(&end) {
            add(Lure);
        }
        if let Some(z) = p.get(i + 2)
            && !z.quiet()
            && z.who != x.who
            && z.passed & x.m.captured() != 0
        {
            add(HoleLeft);
        }
        if let Some(z) = moved_on.map(|j| &p[j])
            && !z.quiet()
        {
            if !x.king && up(x.last_dir()) != up(z.dir[0] as u32) {
                add(Recall);
            }
            if z.passed & (x.passed & !x.m.to_bit() | x.m.from_bit()) != 0 {
                add(RoundTrip);
            }
        }
        if i >= 5 && [i - 2, i - 4].iter().all(|&j| p[j].who == x.who && !p[j].quiet()) {
            add(Walk);
        }
        if x.m.king_after() != 0 && caught {
            let (d, v) = (x.last_dir(), x.over[x.jumps - 1] as u32);
            let men = without(&x.before, x.m.from()).black & !x.before.kings;
            if dead == i + 1 && x.m.to() == neighbour(v, d) && on(men, neighbour(x.m.to(), d)) {
                add(Barrier);
            }
            // With the taken pieces gone it could take more, or fly on.
            let flies = x.m.to() == neighbour(v, d) && on(x.m.captured(), neighbour(x.m.to(), d));
            if x.takes() >= 2 && (flies || king_captures(&x.after, x.m.to())) {
                add(Turkish);
            }
        }
    }
    // A black king that captures again and again.
    for id in Bits(first.black) {
        if gone[id as usize] < n && (1..n).step_by(2).filter(|&i| p[i].who == id && p[i].king && !p[i].quiet()).count() >= 2 {
            add(Leash);
        }
    }
    for (count, least, t) in [
        (tempi, 2, TempoTwice),
        (quiet, 2, QuietTwice),
        (crowned, 1, NewKing),
        (crowned, 2, TwoCrowned),
        (crowned, 3, ThreeCrowned),
        (strikes, 2, TwoStrikes),
        (kings, 2, TwoKings),
    ] {
        if count >= least {
            add(t);
        }
    }

    if end.white.count_ones() == 1 && first.white.count_ones() >= 4 {
        add(LastOne);
    }
    if end.black != 0 {
        if Bits(end.black & end.kings).any(|k| stuck(&end, k)) {
            add(WalledKing);
        }
        if !has_move::<Black>(&end) {
            add(Lock);
            let came = |o: &u32| (0..n).rev().find(|&j| p[j].m.to() == *o).is_some_and(|j| j % 2 == 1 && !p[j].quiet());
            if Bits(end.black).filter(came).any(|o| has_move::<Black>(&without(&end, o))) {
                add(OwnJailer);
            }
        } else if in_zugzwang(&end) {
            if end.black.count_ones() >= 2 {
                add(Zugzwang);
            } else if end.white.count_ones() == 1 {
                add(Opposition);
            }
        }
    }
    story.types = Types(set);
    story
}

const RANK_2: u32 = shashki::bitboard::rank_mask(1);

/// Whether a king has neither a move nor a capture.
fn stuck(b: &Board, k: u32) -> bool {
    (0..4).all(|d| {
        let t = neighbour(k, d);
        let u = neighbour(t, d);
        t == 32 || on(b.occupied(), t) && !(on(b.white, t) && u < 32 && !on(b.occupied(), u))
    })
}

/// Black has moves and no capture, and after each of them White can capture.
pub fn in_zugzwang(b: &Board) -> bool {
    !has_capture::<Black>(b)
        && has_move::<Black>(b)
        && moves_of_black(b).iter().all(|&m| has_capture::<White>(&b.make::<Black>(m)))
}

#[cfg(test)]
mod tests {
    use super::Type::*;
    use super::*;
    use crate::solve::replay;
    use shashki::Position;

    /// For each type a solution that has it, and one that looks like it and has not, with the reason. Our own composer made
    /// all of them: puzzles of other people do not belong here.
    #[rustfmt::skip]
    const CASES: &[(Type, &str, &str, &str, &str)] = &[
        (Lure, "W:Wd2,h4,g5:Bd4,e7", "g5-f6 e7:g5 h4:f6 d4-c3 d2:b4", "W:Wh4,f6,Kh8:Bb4,c7,g7,d8", "f6-e7 d8:f6 h4-g5 f6:h4 h8:c3:a5:d8 h4-g3 d8-b6 g3-f2 b6:g1"), // two gifts draw men away, but none is taken where it lands
        (AllLured, "W:Wg1,d2,f2,b4:Bb2,d4,h4", "b4-c5 d4:b6 d2-c3 b2:d4 f2-g3 h4:f2 g1:e3:c5:a7", "W:Wg3,e5,Kb8:Bb4,g5,g7", "g3-f4 g5:e3 e5-f6 g7:e5 b8:f4:d2:a5"), // all but one were brought by a capture
        (TakeAway, "W:WKf2,d4:Bh4,b6,c7", "d4-c5 b6:d4 f2:b6:d8 h4-g3 d8-b6 g3-f2 b6:g1", "W:We1,d2,f2:Bh2,b4,b6", "f2-g3 h2:f4 d2-e3 f4:d2 e1:c3:a5:c7"), // the black pieces that capture leave squares that the strike does not use
        (OpenDoor, "W:Wb4,d6,a7:Bh4,b8", "d6-c7 b8:d6 a7-b8 d6-c5 b4:d6 h4-g3 b8-a7 g3-f2 a7:g1", "W:We3,g5,h6:Bc3,e7,d8", "e3-d4 c3:e5 g5-f6 e7:g5 h6:f4:d6 d8-c7 d6:b8"), // White crowns on a square that was empty from the start
        (Clearing, "W:Wa1,c1,e3:Bd2,b4", "a1-b2 d2:f4 b2-c3 b4:d2 c1:e3:g5", "W:Wc1,b2,b4:Bd4,b6,d6", "b4-c5 d6:b4 b2-c3 d4:b2 c1:a3:c5:a7"), // the man that is taken from the way had only just gone there
        (ClearingTwice, "W:Wd2,f2,Kb8:Bc3,b4", "b8-g3 c3:e1 g3-h4 e1:g3 h4:e1:a5", "W:Wb6,Kd6:Bc3,h4,a5,g5,g7", "d6-f8 a5:c7 f8:h6:d2:a5:d8 h4-g3 d8-b6 g3-f2 b6:g1"), // only one square was held by an own man
        (Perforating, "W:Wb4,b6,Kb8:BKg1,a3,g7", "b8-a7 a3:c5 b6:d4 g1:b6 a7:d4:h8", "W:Wf2,Kh2,g3:Bd2,d6,c7", "f2-e3 d2:f4 g3:e5 d6:f4 h2:e5:b8"), // White captures before the strike, but not from its way
        (FreeTempo, "W:Wa3,c5,b6:Bc3,a5", "a3-b4 a5:c7 b4:d2 c7-b6 c5:a7", "W:Wa1,g1,d2,g5:Bg3,Kh4", "d2-c3 h4:f6:b2 a1:c3 g3-f2 g1:e3"), // Black takes the piece that White has just offered
        (TempoKept, "W:Wd2,b4,c5:Bf2,c3", "d2-e3 f2:d4:b6 b4:d2 b6-a5 d2-c3 a5-b4 c3:a5", "W:Wf2,b4,a5:Ba3,h4,d6", "b4-c5 d6:b4 a5:c3 a3-b2 c3:a1 h4-g3 f2:h4"), // White gives the attacked man itself
        (TempoTwice, "W:Wg3,f6,c7:Bh4,b8", "f6-g7 h4:f2 g7-f8 b8:d6 f8:c5:g1", "W:Wa1,g1,c3,e3:Bf2,a3", "g1-h2 f2:d4:b2 a1:c3 a3-b2 c3:a1"), // one is not two
        (Switch, "W:Wb2,g3,d4:Bc3,b4", "b2-a3 c3:e5 a3:c5 e5-d4 c5:e3", "W:We1,e3,g3,a5:Bh2,a3", "a5-b6 h2:f4:d2 e1:c3 a3-b2 c3:a1"), // Black has no fewer captures after the free tempo
        (CounterBlow, "W:Wb2,f2,g3:Bh2,b4", "b2-a3 h2:f4 a3:c5 f4-e3 f2:d4", "W:Wd4,a5,b6,e7:BKg1,f8", "b6-a7 g1:c5 a5-b6 f8:d6 b6:d4 d6-c5 d4:b6"), // the free tempo comes later
        (Quiet, "W:Wa1,e1,h4:Be3,h6", "a1-b2 h6-g5 h4:f6 e3-d2 e1:c3", "W:Wb4,c5,Kd8:Ba3,h4,g7", "c5-d6 a3:c5:e7 d8:f6:h8 h4-g3 h8-d4 g3-f2 d4:g1"), // Black is free only after the strike
        (Threat, "W:We1,h2,Kg3:Bc3,h4", "g3-e5 c3-b2 e5:a1 h4-g3 h2:f4", "W:Wb2,d4,c5,Kb8:Ba3,Ka7", "b2-c3 a3-b2 c3:a1 a7-b6 c5:a7"), // White threatens no capture at once
        (QuietTwice, "W:Wc1,g1,a5:Bh2,c5", "c1-d2 c5-d4 a5-b6 d4-c3 d2:b4", "W:We1,d2,f2,a5:Bb2,c5", "d2-c3 b2:d4 e1-d2 d4-c3 d2:b4:d6"), // one is not two
        (Breakthrough, "W:Wg5,g7:Bg3,h4,Kb6", "g7-h8 h4:f6 h8:d4:a7 g3-f2 a7:g1", "W:Wg1,e3,c7:Bf2,b4,h4", "c7-b8 f2:d4 b8-g3 h4:f2 g1:e3:c5:a3"), // a man crowns by a quiet move, and another one strikes
        (FiringSquare, "W:WKg3,g5:Ba3,h6,g7", "g3-h2 h6:f4 h2:e5:h8 a3-b2 h8:a1", "W:Wf4,d6,f6:Bf2,b4,h4,c5", "f4-g5 c5:e7 f6:d8 h4:f6 d8:h4:e1:a5"), // the king strikes after a capture, not after a quiet move
        (Ambush, "W:WKe3,f4,h6:Bh4,Kg5", "e3-c1 g5:e3 c1:f4 h4-g3 f4:h2", "W:Wa3,c7,Kb8:Bg3,a5,d8", "b8-a7 d8:b6 a7:f2:h4 a5-b4 a3:c5"), // the king goes to the side, not back along its line
        (ShutLine, "W:Wd4,c5,Kb8:Ba5,Kh8", "b8-e5 a5-b4 c5:a3 h8-g7 e5:h8", "W:Wc1,e1,d2,b4:BKc3,d4,a7,c7", "b4-a5 c3-a1 c1-b2 a1:c3 d2:b4"), // the attacked piece steps aside
        (Fork, "W:Wd2,g3,f4:Bd4,f6", "f4-e5 d4-e3 d2:f4 f6:d4 f4-e5 d4:f6 g3-f4 f6-g5 f4:h6", "W:Wg1,b4,d4:Bh2,a5,b6", "b4-c5 a5-b4 c5:a3 b6-a5 d4-e5 a5-b4 a3:c5"), // only one man is attacked
        (Chase, "W:Wa1,c1,a3:Bc3,b6", "c1-b2 c3-d2 b2-c3 d2:b4 a3:c5:a7", "W:Wc1,e1,e3:BKg1,h2,g5", "e3-f4 g5:e3 e1-f2 e3-d2 c1:e3"), // the man that runs is taken alone
        (CounterGift, "W:We1,b2,b4:BKa5,b6", "b2-c3 b6-c5 b4:d6 a5:d2 e1:c3", "W:Wc1,f2,e3,h4:Bh2,f6", "f2-g3 h2:f4:d2 c1:e3 f6-e5 e3-f4 e5:g3 h4:f2"), // after Black's quiet move White gives, he does not take
        (CrownRefused, "W:Wd2,c5,a7:Bb2,c7", "d2-c3 b2:d4:b6 a7:c5 c7-b6 c5:a7", "W:Wa1,e5,g7:Ba3,b4,c5", "g7-f8 c5-d4 e5:c3:a5 a3-b2 a1:c3"), // a man that can crown does so at once
        (CrownDelayed, "W:Wg1,h2,g7:Ba3,f4", "h2-g3 f4:h2 g7-h8 a3-b2 h8:a1", "W:Wd2,d6,a7:Bb2,f4,d8", "d2-c3 b2:d4 d6-c7 d8:b6 a7:c5:e3:g5"), // the man that could crown never does
        (CrownCaught, "W:Wb2,e3,h6:Ba3,h4", "e3-f4 a3:c1:g5 h6:f4 h4-g3 f4:h2", "W:Wc1,e1,h2,a3:Bb2,c3,a5", "h2-g3 b2-a1 c1-b2 c3-d2 e1:c3 a5-b4 a3:c5"), // the new king is never taken
        (CrownByMove, "W:Wg1,a3,b6:Bh2,g3", "a3-b4 g3-f2 g1:e3 h2-g1 b4-c5 g1:d4 c5:e3", "W:Wb2,d2,b4,d4:Ba3,f4", "b4-c5 a3:c1:e3 d4:f2 f4-e3 f2:d4"), // the man crowns by a capture
        (Leash, "W:Wg5,d6,f6:Bh4,Ka5", "d6-c7 a5:d8 g5-h6 d8:g5 h6:f4 h4-g3 f4:h2", "W:Wa1,b4,a5:Ba3,d6,Kf6", "b4-c5 d6:b4 a5:c3 f6:b2 a1:c3 a3-b2 c3:a1"), // the king captures once only
        (TwoKings, "W:WKf2,Ka7:BKg1,Kb2,h4", "f2-c5 g1:b6 a7:d4:a1 h4-g3 a1-d4 g3-f2 d4:g1", "W:WKg1,e3,b4:Ba3,Ke7,h8", "e3-d4 a3:c5:e3 g1:c5:f8 h8-g7 f8:h6"), // one is not two
        (Staircase, "W:Wd4,h4,Kc5:BKe1,Kf2", "c5-a7 f2:b6 a7:f2 e1:g3 h4:f2", "W:Wa1,d2,f2,b4,h4:BKe1,Kf6", "d2-c3 f6:b2 a1:c3 e1:g3 h4:f2"), // the second king does not take the piece that took the first one
        (Barrier, "W:Wb4,f4,c5:BKh2,a3", "b4-a5 h2:d6:b4 a5:c3 a3-b2 c3:a1", "W:Wb2,h2,f6,Kf8:Bd4,Kh8", "f8-h6 h8:e5 h6-f4 e5:g3 h2:f4 d4-c3 b2:d4"), // the man behind stands there, but the king is not taken at once
        (Turkish, "W:Wd2,f4,d6,h6,Kb8:BKb2,e3,Kg5", "d2-c3 b2:e5:c7 f4:d2 g5:c1 b8:f4 c1:g5 h6:f4", "W:Wf2,c3,g3,f6:BKa5,h6", "g3-h4 a5:e1:g3 h4:f2 h6-g5 f6:h4"), // the king stops because nothing is left to take, also without the taken pieces
        (Arch, "W:Wa1,c3,g3,h4,e5:BKh2,c5", "e5-f6 h2:e5:h8 h4-g5 h8:b2 a1:c3 c5-d4 c3:e5", "W:WKg1,b2,f2,d4:BKa1,c7", "d4-c5 a1:d4:a7 f2-e3 a7:f2 g1:b6:d8"), // the king takes the piece that White has just offered
        (LastStep, "W:We1,d2,d4:Bb2,d6", "d4-e5 d6:f4 d2-e3 f4:d2 e1:c3:a1", "W:Wg1,a7:Bh4,e5", "a7-b8 e5-d4 b8-g3 h4:f2 g1:e3:c5"), // a gift had brought the man there
        (WalledKing, "W:We5,b6,g7:Bb8,Kh8", "e5-f6 b8-a7 b6-c7 a7-b6 c7:a5", "W:We3,c5,Kh8:Bh2,g5,c7", "e3-f4 g5:e3 c5-d6 c7:e5 h8:d4:g1"), // only men are locked
        (NewKing, "W:Wh4,c5,h6:Bc7,h8", "h4-g5 c7-b6 c5:a7 h8-g7 h6:f8", "W:We1,f2:Bb4,f4,b6,d6,e7", "f2-e3 f4:d2 e1:c3:a5:c7:e5 e7-d6 e5:c7"), // four pieces fall, and nobody crowns
        (InFlight, "W:We3,g5,h6:Bg3,b4", "e3-f4 g3:e5 g5-f6 e5:g7 h6:f8:a3", "W:Wd2,c5,b6,a7:Bb2,b8", "d2-c3 b2:d4 c5:e3 b8-c7 b6:d8"), // the man crowns on the last square of the capture
        (KingGiven, "W:Wg3,Kf4,Kf6:Bd2,e3", "f6-c3 e3:g5 c3:e1 g5-f4 g3:e5", "W:Wg5,h6:Bc5,e5,c7,e7", "g5-f6 e7:g5 h6:f4:d6:b8 c5-d4 b8-f4 d4-c3 f4-c1 c3-b2 c1:a3"), // the new king is never taken
        (KingBait, "W:Wg1,a3,Kh8:Bf2,e3", "h8-d4 e3:c5 g1:e3 c5-d4 e3:c5", "W:Wg1,b2,Ka3:Bd2,h2,f4", "b2-c3 d2:b4 a3:d6:g3 h2:f4 g1-f2 f4-e3 f2:d4"), // the king is taken after a capture, not after a quiet move
        (Phoenix, "W:WKc3,h4,b6:BKa5,f8", "c3-f6 a5:d8:g5 h4:f6 f8-e7 f6:d8", "W:Wf4,h4,a7:Bd2,a3,e3,c7,e7", "a7-b8 e3:g5 h4:f6:d8:a5:e1 a3-b2 e1-c3 b2:d4 b8-f4 d4-c3 f4-c1 c3-b2 c1:a3"), // both men had crowned before a king fell
        (TwoCrowned, "W:Wc5,e5,f6:Bd8,Kh8", "c5-d6 d8-c7 d6:b8 h8-g7 f6:h8", "W:WKg1,b4,d4:Ba3,g3,Kc7", "g1-e3 a3:c5 d4:b6:d8 g3-f2 e3:g1"), // one man crowns; the other king was there
        (ThreeCrowned, "W:Wg5,b6,f6,h6,c7:Bb2,Kd2,f2,b4,d4,h4,a7,h8", "c7-b8 a7:c5 b8-d6 c5:e7 f6:d8 h4:f6 d8:g5:c1:a3:c5:e3:g1 h8-g7 h6:f8", "W:Wg3,h4,h6:Be3,e7,h8", "g3-f4 e3:g5 h4:f6:d8 h8-g7 h6:f8"), // two are not three
        (Smaller, "W:Wf2,g5,Kd8:Bb4,d4,Kh4", "f2-e3 h4:f6 d8:h4 d4:f2 h4:e1:a5", "W:Wc1,b2,d2,a3:Bf2,a5", "d2-e3 f2:d4 c1-d2 d4-c3 b2:d4 a5-b4 a3:c5"), // the other captures take the same number
        (Landing, "W:Wa1,g3,Kb8:BKh2,c3", "g3-f4 h2:e5 b8:f4 c3-b2 a1:c3", "W:Wg1,h2,c3,f4:Bg3,c5", "f4-g5 c5-d4 c3:e5 g3-f2 g1:e3"), // the choice is between two pieces
        (Refusal, "W:Wc1,e3,Kb8:Bd2,Kh2,h4", "e3-f4 h2:c7 b8:g3 h4:f2 c1:e3:g1", "W:Wf4,h4,g5:BKd2,a3,g7", "g5-h6 d2:g5 h4:f6:h8 a3-b2 h8:a1"), // the other piece could capture, but never does
        (Between, "W:Wc3,b6,Kf8:Be3,g3,a7", "c3-d4 e3:c5 f8:a3 a7:c5 a3:d6:h2", "W:Wc5,Kf8:Bc3,g5,a7,h8", "c5-b6 a7:c5 f8:b4:d2:h6 h8-g7 h6:f8"), // all other captures come after the strike
        (TwoStrikes, "W:Wb4,a5,Kb8:Bd2,f2,h4,e5,d6,c7", "b4-c5 d6:b4 a5:c3:e1:g3 h4:f2 b8:d6:g3:e1", "W:Wg1,b4,a5:Ba3,g3,e5,b6,c7", "g1-h2 a3:c5 h2:f4:d6:b4 c7-d6 a5:c7:e5"), // the other capture takes two only
        (SameTwice, "W:WKf2,b4,c7:Ba5,g5,b8", "f2-e1 a5:c3 e1:b4 b8:d6 b4:e7:h4", "W:Wb2,b6,e7:Be3,d4,a5", "e7-d8 a5:c7 d8:b6 d4-c3 b2:d4:f2"), // two different pieces strike
        (Rebound, "W:Wg1,f6,a7:Bd4,h4,Kh8", "a7-b8 h8:e5 b8:g3 h4:f2 g1:e3:c5", "W:Wh2,Kc3,c5:Be3,g3,f4,Ka7", "c3-a1 a7:d4 a1:e5 f4:d6 h2:f4:d2 d6-c5 d2-c3 c5-d4 c3:e5"), // the piece that takes back is not taken by the next strike
        (Recall, "W:Wc5,e5,Ka7:Bh2,g5", "e5-f6 g5:e7 c5-d6 e7:c5 a7:g1", "W:Wc1,d2,f4:Bb4,d6,f6", "f4-e5 f6:d4 d2-c3 d4:b2 c1:a3:c5:e7"), // the man captures again, the same way up or down
        (RoundTrip, "W:Wc1,e3,g3:Bd2,g5", "e3-f4 g5:e3 g3-f4 e3:g5 c1:e3 g5-h4 e3-f4 h4-g3 f4:h2", "W:Wb2,d2,a3,f4:Bf2,h4", "d2-e3 f2:d4 b2-c3 d4:b2 a3:c1 h4-g3 f4:h2"), // the man turns, but touches no square a second time
        (Walk, "W:Wc1,g3,b4,Kb6:BKa5", "b6-f2 a5:c3 c1-d2 c3:e1 g3-h4 e1:g3 h4:f2", "W:We3,c5,Ka7:Bh2,b6,e7", "c5-d6 e7:c5 e3-d4 c5:e3 a7:c5:g1"), // two captures are not three
        (Bridge, "W:Wg3,h4:Ba3,e3,g7", "g3-f4 e3:g5 h4:f6:h8 a3-b2 h8:a1", "W:Wb2,g5,Kf8:Ba3,b4,e5", "b2-c3 b4:d2 g5-f6 e5:g7 f8:h6:c1 a3-b2 c1:a3"), // the man captures backwards, but a king takes it
        (Hatch, "W:Wg3,f4,d6:Bh2,d8", "f4-e5 h2:f4 e5:g3 d8-c7 d6:b8", "W:Wg1,d2,h2,e3:Bf2,h4", "h2-g3 f2:d4 g1-f2 d4-c3 d2:b4"), // White makes a free move, but the capture needs no empty square
        (KingLine, "W:We5,c7:Bg3,e7,Kb8", "c7-d8 b8:f4 d8:g5:e3 g3-f2 e3:g1", "W:Wd2,g3,f4,h6:Bb2,h2", "d2-c3 b2:d4 f4-g5 h2:f4 g5:e3:c5"), // a man goes over the empty square, not a king
        (Heel, "W:Wc5,g5,e7:Bh6,d8", "g5-f6 h6-g5 f6:h4 d8:f6 c5-d6 f6-g5 h4:f6", "W:Wg1,f2,f4,h4:BKe1,h6", "f4-g5 e1:g3 h4:f2 h6:f4 g1-h2 f4-e3 f2:d4"), // White captures, and Black takes elsewhere
        (HoleLeft, "W:Wg1,f2,h4:BKe1,h2", "f2-g3 h2:f4 g1-f2 e1:g3 h4:f2 f4-e3 f2:d4", "W:Wa1,e1,c3,b4:Bb2,Ke5", "c3-d4 e5:c3:a5 a1:c3 a5:d2 e1:c3"), // the same black piece goes over the hole
        (BigGift, "W:We3,g3,f4,h6:Bh4,g5", "f4-e5 h4:f2:d4:f6 h6:f4 f6-g5 f4:h6", "W:We1,d2,b4,d4:Bb2,a3", "d2-c3 a3:c5:e3 c3:a1 e3-d2 e1:c3"), // two are not three
        (LongRow, "W:Wd2,f2,h2,c3,e5,g5:Bd4,Kd8", "e5-f6 d4:b2 d2-c3 b2:d4 f2-e3 d4:f2 h2-g3 f2:h4 g5-h6 d8:g5 h6:f4 h4-g3 f4:h2", "W:Wd2,f2,h2,g5,f6:Bb2,Kd8", "d2-c3 b2:d4 f2-e3 d4:f2 h2-g3 f2:h4 g5-h6 d8:g5 h6:f4 h4-g3 f4:h2"), // four are not five
        (TwoTakers, "W:Wc1,b2:Bb4,d4,c7", "b2-c3 d4:b2 c1:a3:c5 c7-b6 c5:a7", "W:Wb2,d2,c3,e5:Bf2,c5", "e5-d6 c5:e7 d2-e3 f2:d4 c3:e5 e7-d6 e5:c7"), // only one man can take each gift
        (EitherWay, "W:Wc3,e5,g7:Bd4,c7", "g7-h8 d4:b2 e5-d6 c7:e5 h8:d4:a1", "W:Wf2,g5,h6:Bh4,e5,e7", "g5-f6 e7:g5 h6:f4:d6 h4-g3 f2:h4"), // two men can take the same piece
        (BigStrike, "W:Wc1,d2,d6:Bb4,d4,f4,f6,b8", "d6-c7 b8:d6 d2-c3 d4:b2 c1:a3:c5:e7:g5:e3", "W:WKc1,f2,c3:Ba3,Kf4,g5,c7", "c3-b4 a3:c5 f2-e3 f4:d2 c1:e3:b6:d8:h4"), // four are not five
        (Loop, "W:Wg5,Kh6:Bc3,e3,f6,c7,e7", "h6-f8 f6:h4 f8:b4:d2:f4:b8 h4-g3 b8:h2", "W:Wd4,b6,Ka7:Bg3,g5,f6,g7,d8", "d4-e5 f6:d4 b6-c7 d8:b6 a7:c5:f2:h4:f6:h8"), // five pieces fall without crossing the way
        (Circle, "W:Wb6,c7:Bc3,e3,a5,a7,e7", "c7-d8 a5:c7 d8:g5:d2:a5:d8 a7-b6 d8:a5", "W:WKg3,Kb8:BKh2,b4,h4,g5,g7", "g3-d6 h2:c7 b8:f4:h6:f8:a3 h4-g3 a3-c5 g3-f2 c5:g1"), // the way is crossed, but ends elsewhere
        (Stairs, "W:Wc1,b2,d4:Bb4,b6,f6", "d4-e5 f6:d4 b2-c3 d4:b2 c1:a3:c5:a7", "W:WKe1,d2:Ba3,f4,b6,d6", "d2-e3 f4:d2 e1:a5:c7:e5 a3-b2 e5:a1"), // the strike uses three directions
        (Arrow, "W:Wg1,f2,Kb4:Bb2,h4,b6", "b4-c3 b2:d4 f2-g3 h4:f2 g1:e3:c5:a7", "W:Wc3,g5,h6:Be3,e5,e7", "c3-d4 e5:c3 g5-f6 e7:g5 h6:f4:d2:b4"), // a man takes three, but with a turn
        (Backwards, "W:Wg5,h6:Be3,d4,e7", "g5-f6 e7:g5 h6:f4:d2 d4-c3 d2:b4", "W:Wg1,Kb8:Bb4,d4,h4,a7", "b8-g3 h4:f2 g1:e3:c5:a3 a7-b6 a3-b4 b6-a5 b4-c5 a5-b4 c5:a3"), // only the last jump goes back
        (Lock, "W:Wg1,d2,h2:Ba3,f4", "h2-g3 f4:h2 d2-c3 a3-b2 c3:a1", "W:We1,a3,e3,f4:Bb4,c5,e7,d8", "f4-e5 d8-c7 e3-d4 c5:e3 a3:c5"), // Black can still move
        (OwnJailer, "W:Wd2,f4,e7,Kg7:BKa1,d8", "g7-h6 d8:f6 f4-e5 f6:d4 d2-c3 d4:b2 h6-c1", "W:Wd2,f2,Kb6:BKg1,h2,b4", "b6-e3 b4-a3 d2-c3 a3-b2 c3:a1"), // no locked piece came by a capture and shuts another in
        (Zugzwang, "W:Wc1,b2,f2,e5,g5:Bh2,a3,f8", "f2-g3 h2:f4:d6 g5-f6 d6-c5 b2-c3", "W:Wf2,a3,d4,a5:Bf4,h4,e7,f8", "d4-e5 f4:d6 a5-b6 d6-c5 b6:d4"), // Black has a move after which White cannot capture
        (Opposition, "W:Wc1,f2,g3,d4,f4:Bh2,c7,h8", "f4-g5 h2:f4:h6 f2-g3 h6-g5 d4-c5 h8-g7 c1-d2 g7-f6 d2-e3 f6-e5 c5-d6 g5-h4 d6:b8 h4:f2:d4 b8:f4 d4-c3 f4-c1", "W:Wb2,e3,b4,f4:Bb6,d6,a7,c7", "b2-a3 b6-a5 b4-c5 d6:b4 a3:c5 c7-b6 e3-d4 a5-b4 c5:a3 b6-c5 d4:b6 a7:c5 f4-e5"), // White has more than one piece left
        (KingHunt, "W:WKa1,c3:Ba3,e5,g5", "c3-b4 a3:c5 a1:f6:h4 c5-d4 h4-g5 d4-c3 g5-c1 c3-b2 c1:a3", "W:Wc3,d4,c5:Bh4,c7,g7", "c5-d6 c7:e5 d4:f6:h8 h4-g3 h8-d4 g3-f2 d4:g1"), // one quiet move of a king is not two
        (ReturnFire, "W:Wb2,a3,d4:Bd2,h2,b6", "b2-c3 d2:b4 a3:c5:a7 h2-g1 d4-c5 g1:b6 a7:c5", "W:WKa1,g1,b2:Bh2,d4,f4", "b2-c3 d4:b2 a1:e5:g3 h2:f4 g1-f2 f4-e3 f2:d4"), // Black takes one piece back
        (LastOne, "W:We3,d4,c5,b6:BKf6", "d4-e5 f6:d4:f2 b6-a7 f2:b6 a7:c5", "W:Wa1,d2,c3,f4:Bf2,h6", "d2-e3 f2:d4:b2 a1:c3 h6-g5 f4:h6"), // two white pieces are left
    ];

    fn types_of(fen: &str, moves: &str) -> Types {
        let first: Position = fen.parse().unwrap();
        tell(&replay(&first.board, moves.split(' ')).unwrap()).types
    }

    #[test]
    fn every_type_is_told_from_what_looks_like_it() {
        let types: Vec<Type> = CASES.iter().map(|c| c.0).chain([Mutual]).collect();
        assert_eq!(types, ALL.iter().map(|t| t.0).collect::<Vec<_>>());
        for &(t, fen, moves, other_fen, other_moves) in CASES {
            assert!(types_of(fen, moves).has(t), "{t:?} not seen in {fen}");
            assert!(!types_of(other_fen, other_moves).has(t), "{t:?} seen in {other_fen}");
        }
    }

    /// Mistakes that were found by hand, and by another program that reads the definitions.
    #[test]
    #[rustfmt::skip]
    fn mistakes_found_by_hand_stay_mended() {
        for (t, yes, fen, moves) in [
            (Clearing, false, "W:Wa1,c1,e1,g1,a3,g3,c5,g5:Bb2,f2,h2,c3,e3,b4,a5,e5,d6,e7", "g3-f4 e5:g3 e1-d2 c3:e1 a1:c3 b4:d2 g5-f6 d6:b4 f6:d8 b4-c3 d8-f6 c3-b2 f6:a1 a5-b4 a3:c5"), // one piece taken is no strike
            (Between, false, "W:Wa1,c1,e1,g1,a3,g3,c5,g5:Bb2,f2,h2,c3,e3,b4,a5,e5,d6,e7", "g3-f4 e5:g3 e1-d2 c3:e1 a1:c3 b4:d2 g5-f6 d6:b4 f6:d8 b4-c3 d8-f6 c3-b2 f6:a1 a5-b4 a3:c5"), // the same
            (FreeTempo, false, "W:We3,g3:Bc3,h4,e5,g5,c7,e7,f8", "e3-d4 h4:f2 d4:f6:d8:a5:e1:h4:f6 f8-e7 f6:d8"), // after White's move the capture takes more than before
            (CounterGift, false, "W:Wd2,e7:Bb4,c5", "e7-f8 b4-a3 f8:b4 a3:c5 d2-c3 c5-d4 c3:e5"), // White takes another piece than the one that Black offers
            (Staircase, false, "W:Wb2,f2,d4,Kc7:Bc3,b4,h4,Kg7", "c7-e5 c3:a1 e5:h8 a1:g7 h8:c3:a5 h4-g3 f2:h4"), // the second king takes something else than the piece that took the first one
            (Barrier, false, "W:Wb2,f4,g5,b6,c7:BKd2,Ka5,e7,g7", "b2-c3 d2:b4 g5-f6 e7:g5:e3 c7-d8 a5:c7 d8:a5:d2:h6:f8"), // a king stands behind, not a man
            (Barrier, false, "W:WKb4,d4,g5:Bf2,e3,Kh6", "b4-c5 h6:f4 c5-a3 e3:c5 a3:d6:g3:e1"), // the king is taken several moves later
            (QuietTwice, true, "W:Wc1:Bd6", "c1-d2 d6-c5 d2-c3 c5-d4 c3:e5"), // a zugzwang without a strike
            (CounterGift, false, "W:Wc1,e1,c3:Bd2,e3,c5", "c3-d4 c5-b4 e1:c3:a5 e3:c5 c1-d2 c5-d4 a5-b6 d4-c3 d2:b4"), // White could take that piece before Black moved it
            (CounterGift, false, "W:Wg1,f2,g3,b4,e5:Bh2,g5,g7,b8,h8", "g3-h4 g5-f4 e5:g3 h2:f4 f2-g3 f4:h2 h4-g5 b8-c7 b4-c5"), // the same: the man was attacked on the square that it left
            (SameTwice, true, "W:Wa1,e3,g3,c7:Bb2,h2,c3", "e3-d4 h2:f4 c7-b8 c3:e5 a1:c3 e5-d4 c3:e5:g3"), // a quiet move of Black in between changes nothing
            (FiringSquare, true, "W:Wd2,g3,Kh8:BKe1,f2,b4,h4", "h8-a1 e1:c3 a1:d4:g1 h4:f2 g1:c5:a3"), // the first of two strikes of the same size
        ] {
            assert_eq!(types_of(fen, moves).has(t), yes, "{t:?} in {fen}");
        }
    }
}
