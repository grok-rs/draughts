//! Fills up a collection: several composers at work, always for that of which there is too little.

use crate::check::Checker;
use crate::collection::{Collection, FULL, is_hard, is_short};
use crate::compose::{Composer, Order, Puzzle, STOPPED, Strike, from_corner};
use crate::random::Random;
use crate::rating::Rater;
use crate::refute::{Judge, SHORT};
use crate::roots::Roots;
use crate::types::Types;
use crate::{climb, quiet};
use shashki::{Network, Tables};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Boards that a composer tries before it begins again with nothing, about three seconds. A life gives few families,
/// and twice as long a life gives hardly more of them.
const LIFE: u64 = 50_000;
/// Zugzwangs that a composer of quiet play goes back from in one life, which takes as long.
const ROOTS: usize = 3;
/// Puzzles of one life that are proved, and boards for one proof before other attempts are made.
const HARVEST: usize = 30;
const PROOF: u64 = 20_000;
/// The same for a hard strike. A life seldom has more than one, and with 20,000 nearly half of them were lost here.
const PROOF_HARD: u64 = 200_000;
/// The life of a composer of hard strikes, which takes about as long: boards for a beginning, and then parents to go back
/// from.
const FIRST: u64 = 20_000;
const CLIMB: usize = 8_000;
/// Pieces that it wants on a board, and proofs that may fail before it gives up.
const CROWD: u32 = 16;
const FAILURES: usize = 4;

pub struct Plan {
    pub end: Instant,
    pub threads: u64,
    pub seed: u64,
    /// What every puzzle has to be like.
    pub order: Order,
    /// Sets of types to look for, each by itself.
    pub goals: Vec<Types>,
    /// So many families each of them should have.
    pub floor: usize,
    /// The share of the lives that go to hard strikes. It needs tables of four pieces.
    pub hard: f64,
    /// The share of the other lives that go to quiet play. It needs tables of four pieces.
    pub quiet: f64,
    pub tables: Option<Arc<Tables>>,
    pub network: Option<Arc<Network>>,
}

/// What the composers share.
pub struct Shelf {
    pub collection: Collection,
    roots: Roots,
    /// Lives spent on each goal, and how many of them on hard strikes.
    pub lives: Vec<usize>,
    pub hard: usize,
    /// Boards tried by the composers of strikes.
    pub tried: u64,
}

/// What a life is for.
struct Task {
    order: Order,
    is_hard: bool,
    is_calm: bool,
    /// Main strikes that are in the collection.
    known: HashSet<Strike>,
}

impl Shelf {
    /// The goal with the fewest puzzles. A life without a find counts like a find, or the rarest type would take all the
    /// time.
    fn next(&mut self, plan: &Plan) -> Task {
        // Whether the next life after so many is one of this share of them.
        let is_due = |share: f64, lives: usize| (share * (lives + 1) as f64) as usize > (share * lives as f64) as usize;
        let lives = self.lives.iter().sum::<usize>();
        let is_hard = is_due(plan.hard, lives);
        let is_calm = !is_hard && is_due(plan.quiet, lives - self.hard);
        let rarest = |calm_only: bool| {
            let fits = |i: &usize| !calm_only || (plan.goals[*i].0 & STOPPED.0 != 0) == is_calm;
            (0..plan.goals.len()).filter(fits).min_by_key(|&i| self.collection.with(plan.goals[i]) + self.lives[i])
        };
        let i = rarest(true).or_else(|| rarest(false)).expect("a goal");
        self.lives[i] += 1;
        self.hard += is_hard as usize;
        let (plenty, corner) = (self.collection.plenty(), self.collection.corners_full());
        Task {
            order: Order { wanted: plan.goals[i], plenty, corner, ..plan.order },
            is_hard,
            is_calm,
            known: self.collection.strikes.keys().copied().collect(),
        }
    }

    /// How much a puzzle is missed: nothing if there is enough of all that it shows, or no place for it.
    fn need(&self, p: &Puzzle, order: &Order, plan: &Plan) -> f64 {
        let types = p.story.types;
        let wanted = types.has_all(order.wanted);
        if !wanted && (types.0 & order.plenty.0 != 0 || order.corner && from_corner(&p.line))
            || is_short(&p.line) && self.collection.short_full()
        {
            return 0.0;
        }
        let have = plan.goals.iter().filter(|g| types.has_all(**g)).map(|g| self.collection.with(*g));
        have.filter(|n| *n < plan.floor).map(|n| 1.0 / (1 + n) as f64).sum::<f64>() + if wanted { 1.0 } else { 0.0 }
    }
}

struct Worker<'a> {
    plan: &'a Plan,
    shelf: &'a Mutex<Shelf>,
    strikes: Composer,
    checker: Checker,
    calm: Option<quiet::Composer>,
    /// The next life has it, and no other has the same.
    seed: u64,
}

