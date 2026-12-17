//! What happens in a solution, read from the moves themselves.

use crate::solve::Step;
use shashki::bitboard::{Bits, RANK_8};
use shashki::board::{Black, White};
use shashki::movegen::has_capture;
use shashki::{Board, Move};

/// One diagonal step; 32 is off the board and stays there.
pub fn neighbour(s: u32, d: u32) -> u32 {
    if s < 32 { shashki::bitboard::neighbour(s, d as usize) } else { 32 }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Idea {
    /// A black piece is made to capture its way to a square where it is taken or locked later.
    Pull,
    /// A capture takes a black piece away from a square that White needs empty.
    TakeAway,
    /// White gives up a piece because it stands in White's own way.
    Clearing,
    /// The game ends with black pieces that cannot move.
    Lock,
    /// A capture stops because the pieces just taken are still on the board.
    Turkish,
    /// A man becomes a king.
    Promotion,
    /// A man becomes a king in the middle of a capture and goes on as one.
    PromotionInFlight,
    /// White waits: Black need not capture, and every move loses.
    Wait,
    /// White captures in between, not only at the end.
    Between,
    /// The last strike takes five or more.
    BigStrike,
    /// One move gives away three or more.
    BigGift,
}

pub const ALL: [(Idea, &str); 11] = [
    (Idea::Pull, "pull"),
    (Idea::TakeAway, "take away"),
    (Idea::Clearing, "clearing the way"),
    (Idea::Lock, "lock"),
    (Idea::Turkish, "Turkish strike"),
    (Idea::Promotion, "new king"),
    (Idea::PromotionInFlight, "king in mid-capture"),
    (Idea::Wait, "quiet wait"),
    (Idea::Between, "capture in between"),
    (Idea::BigStrike, "big final strike"),
    (Idea::BigGift, "big gift"),
];

#[derive(Clone, Debug)]
pub struct Story {
    pub ideas: u16,
    /// White pieces given away.
    pub given: u32,
    /// Black pieces taken by the last move.
    pub strike: u32,
    /// Black pieces that stay and cannot move.
    pub locked: u32,
    /// Pieces that neither move nor are taken nor hold a lock.
    pub idle: u32,
    /// Moves by White that are not captures.
    pub quiet: u32,
    /// Black pieces that were pulled to their square, taken away, or both.
    pub dragged: u32,
    /// How many different white pieces move.
    pub actors: u32,
    /// Extra choices of Black that also lose.
    pub branches: u32,
}

/// Squares a capture passes over or lands on, for any one way to play it.
fn route(b: &Board, m: Move) -> u32 {
    let text = shashki::Position { board: *b, side: shashki::Color::White, quiet_plies: 0 }.move_text(m);
    let squares: Vec<u32> =
        text.split([':', '-']).filter_map(shashki::bitboard::parse_square).collect();
    let mut set = 0;
    for pair in squares.windows(2) {
        for d in 0..4 {
            let (mut s, mut line) = (neighbour(pair[0], d), 0u32);
            while s < 32 {
                line |= 1 << s;
                if s == pair[1] {
                    set |= line;
                    break;
                }
                s = neighbour(s, d);
            }
        }
    }
    set & !m.captured()
}

/// Whether a capture would go on if the pieces it took left the board at once.
fn stopped_by_taken<const WHITE: bool>(after: &Board, m: Move) -> bool {
    if m.captured().count_ones() < 2 {
        return false;
    }
    let only = Board {
        white: if WHITE { m.to_bit() } else { after.white },
        black: if WHITE { after.black } else { m.to_bit() },
        kings: after.kings,
    };
    // The other pieces of the same side still block, so they stay as pieces that cannot be taken.
    let others = if WHITE { after.white } else { after.black } & !m.to_bit();
    if others & around(m.to()) != 0 {
        return false;
    }
    if WHITE { has_capture::<White>(&only) } else { has_capture::<Black>(&only) }
}

fn around(s: u32) -> u32 {
    let mut set = 0;
    for d in 0..4 {
        let mut t = neighbour(s, d);
        while t < 32 {
            set |= 1 << t;
            t = neighbour(t, d);
        }
    }
    set
}

pub fn tell(line: &[Step]) -> Story {
    let mut ideas = 0u16;
    let mut add = |i: Idea| ideas |= 1 << i as u8;
    let last = line.last().expect("a solution has moves");
    let end = last.middle();
    let first = line[0].before;
    let (mut given, mut quiet, mut dragged, mut branches) = (0, 0, 0, 0);
    let mut touched = 0u32; // squares of the first board whose piece moved or was taken
    // Where each piece of the first board stands now, by its first square.
    let mut now: Vec<(u32, u32)> = Bits(first.occupied()).map(|s| (s, s)).collect();
    let mut actors = 0u32;
    for (i, step) in line.iter().enumerate() {
        let later = &line[i + 1..];
        let mut play = |m: Move, white: bool| {
            let mut mover = 32;
            now.retain_mut(|(origin, at)| {
                if m.captured() >> *at & 1 != 0 {
                    touched |= 1 << *origin;
                    return false;
                }
                if *at == m.from() {
                    touched |= 1 << *origin;
                    mover = *origin;
                    *at = m.to();
                }
                true
            });
            if white && mover < 32 {
                actors |= 1 << mover;
            }
        };
        play(step.white, true);
        if let Some(b) = step.black {
            play(b, false);
        }
        let king_before = step.before.kings >> step.white.from() & 1 != 0;
        if !king_before && step.white.king_after() != 0 {
            add(Idea::Promotion);
            if RANK_8 >> step.white.to() & 1 == 0 {
                add(Idea::PromotionInFlight);
            }
        }
        if !step.white.is_capture() {
            quiet += 1;
        } else if i + 1 < line.len() {
            add(Idea::Between);
        }
        if stopped_by_taken::<true>(&step.middle(), step.white) {
            add(Idea::Turkish);
        }
        let Some(black) = step.black else { continue };
        branches += step.replies as u32 - 1;
        if !black.is_capture() {
            add(Idea::Wait);
            continue;
        }
        let gift = black.captured().count_ones();
        given += gift;
        if gift >= 3 {
            add(Idea::BigGift);
        }
        let after = step.middle().make::<Black>(black);
        if stopped_by_taken::<false>(&after, black) {
            add(Idea::Turkish);
        }
        // Is the piece taken later on the square it was pulled to, or locked there?
        let mut at = black.to_bit();
        let mut moved_on = false;
        for s in later {
            if s.white.captured() & at != 0 {
                if !moved_on {
                    add(Idea::Pull);
                    dragged += 1;
                }
                at = 0;
                break;
            }
            if let Some(b) = s.black
                && b.from_bit() == at
            {
                at = b.to_bit();
                moved_on = true;
            }
        }
        if at != 0 && !moved_on && end.black & at != 0 {
            add(Idea::Pull);
            dragged += 1;
        }
        // Does White pass over a square that this capture emptied?
        for s in later {
            let used = route(&s.before, s.white);
            if used & black.from_bit() != 0 {
                add(Idea::TakeAway);
            }
            if used & black.captured() != 0 {
                add(Idea::Clearing);
            }
        }
    }
    let strike = last.white.captured().count_ones();
    if strike >= 5 {
        add(Idea::BigStrike);
    }
    let locked = end.black.count_ones();
    if locked > 0 {
        add(Idea::Lock);
    }
    let holding = if locked > 0 { Bits(end.black).fold(0, |set, s| set | near(s)) } else { 0 };
    Story {
        ideas,
        given,
        strike,
        locked,
        idle: (first.occupied() & !touched & !holding & !(end.black)).count_ones(),
        quiet,
        dragged,
        actors: actors.count_ones(),
        branches,
    }
}

/// The squares one and two steps away: what can keep a man from moving.
fn near(s: u32) -> u32 {
    let mut set = 0;
    for d in 0..4 {
        let t = neighbour(s, d);
        if t < 32 {
            set |= 1 << t;
            let u = neighbour(t, d);
            if u < 32 {
                set |= 1 << u;
            }
        }
    }
    set
}

impl Story {
    pub fn has(&self, i: Idea) -> bool {
        self.ideas >> i as u8 & 1 != 0
    }

    pub fn names(&self) -> Vec<&'static str> {
        ALL.iter().filter(|(i, _)| self.has(*i)).map(|(_, n)| *n).collect()
    }
}
