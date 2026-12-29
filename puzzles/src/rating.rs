//! How hard a puzzle is for people, as an estimate.
//!
//! The formula was fitted to 351 combinations that players of a website had rated by solving them, and tested on 170
//! others: it puts them in nearly the right order (rank correlation 0.76), with a mean error of 260 points. Guessing the
//! mean is wrong by 399. How long an engine needs says much less (0.53).

use crate::solve::{ByBoard, Step, moves_of_black, moves_of_white};
use crate::types::Story;
use shashki::board::White;
use shashki::{Color, Engine, Limits, Move, Network, Options, Position};
use std::sync::Arc;

/// The rating from the surprise of White's moves in bits, the pieces he gives and the other answers that Black has.
pub fn formula(surprise: f64, given: u32, answers: u32) -> f64 {
    1260.0 + 50.0 * surprise + 85.0 * given.min(12) as f64 + 25.0 * answers.min(12) as f64
}

pub struct Rater {
    engine: Engine,
    /// Surprises by the board before the move, with the move. A longer solution shares all but one with the one that it
    /// comes from.
    known: ByBoard<(Move, f64)>,
}

/// Boards to remember.
const MEMORY: usize = 1 << 18;

impl Rater {
    /// Without a network the engine looks with its hand-written evaluation. That is good enough to choose by, not to print.
    pub fn new(network: Option<Arc<Network>>) -> Rater {
        // Hardly anything is kept from one move to the next, so the memory is small and quickly cleared.
        let options = Options { hash_kb: 64, network, ..Default::default() };
        Rater { engine: Engine::new(&options).expect("memory for the search"), known: ByBoard::default() }
    }

    pub fn rating(&mut self, line: &[Step], story: &Story) -> u32 {
        formula(self.surprises(line), story.given, story.branches).round() as u32
    }

    /// How little the moves of White stand out, all together.
    pub fn surprises(&mut self, line: &[Step]) -> f64 {
        if self.known.len() > MEMORY {
            self.known.clear();
        }
        let mut sum = 0.0;
        for step in line {
            sum += match self.known.get(&step.before) {
                Some(&(white, known)) if white == step.white => known,
                _ => {
                    let new = self.surprise(step);
                    self.known.insert(step.before, (step.white, new));
                    new
                }
            };
        }
        sum
    }

    /// How little the right move stands out at the first look, in bits: 0 if it is the obvious one, at most 4.
    fn surprise(&mut self, step: &Step) -> f64 {
        self.engine.new_game();
        let (mut all, mut right) = (0.0, 0.0);
        for &m in moves_of_white(&step.before).iter() {
            let next = step.before.make::<White>(m);
            let score = if moves_of_black(&next).is_empty() {
                1000
            } else {
                self.engine.set_position(Position { board: next, side: Color::Black, quiet_plies: 0 }, &[]);
                -self.engine.go(&Limits::depth(1), |_| ()).score.clamp(-1000, 1000)
            };
            let share = (score as f64 / 100.0).exp();
            all += share;
            if m == step.white {
                right = share;
            }
        }
        (all / right).log2().min(4.0)
    }
}
