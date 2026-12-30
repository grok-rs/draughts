//! Proofs that White wins, or that White does not win, whoever is to move.
//!
//! The search goes depth first by proof numbers and is steered by short looks of the engine. The proof itself does not
//! rest on them: it is a finite tree that ends in the tables or where a side has no move. A repetition counts against
//! the claim, so that Black holds only by repeating moves is not proved here; the attempts in `refute` can do that.
//! `check` then goes over the tree with the rules and the tables only. A win keeps to the 15 king moves after which a
//! game is drawn; "White does not win" needs no such count.

use crate::position;
use crate::solve::{Boards, ByBoard};
use shashki::board::DRAW_PLIES;
use shashki::egdb::Outcome;
use shashki::{Board, Color, Engine, Limits, Move, Options, Position, Tables};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;

/// More than any proof number that is not settled.
const NEVER: u32 = 1 << 30;
/// Positions for a look at a board that is new. Few: the search looks again below it.
const GLANCE: u64 = 20;
/// The longest way from the first board. Only kings that wander about go so far.
const DEEPEST: usize = 200;
/// Boards to remember.
const MEMORY: usize = 1_500_000;

#[derive(Clone, Copy)]
struct Entry {
    /// How far the claim is from being proved, and from being refuted.
    pn: u32,
    dn: u32,
    /// The moment of the proof. It rests on boards with smaller numbers only, so it cannot run in a circle.
    at: u32,
    /// Plies until a capture or a man's move, or the end: what a win needs of the drawing rule.
    plies: u32,
}

impl Entry {
    /// The claim is true at once, and what makes it so lies `plies` ahead.
    fn proved(plies: u32) -> Entry {
        Entry { pn: 0, dn: NEVER, at: 0, plies }
    }
}

pub struct Prover {
    tables: Option<Arc<Tables>>,
    engine: Engine,
    /// The claim is that White wins; or else that White does not.
    win: bool,
    /// Boards with Black to move on which it is proved that White does not win, here or in another way. A proof of that
    /// claim may end there.
    pub safe: Boards,
    /// Boards with Black to move, and with White to move.
    known: [ByBoard<Entry>; 2],
    path: Vec<(Board, bool)>,
    clock: u32,
    left: u64,
    /// Positions that the engine has looked at, here and in the attempts of a judge, and how many it may.
    pub looks: u64,
    pub most: u64,
    /// After this moment there are no more proofs. The numbers of boards alone allow minutes.
    pub deadline: Option<Instant>,
    /// Set from outside, it ends the search at once.
    pub stop: Arc<AtomicBool>,
}

fn side(white: bool) -> Color {
    if white { Color::White } else { Color::Black }
}

fn moves(b: &Board, white: bool) -> Vec<(Move, Board)> {
    let p = position(b, side(white));
    p.legal_moves().iter().map(|&m| (m, p.make(m).board)).collect()
}

/// What the tables say about a win of White.
pub fn table_win(tables: Option<&Tables>, p: &Position) -> Option<bool> {
    let outcome = tables?.outcome(p)?;
    Some(if p.side == Color::White { matches!(outcome, Outcome::Win(_)) } else { matches!(outcome, Outcome::Loss(_)) })
}

impl Prover {
    /// The engine has no network: with one it settles as much, but takes four times as long.
    pub fn new(tables: Option<Arc<Tables>>, win: bool) -> Prover {
        let options = Options { hash_kb: 4 << 10, tables: tables.clone(), ..Default::default() };
        let engine = Engine::new(&options).expect("memory for the search");
        Prover {
            tables,
            engine,
            win,
            safe: Boards::default(),
            known: Default::default(),
            path: Vec::new(),
            clock: 0,
            left: 0,
            looks: 0,
            most: u64::MAX,
            deadline: None,
            stop: Arc::default(),
        }
    }

    pub fn late(&self) -> bool {
        self.looks >= self.most || self.stop.load(Relaxed) || self.deadline.is_some_and(|d| Instant::now() >= d)
    }