impl Worker<'_> {
    fn work(&mut self) {
        while Instant::now() < self.plan.end {
            let task = self.shelf.lock().unwrap().next(self.plan);
            match self.calm.take_if(|_| task.is_calm || task.is_hard) {
                Some(mut composer) => {
                    if task.is_hard {
                        self.strike_hard(&mut composer, task.order, task.known);
                    } else {
                        self.play_quietly(&mut composer, &task.order);
                    }
                    self.calm = Some(composer);
                }
                None => self.strike(task.order, task.known),
            }
            self.seed += 1;
        }
    }

    /// Whether it is what every puzzle has to be like, is missed, and finds a place.
    fn wants(&self, p: &Puzzle, order: &Order) -> bool {
        let shelf = self.shelf.lock().unwrap();
        self.is_right(p) && shelf.need(p, order, self.plan) > 0.0 && shelf.collection.place(p).is_some()
    }

    fn is_right(&self, p: &Puzzle) -> bool {
        self.plan.order.fits(p) && p.board.piece_count() >= self.plan.order.pieces
    }

    fn keep(&mut self, p: Puzzle) -> bool {
        let rating = self.plan.network.is_some().then(|| self.checker.rating(&p.line, &mut self.strikes.rater).0);
        self.shelf.lock().unwrap().collection.add(p, rating).expect("the puzzle can be written")
    }

    /// The life of a composer of strikes.
    fn strike(&mut self, mut order: Order, known: HashSet<Strike>) {
        // Small boards are found more easily.
        if self.seed % 3 == 2 {
            order.pieces = order.pieces.max(FULL);
        }
        self.strikes.begin(self.seed, order);
        self.strikes.known = known;
        let (from, end) = (Instant::now(), self.plan.end);
        // What is found has to be proved, also in the last life.
        self.strikes.search(LIFE, || end.saturating_duration_since(Instant::now()) < from.elapsed() / 10);
        let mut found: Vec<(f64, Puzzle)> = self.strikes.best().into_iter().map(|p| (0.0, p)).collect();
        found.retain(|x| self.is_right(&x.1));
        {
            let mut shelf = self.shelf.lock().unwrap();
            shelf.tried += self.strikes.tried;
            found.iter_mut().for_each(|x| x.0 = shelf.need(&x.1, &order, self.plan));
        }
        // Where they are missed alike the more beautiful one stays first.
        found.sort_by(|x, y| y.0.total_cmp(&x.0));
        let mut proofs = 0;
        self.checker.set_boards(PROOF);
        for (_, p) in found {
            if proofs == HARVEST {
                break;
            }
            if !self.wants(&p, &order) {
                continue;
            }
            proofs += 1;
            let p = self.strikes.polish(p);
            if self.wants(&p, &order)
                && let Some(proof) = self.checker.whole(&p.line)
            {
                let p = self.checker.stripped(p.line, proof);
                if self.wants(&p, &order) {
                    self.keep(p);
                }
            }
        }
    }

    /// Whether it is hard, full and even, shows what was asked for, and finds a place.
    fn is_steep(&mut self, p: &Puzzle) -> bool {
        self.is_right(p)
            && self.plan.goals.iter().any(|g| p.story.types.has_all(*g))
            && is_hard(p, self.strikes.rater.rating(&p.line, &p.story))
            && self.shelf.lock().unwrap().collection.place(p).is_some()
            // Last, because it needs proofs: what comes after the first zugzwang does not count.
            && is_hard(p, self.checker.rating(&p.line, &mut self.strikes.rater).0)
    }

    /// The life of a composer of hard strikes. It goes back with the means of quiet play.
    fn strike_hard(&mut self, back: &mut quiet::Composer, order: Order, known: HashSet<Strike>) {
        self.strikes.begin(self.seed, Order { steep: true, pieces: order.pieces.max(CROWD), ..order });
        self.strikes.known = known;
        back.random = Random(self.seed);
        let (from, end) = (Instant::now(), self.plan.end);
        let late = || end.saturating_duration_since(Instant::now()) < from.elapsed() / 10;
        self.strikes.search(FIRST, late);
        climb::climb(back, &mut self.strikes, CLIMB, &late);
        self.shelf.lock().unwrap().tried += self.strikes.tried;
        self.keep_steep(back);
    }

    /// Proves the best that the composer of strikes has, and keeps what is hard.
    fn keep_steep(&mut self, back: &mut quiet::Composer) {
        self.checker.set_boards(PROOF_HARD);
        let mut failures = 0;
        for p in self.strikes.best() {
            if failures == FAILURES {
                break;
            }
            // `climb` has had quick looks only. They are wrong about one or two steps in a hundred.
            if !self.is_steep(&p) || !p.line.iter().all(|s| back.stands(s)) {
                continue;
            }
            let p = Puzzle::new(back.polished(p.line));
            if !self.is_steep(&p) {
                continue;
            }
            let Some(proof) = self.checker.whole(&p.line) else {
                failures += 1;
                continue;
            };
            let p = self.checker.stripped(p.line, proof);
            if self.is_steep(&p) {
                self.keep(p);
            }
        }
    }

    /// The life of a composer of quiet play: what leads to a few zugzwangs.
    fn play_quietly(&mut self, composer: &mut quiet::Composer, order: &Order) {
        let late = || Instant::now() >= self.plan.end;
        for _ in 0..ROOTS {
            // A hard one is welcome also if there is enough of all that it shows.
            let offer = &mut |p: &Puzzle| (self.wants(p, order) || self.is_steep(p)) && (p.proof == 0 || self.keep(p.clone()));
            let root = composer.roots.last().copied();
            if !composer.next(&late, offer) {
                let shelf = self.shelf;
                return composer.begin(self.seed, &|b| shelf.lock().unwrap().roots.visits(b), &late);
            }
            // A visit that was cut short does not count.
            if let Some(root) = root.filter(|_| !late()) {
                self.shelf.lock().unwrap().roots.visit(&root).expect("the visit can be written");
            }
        }
    }
}

