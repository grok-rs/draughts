//! Fills up a collection: several composers at work, always for that of which there is too little.

use crate::check::Checker;
use crate::collection::{Collection, is_short};
use crate::compose::{Composer, Order, Puzzle, STOPPED, Strike, from_corner};
use crate::quiet;
use crate::rating::Rater;
use crate::refute::{Judge, SHORT};
use crate::types::Types;
use shashki::{Network, Tables};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Boards that a composer tries before it begins again with nothing, about three seconds. A life gives few families,
/// and twice as long a life gives hardly more of them.
const LIFE: u64 = 50_000;
/// Zugzwangs that a composer of quiet play goes back from in one life, which takes as long.
const ROOTS: usize = 6;
/// Puzzles of one life that are proved, and boards for one proof before other attempts are made.
const HARVEST: usize = 30;
const PROOF: u64 = 20_000;
/// Every third life wants boards with so many pieces, because small ones are found more easily.
const FULL: u32 = 12;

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
    /// The share of the lives that go to quiet play. It needs tables of four pieces.
    pub quiet: f64,
    pub tables: Option<Arc<Tables>>,
    pub network: Option<Arc<Network>>,
}

/// What the composers share.
pub struct Shelf {
    pub collection: Collection,
    /// Lives spent on each goal.
    pub lives: Vec<usize>,
    /// Boards tried by the composers of strikes.
    pub tried: u64,
}

/// What a life is for.
struct Task {
    order: Order,
    is_calm: bool,
    /// Main strikes that are in the collection.
    known: HashSet<Strike>,
}

impl Shelf {
    /// The goal with the fewest puzzles. A life without a find counts like a find, or the rarest type would take all the
    /// time.
    fn next(&mut self, plan: &Plan) -> Task {
        let life = self.lives.iter().sum::<usize>();
        let share = |lives: usize| (plan.quiet * lives as f64) as usize;
        let is_calm = share(life + 1) > share(life);
        let rarest = |calm_only: bool| {
            let fits = |i: &usize| !calm_only || (plan.goals[*i].0 & STOPPED.0 != 0) == is_calm;
            (0..plan.goals.len()).filter(fits).min_by_key(|&i| self.collection.with(plan.goals[i]) + self.lives[i])
        };
        let i = rarest(true).or_else(|| rarest(false)).expect("a goal");
        self.lives[i] += 1;
        let (plenty, corner) = (self.collection.plenty(), self.collection.corners_full());
        Task {
            order: Order { wanted: plan.goals[i], plenty, corner, ..plan.order },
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
    rater: Option<Rater>,
    /// The next life has it, and no other has the same.
    seed: u64,
}

impl Worker<'_> {
    fn work(&mut self) {
        while Instant::now() < self.plan.end {
            let task = self.shelf.lock().unwrap().next(self.plan);
            match self.calm.take_if(|_| task.is_calm) {
                Some(mut composer) => {
                    self.play_quietly(&mut composer, &task.order);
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
        let rating = self.rater.as_mut().map(|r| r.rating(&p.line, &p.story));
        self.shelf.lock().unwrap().collection.add(p, rating).expect("the puzzle can be written")
    }

    /// The life of a composer of strikes.
    fn strike(&mut self, mut order: Order, known: HashSet<Strike>) {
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

    /// The life of a composer of quiet play: what leads to a few zugzwangs.
    fn play_quietly(&mut self, composer: &mut quiet::Composer, order: &Order) {
        let late = || Instant::now() >= self.plan.end;
        for _ in 0..ROOTS {
            let offer = &mut |p: &Puzzle| self.wants(p, order) && (p.proof == 0 || self.keep(p.clone()));
            if !composer.next(&late, offer) {
                return composer.begin(self.seed, &late);
            }
        }
    }
}

/// Composes until the time is up. Every puzzle is in the file as soon as it is proved.
pub fn fill(collection: Collection, plan: &Plan) -> Shelf {
    let shelf = Mutex::new(Shelf { collection, lives: vec![0; plan.goals.len()], tried: 0 });
    std::thread::scope(|scope| {
        for t in 0..plan.threads {
            let shelf = &shelf;
            scope.spawn(move || {
                let checker = Checker::new(plan.tables.clone(), PROOF, &SHORT);
                let calm = plan.tables.clone().filter(|_| plan.quiet > 0.0).map(quiet::Composer::new);
                let seed = plan.seed.wrapping_mul(1_000_003) + (t << 32);
                let strikes = Composer::new(seed, Judge::new(plan.tables.clone()), plan.order);
                Worker { plan, shelf, strikes, checker, calm, rater: plan.network.clone().map(Rater::new), seed }.work();
            });
        }
    });
    shelf.into_inner().unwrap()
}