    pub fn forget(&mut self) {
        self.known = Default::default();
        self.safe.clear();
    }

    /// The number of boards in a proof of the claim that has passed the check; `None` if none was found with so many
    /// boards looked at. What is proved once is remembered.
    pub fn prove(&mut self, p: &Position, boards: u64) -> Option<usize> {
        if self.known.iter().map(HashMap::len).sum::<usize>() > MEMORY {
            self.known = Default::default();
        }
        let white = p.side == Color::White;
        self.left = boards;
        self.path.clear();
        let first = self.leaf(&p.board, white);
        let pn = if first.pn == 0 || first.dn == 0 { first.pn } else { self.search(&p.board, white, NEVER, NEVER) };
        let proof = if pn == 0 { self.check(p)? } else { return None };
        if !self.win {
            self.safe.extend(proof.iter().filter(|x| !x.1).map(|x| x.0));
        }
        Some(proof.len())
    }

    /// Whether it is proved, perhaps elsewhere, that White does not win.
    fn is_safe(&self, b: &Board, white: bool) -> bool {
        !self.win && !white && self.safe.contains(b)
    }

    /// What the rules or the tables say about the claim, and the plies until something changes for good.
    fn settled(&self, b: &Board, white: bool) -> Option<(bool, u32)> {
        let p = position(b, side(white));
        let (white_wins, plies) = match self.tables.as_ref().and_then(|t| t.outcome(&p)) {
            Some(Outcome::Draw) => (false, 0),
            Some(Outcome::Win(n)) => (white, n),
            Some(Outcome::Loss(n)) => (!white, n),
            None if p.legal_moves().is_empty() => (!white, 0),
            None => return None,
        };
        Some((white_wins == self.win, plies))
    }

    fn leaf(&mut self, b: &Board, white: bool) -> Entry {
        let (known, is_safe) = (self.known[white as usize].get(b), self.is_safe(b, white));
        if let Some(&e) = known.filter(|e| e.pn == 0 || !is_safe) {
            return e;
        }
        if is_safe {
            // It is not noted in `known`, where `check` would look for the rest of the proof.
            return Entry::proved(0);
        }
        let e = match self.settled(b, white) {
            Some((true, plies)) => Entry::proved(plies),
            Some((false, _)) => Entry { pn: NEVER, dn: 0, at: 0, plies: 0 },
            None => {
                self.engine.set_position(position(b, side(white)), &[]);
                let info = self.engine.go(&Limits::nodes(GLANCE), |_| ());
                self.looks += info.nodes;
                let score = info.score * if white == self.win { 1 } else { -1 };
                // How far the side with the claim is from a clear win, in steps of less than half a man.
                let crowd = b.piece_count().saturating_sub(self.tables.as_ref().map_or(5, |t| t.max_pieces()));
                let (pn, dn) = (1 + crowd + (900 - score).max(0) as u32 / 40, 1 + score.clamp(0, 1_200) as u32 / 60);
                Entry { pn, dn, at: 0, plies: 0 }
            }
        };
        self.known[white as usize].insert(*b, e);
        e
    }

    /// Whether the win still stands after a move to this board: the drawing rule allows no more than its plies.
    fn in_time(&self, m: Move, plies: u32) -> bool {
        !self.win || m.is_irreversible() || plies < DRAW_PLIES
    }

