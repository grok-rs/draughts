//! Depth-first proof-number search above the published tables. Two questions about the side to move: "can it win?" and "can it at
//! least draw?". A win and a loss rest on finite trees. "Cannot win" and "at least draws" may rest on a repetition that was met on
//! the way; so those answers are gone over at the end: every claim has to follow from claims one move later, as in the paper.
//! Not known here, as in the tables: the rules that end a game as a draw after so many moves.

use std::collections::HashSet;
use std::time::{Duration, Instant};
use stream::{Interval, Pos, Solved};

const NEVER: u32 = 1 << 30;
const HOLD: usize = 0;
const WIN: usize = 1;
/// Entries of the memory for each question: 118 MB for each of the two.
const SIZE: usize = 1 << 22;

#[derive(Clone, Copy, Default)]
struct Entry {
    pos: (u32, u32, u32),
    phi: u32,
    delta: u32,
    work: u32,
    /// Of which position to solve; older ones do not count.
    turn: u32,
}

pub struct Search<'a> {
    tables: &'a Solved,
    memory: [Vec<Entry>; 2],
    turn: u32,
    path: Vec<Pos>,
    nodes: u64,
    turns: u64,
    end: Instant,
    out: bool,
}

const fn key(p: &Pos) -> (u32, u32, u32) {
    (p.own, p.enemy, p.kings)
}

