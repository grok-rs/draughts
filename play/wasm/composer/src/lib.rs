//! Composes puzzles in a browser: public code only, without a network or endgame tables. `play/composer.js` runs it.
use puzzles::compose::{Composer, Order, Puzzle};
use puzzles::refute::{Attempt, Judge, attempt};
use puzzles::solve::moves_of_white;
use puzzles::{texts, white_to_move};
use shashki::Board;
use std::cell::RefCell;
use std::collections::HashSet;

/// Proofs that succeed are short, and those that fail take all they are allowed.
const PROOF: [Attempt; 1] = [attempt(CAP, 2_000, 10, false)];
const CAP: usize = 300;
/// Puzzles with so many pieces, as far as it can be had.
const PIECES: u32 = 12;

struct State {
    composer: Composer,
    /// Moves of White that a puzzle needs at least.
    shortest: usize,
    /// The proved ones, the best last, each with the number of positions in its proof.
    proved: Vec<(Puzzle, usize)>,
    /// Boards that had no proof.
    refuted: HashSet<Board>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with_borrow(|s| s.as_ptr())
}

/// Begins with nothing. The same seed composes the same puzzles.
#[unsafe(no_mangle)]
pub extern "C" fn start(seed: u32, shortest: usize) {
    let shortest = shortest.clamp(4, 10);
    // Four moves come by themselves, and a reward for them would only make the boards emptier.
    let moves = if shortest > 4 { shortest as u32 } else { 0 };
    let order = Order { pieces: PIECES, moves, clear: true, ..Order::default() };
    let mut judge = Judge::new(None);
    judge.ways = &PROOF;
    let composer = Composer::new((seed as u64).wrapping_mul(1_000_003), judge, order);
    STATE.set(Some(State { composer, shortest, proved: Vec::new(), refuted: HashSet::new() }));
}

/// Tries so many boards.
#[unsafe(no_mangle)]
pub extern "C" fn search(boards: u32) {
    STATE.with_borrow_mut(|state| {
        let Some(State { composer: c, .. }) = state else { return };
        let mut pool: Vec<(f64, Board)> = c.kinds.values().map(|p| (p.score, p.board)).collect();
        pool.sort_by(|x, y| y.0.total_cmp(&x.0));
        let pool: Vec<Board> = pool.into_iter().map(|x| x.1).collect();
        for _ in 0..boards {
            c.attempt(&pool);
        }
    })
}

/// Tries to prove the best puzzle that is better than the proved ones. Those without a proof go, so that the next
/// ones descend from puzzles that can be proved. Returns whether there was one to try.
#[unsafe(no_mangle)]
pub extern "C" fn prove() -> bool {
    STATE.with_borrow_mut(|state| {
        let Some(State { composer: c, shortest, proved, refuted }) = state else { return false };
        // At least four moves, and a first move that gives nothing away, as in the collection.
        let fits = |p: &Puzzle| {
            (*shortest..=14).contains(&p.line.len()) && !p.line[0].white.is_capture() && moves_of_white(&p.board).len() > 1
        };
        c.kinds.retain(|_, p| !refuted.contains(&p.board));
        // One that had no proof may have taken the place of a proved one.
        for (p, _) in proved.iter() {
            c.keep(p.clone());
        }
        let best = c.kinds.values().filter(|p| fits(p) && !p.proved).max_by(|x, y| x.score.total_cmp(&y.score));
        let Some(p) = best.filter(|p| proved.last().is_none_or(|(q, _)| q.score < p.score)).cloned() else { return false };
        let mut better = c.polish(p.clone());
        refuted.insert(p.board);
        if !fits(&better) {
            return true;
        }
        match c.prove(&better, PROOF.len()) {
            Some(positions) => {
                better.proved = true;
                refuted.remove(&better.board);
                proved.push((better, positions));
                proved.sort_by(|(x, _), (y, _)| x.score.total_cmp(&y.score));
            }
            None => _ = refuted.insert(better.board),
        }
        true
    })
}

/// Describes the best proved puzzle, and returns the length of the description, or 0 if there is none.
#[unsafe(no_mangle)]
pub extern "C" fn best() -> usize {
    STATE.with_borrow(|state| {
        state.as_ref().and_then(|s| s.proved.last()).map_or(0, |(p, positions)| {
            OUTPUT.with_borrow_mut(|out| {
                *out = describe(p, *positions);
                out.len()
            })
        })
    })
}

fn describe(p: &Puzzle, positions: usize) -> String {
    let list = |items: Vec<String>| items.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(",");
    format!(
        "{{\"fen\":\"{}\",\"moves\":[{}],\"ideas\":[{}],\"length\":{},\"locked\":{},\"score\":{:.1},\"proof\":{positions}}}",
        white_to_move(&p.board),
        list(texts(p)),
        list(p.story.names().iter().map(|s| s.to_string()).collect()),
        p.line.len(),
        p.story.locked,
        p.score,
    )
}