    /// Looks below a board until one of its numbers reaches its limit. Returns its proof number.
    fn search(&mut self, b: &Board, white: bool, most_pn: u32, most_dn: u32) -> u32 {
        self.left = if self.late() { 0 } else { self.left.saturating_sub(1) };
        let next = moves(b, white);
        // The side with the claim needs one good move, the other has to be answered in all.
        let own = white == self.win;
        self.path.push((*b, white));
        let deep = self.path.len() > DEEPEST;
        let (pn, dn) = loop {
            // `key` is the number for which one move is enough, `other` the one that adds up.
            let (mut least, mut second, mut best, mut sum, mut other_of_best) = (NEVER, NEVER, 0, 0u32, 0);
            for (i, (m, c)) in next.iter().enumerate() {
                let again = deep || c.kings != 0 && self.path.iter().rev().take(60).any(|(p, w)| p == c && *w != white);
                let e = self.leaf(c, !white);
                let (pn, dn) = if again || e.pn == 0 && !self.in_time(*m, e.plies) { (NEVER, 0) } else { (e.pn, e.dn) };
                let (key, other) = if own { (pn, dn) } else { (dn, pn) };
                if key < least {
                    (second, least, best, other_of_best) = (least, key, i, other);
                } else {
                    second = second.min(key);
                }
                sum = (sum + other).min(NEVER);
            }
            let (pn, dn) = if own { (least, sum) } else { (sum, least) };
            if pn >= most_pn || dn >= most_dn || pn == 0 || dn == 0 || self.left == 0 {
                break (pn, dn);
            }
            // The best move until it is clearly worse than the second, so that the search does not hop about.
            let (most_key, most_sum) = if own { (most_pn, most_dn) } else { (most_dn, most_pn) };
            let key = most_key.min(second.saturating_add(second / 4 + 1)).min(NEVER);
            let sum = if most_sum >= NEVER { NEVER } else { most_sum - sum + other_of_best };
            let (pn, dn) = if own { (key, sum) } else { (sum, key) };
            self.search(&next[best].1, !white, pn, dn);
        };
        self.path.pop();
        let entry = if pn == 0 {
            self.clock += 1;
            let plies = next.iter().filter_map(|(m, c)| {
                let e = self.known[!white as usize].get(c).filter(|e| e.pn == 0 && self.in_time(*m, e.plies))?;
                Some(1 + if m.is_irreversible() { 0 } else { e.plies })
            });
            let plies = if own { plies.min() } else { plies.max() };
            Entry { pn: 0, dn: NEVER, at: self.clock, plies: plies.unwrap_or(0) }
        } else {
            // A refutation may rest on a repetition, which need not come about on another way here.
            let (pn, dn) = if pn >= NEVER { (NEVER - 1, 1) } else { (pn, dn) };
            Entry { pn, dn, at: 0, plies: 0 }
        };
        self.known[white as usize].insert(*b, entry);
        entry.pn
    }

