//! What a table with men only WOULD say about a position, without the table: a search down to the tables that are there.
//!
//! It costs a millisecond where a table costs a microsecond, but it needs no machine hours before the first answer. So it shows
//! what the next table is worth, and it can label some positions above the last table.

use crate::pass::Known;
use stream::class::Class;
use stream::{Interval, Pos};

/// Answers about a position: for each of four questions whether it was asked, and the answer.
#[derive(Clone, Copy, Default)]
struct Entry {
    p: Option<Pos>,
    plies: u8,
    asked: u8,
    yes: u8,
}

pub struct Search<'a> {
    known: &'a Known,
    memory: Vec<Entry>,
    /// Positions of the present question, and how many are allowed.
    pub nodes: u64,
    pub limit: u64,
}

/// "Is the value at least `least` (1 or 2), if what is unknown counts as `doubt`?"
#[derive(Clone, Copy)]
struct Question {
    least: u8,
    doubt: bool,
}

impl Question {
    fn bit(self) -> u8 {
        1 << ((self.least - 1) * 2 + self.doubt as u8)
    }

    /// What the other side must deny for a yes.
    fn turned(self) -> Question {
        Question { least: 3 - self.least, doubt: !self.doubt }
    }
}

const MEMORY_BITS: u32 = 22;

fn place(p: &Pos, plies: u8) -> usize {
    let mut x = (p.own as u64) << 32 | p.enemy as u64;
    x ^= (p.kings as u64 | (plies as u64) << 40).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ x >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x = (x ^ x >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    (x >> (64 - MEMORY_BITS)) as usize
}

impl<'a> Search<'a> {
    pub fn new(known: &'a Known, limit: u64) -> Search<'a> {
        Search { known, memory: vec![Entry::default(); 1 << MEMORY_BITS], nodes: 0, limit }
    }

    /// The value, or `None` if a question took more than `limit` positions.
    pub fn value(&mut self, p: &Pos) -> Option<Interval> {
        let mut ask = |least, doubt| {
            self.nodes = 0;
            let (question, plies) = (Question { least, doubt }, self.known.plies);
            self.quick(p, plies, question).map_or_else(|| self.slow(p, plies, question), Some)
        };
        let low = if !ask(1, false)? { 0 } else { 1 + ask(2, false)? as u8 };
        let high = if low == 2 || ask(2, true)? { 2 } else { ask(1, true)? as u8 };
        Some((low, high))
    }

    /// The answer if a table or the memory has it.
    fn quick(&self, p: &Pos, plies: u8, question: Question) -> Option<bool> {
        let of = |(low, high): Interval| {
            if low >= question.least {
                true
            } else if high < question.least {
                false
            } else {
                question.doubt
            }
        };
        if p.own == 0 {
            return Some(false);
        }
        if p.enemy == 0 {
            return Some(true);
        }
        if p.pieces() <= self.known.border && p.own.count_ones() <= 6 && p.enemy.count_ones() <= 6 {
            return Some(of(self.known.below.value(p)));
        }
        let capture = p.has_capture();
        if p.kings == 0
            && !capture
            && let Some(ours) = self.known.ours.as_ref().filter(|t| t.table(&Class::of(p)).is_some())
        {
            return Some(of(ours.value(p)));
        }
        let entry = &self.memory[place(p, plies)];
        if entry.asked & question.bit() != 0 && entry.plies == plies && entry.p == Some(*p) {
            return Some(entry.yes & question.bit() != 0);
        }
        (p.kings != 0 && plies == 0 && !capture).then(|| question.doubt && p.has_quiet())
    }

    fn slow(&mut self, p: &Pos, plies: u8, question: Question) -> Option<bool> {
        self.nodes += 1;
        if self.nodes > self.limit {
            return None;
        }
        let capture = p.has_capture();
        let mut list: Vec<(i32, Pos, u8)> = Vec::with_capacity(16);
        let mut yes = false;
        {
            let this = &*self;
            let mut one = |q: Pos| {
                let left = if q.kings == 0 {
                    this.known.plies
                } else if capture || p.kings == 0 {
                    plies
                } else {
                    plies - 1
                };
                match this.quick(&q, left, question.turned()) {
                    Some(answer) => yes = !answer,
                    None => {
                        // Few enemy pieces first, and then replies that are forced.
                        let pieces = q.own.count_ones() as i32 - q.enemy.count_ones() as i32;
                        list.push((16 * pieces + 6 * !q.has_capture() as i32, q, left));
                    }
                }
                yes
            };
            if capture {
                p.captures(&mut one)
            } else {
                p.quiets(&mut one)
            };
        }
        if !yes {
            list.sort_by_key(|x| x.0);
            for (_, q, left) in &list {
                let answer = match self.quick(q, *left, question.turned()) {
                    Some(answer) => answer,
                    None => self.slow(q, *left, question.turned())?,
                };
                if !answer {
                    yes = true;
                    break;
                }
            }
        }
        let entry = &mut self.memory[place(p, plies)];
        if entry.p != Some(*p) || entry.plies != plies {
            *entry = Entry { p: Some(*p), plies, asked: 0, yes: 0 };
        }
        entry.asked |= question.bit();
        entry.yes |= if yes { question.bit() } else { 0 };
        Some(yes)
    }
}
