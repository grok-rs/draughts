//! Composes puzzles in a browser: public code only, without a network or endgame tables. `play/composer.js` runs it.
use puzzles::collection::fields;
use puzzles::compose::{Composer, Order, Puzzle, makes};
use puzzles::refute::{Attempt, Judge, attempt};
use puzzles::solve::Boards;
use puzzles::types::Types;
use std::cell::RefCell;

/// Proofs that succeed are short, and those that fail take all they are allowed.
const PROOF: [Attempt; 1] = [attempt(CAP, 2_000, 10, false)];
const CAP: usize = 300;
/// Puzzles with so many pieces, as far as it can be had.
const PIECES: u32 = 12;

struct State {
    composer: Composer,
    /// The proved ones, the best last.
    proved: Vec<Puzzle>,
    /// Boards that had no proof.
    refuted: Boards,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with_borrow(|s| s.as_ptr())
}

fn say(text: String) -> usize {
    OUTPUT.with_borrow_mut(|out| {
        *out = text;
        out.len()
    })
}

fn list<'a>(items: impl Iterator<Item = &'a str>) -> String {
    format!("[\"{}\"]", items.collect::<Vec<_>>().join("\",\""))
}

/// Lists the types that can be asked for, and returns the length of the list.
#[unsafe(no_mangle)]
pub extern "C" fn types() -> usize {
    say(list(makes().map(|(_, name)| name)))
}

/// Begins with nothing. The same numbers compose the same puzzles. `wanted` is the place of a type in the list of
/// `types`, counted from 1; with 0, which is also what a call without it gives, every type will do.
#[unsafe(no_mangle)]
pub extern "C" fn start(seed: u32, shortest: usize, wanted: usize) {
    let wanted = wanted.checked_sub(1).and_then(|i| makes().nth(i)).map_or(Types::default(), |(t, _)| Types::of(&[t]));
    let order = Order { wanted, pieces: PIECES, shortest: shortest.clamp(4, 10), clear: true, ..Order::default() };
    let mut judge = Judge::new(None);
    judge.ways = &PROOF;
    let composer = Composer::new((seed as u64).wrapping_mul(1_000_003), judge, order);
    STATE.set(Some(State { composer, proved: Vec::new(), refuted: Boards::default() }));
}

/// Tries so many boards.
#[unsafe(no_mangle)]
pub extern "C" fn search(boards: u32) {
    STATE.with_borrow_mut(|state| {
        if let Some(state) = state {
            state.composer.search(boards as u64, || false);
        }
    })
}

/// Tries to prove the best puzzle that is better than the proved ones. Those without a proof go, so that the next
/// ones descend from puzzles that can be proved. Returns whether there was one to try.
#[unsafe(no_mangle)]
pub extern "C" fn prove() -> bool {
    STATE.with_borrow_mut(|state| {
        let Some(State { composer: c, proved, refuted }) = state else { return false };
        c.kinds.retain(|_, p| !refuted.contains(&p.board));
        // One that had no proof may have taken the place of a proved one.
        for p in proved.iter() {
            c.keep(p.clone());
        }
        let best = c.best().into_iter().find(|p| c.order.fits(p) && p.proof == 0);
        let Some(p) = best.filter(|p| proved.last().is_none_or(|q| q.score < p.score)) else { return false };
        refuted.insert(p.board);
        let mut better = c.polish(p);
        if !c.order.fits(&better) {
            return true;
        }
        match c.prove(&better, PROOF.len()) {
            Some(positions) => {
                better.proof = positions;
                refuted.remove(&better.board);
                proved.push(better);
                proved.sort_by(|x, y| x.score.total_cmp(&y.score));
            }
            None => _ = refuted.insert(better.board),
        }
        true
    })
}

/// Describes the best proved puzzle, and returns the length of the description, or 0 if there is none.
#[unsafe(no_mangle)]
pub extern "C" fn best() -> usize {
    STATE.with_borrow(|state| state.as_ref().and_then(|s| s.proved.last()).map_or(0, |p| say(describe(p))))
}

/// The fields that a line of the collection has, and two that `puzzles.json` has in their place.
fn describe(p: &Puzzle) -> String {
    let locked = p.line[p.line.len() - 1].middle().black.count_ones();
    format!("{{{},\"ideas\":{},\"locked\":{locked}}}", fields(p), list(p.story.types.names()))
}
