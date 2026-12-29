//! How hard a puzzle is for people, as an estimate.
//!
//! The formula was fitted to 351 combinations that players of a website had rated by solving them, and tested on 170
//! others: it puts them in nearly the right order (rank correlation 0.76), with a mean error of 260 points. Guessing the
//! mean is wrong by 399. How long an engine needs says much less (0.53).

use crate::solve::{Step, moves_of_black, moves_of_white};
use crate::types::Story;
use shashki::board::White;
use shashki::{Color, Engine, Limits, Network, Options, Position};
use std::sync::Arc;

pub struct Rater(Engine);

impl Rater {
    pub fn new(network: Arc<Network>) -> Rater {
        // Hardly anything is kept from one move to the next, so the memory is small and quickly cleared.
        Rater(Engine::new(&Options { hash_kb: 64, network: Some(network), ..Default::default() }).expect("memory for the search"))
    }

    pub fn rating(&mut self, line: &[Step], story: &Story) -> u32 {
        let surprise: f64 = line.iter().map(|step| self.surprise(step)).sum();
        let (given, answers) = (story.given.min(12) as f64, story.branches.min(12) as f64);
        (1260.0 + 50.0 * surprise + 85.0 * given + 25.0 * answers).round() as u32
    }

    /// How little the right move stands out at the first look, in bits: 0 if it is the obvious one, at most 4.
    fn surprise(&mut self, step: &Step) -> f64 {
        self.0.new_game();
        let (mut all, mut right) = (0.0, 0.0);
        for &m in moves_of_white(&step.before).iter() {
            let next = step.before.make::<White>(m);
            let score = if moves_of_black(&next).is_empty() {
                1000
            } else {
                self.0.set_position(Position { board: next, side: Color::Black, quiet_plies: 0 }, &[]);
                -self.0.go(&Limits::depth(1), |_| ()).score.clamp(-1000, 1000)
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