/// Composes until the time is up. Every puzzle is in the file as soon as it is proved.
pub fn fill(collection: Collection, roots: Roots, plan: &Plan) -> Shelf {
    let shelf = Mutex::new(Shelf { collection, roots, lives: vec![0; plan.goals.len()], hard: 0, tried: 0 });
    std::thread::scope(|scope| {
        for t in 0..plan.threads {
            let shelf = &shelf;
            scope.spawn(move || {
                let checker = Checker::new(plan.tables.clone(), PROOF, &SHORT);
                let calm = (plan.tables.clone().filter(|_| plan.quiet > 0.0 || plan.hard > 0.0))
                    .map(|t| quiet::Composer::new(t, plan.network.clone()));
                let seed = plan.seed.wrapping_mul(1_000_003) + (t << 32);
                let mut strikes = Composer::new(seed, Judge::new(plan.tables.clone()), plan.order);
                strikes.rater = Rater::new(plan.network.clone());
                Worker { plan, shelf, strikes, checker, calm, seed }.work();
            });
        }
    });
    shelf.into_inner().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proof::tests::tables;
    use crate::solve::replay;
    use shashki::Position;

    /// Runs `test` with a worker that has a file of its own and until `end`.
    fn with_worker(name: &str, tables: Arc<Tables>, end: Instant, test: impl FnOnce(&mut Worker)) {
        let file = std::env::temp_dir().join(format!("puzzles-{}-{name}", std::process::id()));
        let path = file.to_str().unwrap();
        let (collection, roots) = (Collection::open(path).unwrap(), Roots::beside(path).unwrap());
        let shelf = Mutex::new(Shelf { collection, roots, lives: vec![0], hard: 0, tried: 0 });
        let plan = Plan {
            end,
            threads: 1,
            seed: 1,
            order: Order::default(),
            goals: vec![Types::default()],
            floor: 1,
            hard: 1.0,
            quiet: 0.0,
            tables: Some(tables.clone()),
            network: None,
        };
        test(&mut Worker {
            plan: &plan,
            shelf: &shelf,
            strikes: Composer::new(1, Judge::new(Some(tables.clone())), plan.order),
            checker: Checker::new(Some(tables), PROOF, &SHORT),
            calm: None,
            seed: 1,
        });
        std::fs::remove_file(path).unwrap();
        let _ = std::fs::remove_file(format!("{path}.roots"));
    }

    /// With as many boards as an ordinary strike has, this one had no proof.
    #[test]
    fn a_hard_strike_has_time_for_its_proof() {
        let Some(tables) = tables(4) else { return };
        with_worker("hard", tables.clone(), Instant::now(), |worker| {
            let board = "W:Wb2,f2,d4,Ke5,c7,g7:Bd2,e3,b4,d6,b8,h8".parse::<Position>().unwrap().board;
            let moves = "f2-g3 h8:f6 d4:f2 d6:f4:h2 f2-g3 h2:f4 b2-a3 b8:d6 a3:c5:e7:g5:e3:c1";
            let line = replay(&board, moves.split(' ')).unwrap();
            assert!(worker.checker.whole(&line).is_none());
            worker.strikes.keep(Puzzle::new(line));
            let mut back = quiet::Composer::new(tables, None);
            // It climbs nowhere, and only sets how far Black may be behind.
            climb::climb(&mut back, &mut worker.strikes, 0, &|| false);
            worker.keep_steep(&mut back);
            assert_eq!(worker.shelf.lock().unwrap().collection.puzzles, 1);
        });
    }

    /// A zugzwang from which it has gone back is noted, if the time was not up, and the next garden does not give it again.
    #[test]
    fn visits_are_counted() {
        let Some(tables) = tables(4) else { return };
        let root = "B:Wf6:Bh6,h8".parse::<Position>().unwrap().board;
        let now = Instant::now();
        for (end, visits) in [(now, 0), (now + std::time::Duration::from_secs(3_600), 1)] {
            with_worker("visits", tables.clone(), end, |worker| {
                let mut calm = quiet::Composer::new(tables.clone(), None);
                calm.roots.push(root);
                worker.play_quietly(&mut calm, &Order::default());
                assert_eq!(worker.shelf.lock().unwrap().roots.visits(&root), visits);
                assert!(!calm.roots.contains(&root) && calm.roots.is_empty() == (visits == 0));
            });
        }
    }
}
