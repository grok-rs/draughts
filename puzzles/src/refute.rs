//! That a white move does *not* win.
//!
//! `suspicious` asks the engine, which is quick and can be wrong. `holds` proves it: it collects a set of positions in
//! which Black always has a move that stays inside the set, whatever White does, and none of which is lost. Then White
//! cannot win from any of them, however long the game. The engine only suggests the moves.

use crate::solve::{moves_of_black, moves_of_white};
use shashki::board::{Black, White};
use shashki::egdb::Outcome;
use shashki::{Board, Color, Engine, Limits, Options, Position, Tables};
use std::collections::HashSet;
use std::sync::Arc;

pub struct Judge {
    engine: Engine,
    tables: Option<Arc<Tables>>,
}

fn position(b: &Board, side: Color) -> Position {
    Position { board: *b, side, quiet_plies: 0 }
}

impl Judge {
    pub fn new(tables: Option<Arc<Tables>>) -> Judge {
        let options = Options { hash_kb: 8 << 10, tables: tables.clone(), ..Default::default() };
        Judge { engine: Engine::new(&options).expect("memory for the search"), tables }
    }

    /// What the tables know: whether White wins.
    fn table_win(&self, b: &Board, side: Color) -> Option<bool> {
        let outcome = self.tables.as_ref()?.outcome(&position(b, side))?;
        Some(match side {
            Color::White => matches!(outcome, Outcome::Win(_)),
            Color::Black => matches!(outcome, Outcome::Loss(_)),
        })
    }

    /// Whether White may be winning on a board with Black to move.
    pub fn suspicious(&mut self, b: &Board, nodes: u64) -> bool {
        if let Some(win) = self.table_win(b, Color::Black) {
            return win;
        }
        if moves_of_black(b).is_empty() {
            return true;
        }
        self.engine.set_position(position(b, Color::Black), &[]);
        self.engine.go(&Limits::nodes(nodes), |_| ()).score < 0
    }

    /// Proves that White does not win on a board with Black to move. `None` if it cannot, within `cap` decisions of
    /// Black; otherwise how many it took.
    pub fn holds(&mut self, b: &Board, cap: usize, nodes: u64) -> Option<usize> {
        let mut inside = HashSet::from([*b]);
        let mut open = vec![*b];
        let mut decisions = 0;
        while let Some(at) = open.pop() {
            match self.table_win(&at, Color::Black) {
                Some(true) => return None,
                Some(false) => continue,
                None => (),
            }
            let replies = moves_of_black(&at);
            if replies.is_empty() {
                return None;
            }
            decisions += 1;
            if decisions > cap {
                return None;
            }
            let after = |m| at.make::<Black>(m);
            // A reply that settles it at once, or the engine's.
            let settled = replies.iter().map(|&m| after(m)).find(|next| {
                self.table_win(next, Color::White) == Some(false)
                    || self.table_win(next, Color::White).is_none()
                        && moves_of_white(next).iter().all(|&w| inside.contains(&next.make::<White>(w)))
            });
            let next = match settled {
                Some(next) => next,
                None if replies.len() == 1 => after(replies[0]),
                None => {
                    self.engine.set_position(position(&at, Color::Black), &[]);
                    let info = self.engine.go(&Limits::nodes(nodes), |_| ());
                    after(info.best().unwrap_or(replies[0]))
                }
            };
            if let Some(win) = self.table_win(&next, Color::White) {
                if win {
                    return None;
                }
                continue;
            }
            for &w in moves_of_white(&next).iter() {
                let follow = next.make::<White>(w);
                if inside.insert(follow) {
                    open.push(follow);
                }
            }
        }
        Some(decisions)
    }
}