fn slot(p: &Pos) -> usize {
    let mut h = (p.own as u64 | (p.enemy as u64) << 32).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h = (h ^ (h >> 29) ^ p.kings as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((h ^ (h >> 32)) as usize & (SIZE - 1)) & !3
}

fn material(p: &Pos) -> i32 {
    let v = |s: u32| 2 * (s & !p.kings).count_ones() as i32 + 5 * (s & p.kings).count_ones() as i32;
    v(p.own) - v(p.enemy)
}

impl<'a> Search<'a> {
    pub fn new(tables: &'a Solved) -> Self {
        let memory = [vec![Entry::default(); SIZE], vec![Entry::default(); SIZE]];
        Search { tables, memory, turn: 1, path: Vec::new(), nodes: 0, turns: 0, end: Instant::now(), out: false }
    }

    /// At least and at most: 0 loss, 1 draw, 2 win for the side to move, as far as it is found and checked in so many seconds.
    pub fn solve(&mut self, p: &Pos, seconds: f64) -> Interval {
        let known = self.tables.value(p);
        if known.0 == known.1 || seconds <= 0.0 {
            return known;
        }
        let (mut spent, mut slice, mut answer) = (0.0, 0.02f64, [None, None]);
        self.turn += 1;
        while spent < seconds && answer.contains(&None) {
            for q in [WIN, HOLD] {
                if answer[q].is_some() || spent >= seconds {
                    continue;
                }
                let start = Instant::now();
                answer[q] = self.once(p, q, slice.min(seconds - spent));
                spent += start.elapsed().as_secs_f64();
                if answer[WIN] == Some(true) {
                    return (2, 2);
                }
                if answer[HOLD] == Some(false) {
                    return (0, 0);
                }
            }
            slice *= 2.0;
        }
        let low = if answer[HOLD] == Some(true) && self.closed(p, HOLD) { 1 } else { known.0 };
        let high = if answer[WIN] == Some(false) && self.closed(p, WIN) { 1 } else { known.1 };
        (low.max(known.0), high.min(known.1))
    }

    /// The answer to one question, if there is one in time.
    fn once(&mut self, p: &Pos, q: usize, seconds: f64) -> Option<bool> {
        self.end = Instant::now() + Duration::from_secs_f64(seconds);
        self.out = false;
        self.path.clear();
        let (mut phi, mut delta) = self.look(p, q);
        if phi != 0 && delta != 0 {
            (phi, delta) = self.mid(p, q, NEVER, NEVER);
        }
        if phi == 0 { Some(true) } else { (delta == 0).then_some(false) }
    }

    fn get(&self, p: &Pos, q: usize) -> Option<Entry> {
        let s = slot(p);
        self.memory[q][s..s + 4].iter().find(|e| e.turn == self.turn && e.pos == key(p)).copied()
    }

    fn put(&mut self, p: &Pos, q: usize, phi: u32, delta: u32, work: u32) {
        let (s, turn) = (slot(p), self.turn);
        let set = &mut self.memory[q][s..s + 4];
        let worth = |e: &Entry| if e.turn == turn { e.work } else { 0 };
        let same = set.iter().position(|e| e.turn == turn && e.pos == key(p));
        let i = same.unwrap_or_else(|| (0..4).min_by_key(|&i| worth(&set[i])).unwrap());
        let before = if same.is_some() { set[i].work } else { 0 };
        set[i] = Entry { pos: key(p), phi, delta, work: before.saturating_add(work.max(1)), turn };
    }

    /// What tables and rules say about the question, or a first guess of the work from the material.
    fn look(&mut self, p: &Pos, q: usize) -> (u32, u32) {
        if let Some(e) = self.get(p, q) {
            return (e.phi, e.delta);
        }
        self.nodes += 1;
        if self.nodes & 255 == 0 && Instant::now() >= self.end {
            self.out = true;
        }
        let (low, high) = self.tables.value(p);
        let need = if q == WIN { 2 } else { 1 };
        let (phi, delta) = if low >= need {
            (0, NEVER)
        } else if high < need {
            (NEVER, 0)
        } else {
            let mut m = material(p);
            if p.has_capture() {
                m = -100;
                p.captures(&mut |c| {
                    m = m.max(-material(&c));
                    false
                });
            }
            let crowd = p.pieces().saturating_sub(9) as i32;
            let (up, down) = (m.max(0), (-m).max(0));
            let guess = if q == WIN {
                (1 + crowd + (6 - m).max(0), 1 + crowd / 2 + 2 * up)
            } else {
                (1 + crowd / 2 + 2 * down, 1 + crowd + (6 + m).max(0))
            };
            (guess.0 as u32, guess.1 as u32)
        };
        self.put(p, q, phi, delta, 1);
        (phi, delta)
    }

    fn mid(&mut self, p: &Pos, q: usize, most_phi: u32, most_delta: u32) -> (u32, u32) {
        let before = self.nodes;
        let next = p.successors();
        self.path.push(*p);
        let deep = self.path.len() > 300;
        let r = loop {
            self.turns += 1;
            if self.turns & 255 == 0 && Instant::now() >= self.end {
                self.out = true;
            }
            let (mut least, mut second, mut best, mut sum, mut of_best) = (NEVER, NEVER, 0, 0u32, 0);
            for (i, c) in next.iter().enumerate() {
                // The same position with the same side to move, an even number of moves ago, is a draw: no win for the side
                // that wants one, and enough for the side that holds.
                let again = deep || c.kings != 0 && self.path.iter().rev().skip(1).step_by(2).take(40).any(|x| x == c);
                let (phi, delta) = if !again {
                    self.look(c, 1 - q)
                } else if q == WIN {
                    (0, NEVER)
                } else {
                    (NEVER, 0)
                };
                if delta < least {
                    (second, least, best, of_best) = (least, delta, i, phi);
                } else {
                    second = second.min(delta);
                }
                sum = (sum + phi).min(NEVER);
            }
            if least >= most_phi || sum >= most_delta || least == 0 || sum == 0 || self.out {
                break (least, sum);
            }
            let delta = most_phi.min(second.saturating_add(second / 4 + 1)).min(NEVER);
            let phi = if most_delta >= NEVER { NEVER } else { most_delta - sum + of_best };
            self.mid(&next[best], 1 - q, phi, delta);
        };
        self.path.pop();
        let work = (self.nodes - before).min(1 << 28) as u32;
        let (phi, delta) = match r {
            (0, _) => (0, NEVER),
            (_, 0) => (NEVER, 0),
            (phi, delta) => (phi.min(NEVER - 1), delta.min(NEVER - 1)),
        };
        self.put(p, q, phi, delta, work);
        (phi, delta)
    }

    /// Whether "cannot win" (WIN refuted) or "at least draws" (HOLD proved) follows from claims one move later, all the way.
    fn closed(&self, p: &Pos, q: usize) -> bool {
        let mut seen = HashSet::from([(*p, q)]);
        let mut open = vec![(*p, q)];
        while let Some((p, q)) = open.pop() {
            let (low, high) = self.tables.value(&p);
            if if q == WIN { high <= 1 } else { low >= 1 } {
                continue;
            }
            if q == WIN {
                // Every move must leave the opponent a way to hold.
                for c in p.successors() {
                    if self.tables.value(&c).0 >= 1 {
                        continue;
                    }
                    if self.get(&c, HOLD).is_none_or(|e| e.phi != 0) {
                        return false;
                    }
                    if seen.insert((c, HOLD)) {
                        open.push((c, HOLD));
                    }
                }
            } else {
                // One move is enough after which the opponent cannot win.
                let next = p.successors();
                if next.iter().any(|c| self.tables.value(c).1 <= 1) {
                    continue;
                }
                let Some(c) = next.into_iter().find(|c| self.get(c, WIN).is_some_and(|e| e.delta == 0)) else { return false };
                if seen.insert((c, WIN)) {
                    open.push((c, WIN));
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stream::class::{Class, Drawer};
    use stream::random::Random;

    const SECONDS: f64 = 0.02;

    /// Three pieces above tables with two: what the search claims must not contradict what it claims one move later. Draws of kings have
    /// no end, so with so little time most of them stay open.
    #[test]
    fn claims_do_not_contradict_the_next_move() {
        let tables = Solved::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../stream/tests/tables")).unwrap();
        let (mut search, mut random, mut exact) = (Search::new(&tables), Random::new(1), [0; 3]);
        for class in Class::all(3) {
            let drawer = Drawer::new(&class);
            for p in std::iter::repeat_with(|| drawer.draw(&mut random).0).filter(|p| !p.has_capture() && p.has_quiet()).take(8) {
                assert_eq!(tables.value(&p), (0, 2), "three pieces have no table");
                let (low, high) = search.solve(&p, SECONDS);
                let mut best = (0, 0);
                for next in p.successors() {
                    let (low, high) = search.solve(&next, SECONDS);
                    best = (best.0.max(2 - high), best.1.max(2 - low));
                }
                assert!(low <= best.1 && best.0 <= high, "{p:?}: {low} to {high}, and {best:?} from the next move");
                if low == high {
                    exact[low as usize] += 1;
                }
            }
        }
        assert!(exact[0] > 5 && exact[2] > 5, "lost, drawn, won: {exact:?}");
    }
}