    /// Goes over a proof without the engine and without trusting the search, which only says where to look: every board
    /// has to be settled by rules or tables, or to rest on boards with smaller numbers. Returns them, with whether White is
    /// to move.
    fn check(&self, p: &Position) -> Option<HashSet<(Board, bool)>> {
        let start = (p.board, p.side == Color::White);
        let (mut seen, mut open, mut inner) = (HashSet::from([start]), vec![start], Vec::new());
        while let Some((b, white)) = open.pop() {
            if let Some((good, _)) = self.settled(&b, white) {
                if !good {
                    return None;
                }
                continue;
            }
            let proved = |b: &Board, white: bool| self.known[white as usize].get(b).filter(|e| e.pn == 0).copied();
            let Some(own) = proved(&b, white) else {
                if self.is_safe(&b, white) {
                    continue;
                }
                return None;
            };
            let rests = |(m, c): &(Move, Board)| {
                let e = match self.settled(c, !white) {
                    Some((good, plies)) => good.then_some(Entry::proved(plies)),
                    None if self.is_safe(c, !white) => Some(Entry::proved(0)),
                    None => proved(c, !white).filter(|e| e.at < own.at),
                };
                e.map(|e| if m.is_irreversible() { 0 } else { e.plies })
            };
            let next = moves(&b, white);
            let needed: Vec<(Move, Board)> = if white == self.win {
                vec![*next.iter().filter(|x| rests(x).is_some()).min_by_key(|x| rests(x))?]
            } else {
                next.iter().all(|x| rests(x).is_some()).then_some(next)?
            };
            open.extend(needed.iter().map(|x| (x.1, !white)).filter(|x| seen.insert(*x)));
            inner.push((own.at, b, white, needed));
        }
        if self.win {
            // From the leaves up: how many plies in a row go by without a capture or a man's move.
            inner.sort_unstable_by_key(|x| x.0);
            let mut plies: [ByBoard<u32>; 2] = Default::default();
            for (_, b, white, needed) in &inner {
                let mut most = 0;
                for (m, c) in needed {
                    let n = plies[!white as usize].get(c).copied().or_else(|| Some(self.settled(c, !white)?.1))?;
                    if n > DRAW_PLIES {
                        return None;
                    }
                    most = most.max(1 + if m.is_irreversible() { 0 } else { n });
                }
                plies[*white as usize].insert(*b, most);
            }
            let first = plies[start.1 as usize].get(&start.0).copied().or_else(|| Some(self.settled(&start.0, start.1)?.1))?;
            if first + p.quiet_plies > DRAW_PLIES {
                return None;
            }
        }
        Some(seen)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::random::Random;

    /// The tables of up to so many pieces, and no more of those that are there: a search with more finds other puzzles.
    pub fn tables(pieces: u32) -> Option<Arc<Tables>> {
        let tables = Tables::open_to("../shashki/db", pieces as usize).ok().filter(|t| t.max_pieces() >= pieces);
        if tables.is_none() {
            eprintln!("skipped: no endgame tables of {pieces} pieces");
        }
        tables.map(Arc::new)
    }

    /// With tables for three pieces the claims about four are proved exactly where the tables for four agree.
    #[test]
    fn proofs_agree_with_the_tables() {
        let Some(tables) = tables(4) else { return };
        let small = Arc::new(Tables::open_to("../shashki/db", 3).unwrap());
        let [mut wins, mut holds] = [true, false].map(|win| Prover::new(Some(small.clone()), win));
        let mut r = Random(5);
        let (mut boards, mut open) = (0, 0);
        while boards < 1_000 {
            let mut b = Board { white: 0, black: 0, kings: 0 };
            for i in 0..4 {
                let s = r.pick(!b.occupied()).unwrap();
                *(if i < 2 { &mut b.white } else { &mut b.black }) |= 1 << s;
                b.kings |= (r.chance(0.3) as u32) << s;
            }
            if !b.is_valid() {
                continue;
            }
            let side = if r.chance(0.5) { Color::White } else { Color::Black };
            let p = Position { board: b, side, quiet_plies: 0 };
            let is_win = match tables.outcome(&p).unwrap() {
                Outcome::Win(_) => side == Color::White,
                Outcome::Loss(_) => side == Color::Black,
                Outcome::Draw => false,
            };
            let proofs = [wins.prove(&p, 3_000), holds.prove(&p, 3_000)].map(|n| n.is_some());
            assert!(!proofs[is_win as usize], "{p}");
            open += !proofs[!is_win as usize] as u32;
            boards += 1;
        }
        println!("{open} of {boards} are open");
        assert!(open < boards / 10);
    }

    /// What the search claims is not taken for granted.
    #[test]
    fn a_wrong_claim_does_not_pass_the_check() {
        let Some(tables) = tables(4) else { return };
        let p: Position = "W:Wc1,e1,g1,h2:Bb8,d8,f8,h8".parse().unwrap();
        let mut wins = Prover::new(Some(tables), true);
        wins.known[1].insert(p.board, Entry { pn: 0, dn: NEVER, at: 9, plies: 1 });
        assert_eq!(wins.check(&p), None);
    }

    /// Three kings against one on the main road win, but not if the 15 moves are nearly over.
    #[test]
    fn a_win_has_to_come_in_time() {
        let Some(tables) = tables(4) else { return };
        let mut wins = Prover::new(Some(tables), true);
        let mut p: Position = "W:WKd2,Kd4,Kf6:BKc7".parse().unwrap();
        assert!(wins.prove(&p, 1_000).is_some());
        p.quiet_plies = 28;
        assert!(wins.prove(&p, 1_000).is_none());
    }
}
