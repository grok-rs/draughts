//! The zugzwangs from which quiet play has gone back, for all threads and, in a file beside the collection, for the programs
//! that go on with it. The good small ones come up in garden after garden, one of them in 300 of 1,260, and what they lead to
//! has soon been found.

use crate::position;
use crate::solve::ByBoard;
use shashki::{Board, Color, Position};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Result, Write};

pub struct Roots {
    path: String,
    visits: ByBoard<u32>,
}

impl Roots {
    /// Those of the collection in this file, which has to be open: then no other program writes to theirs, either. There is a
    /// line for each visit. Half a line, left by a program that was stopped, goes, and what is no position does not count.
    pub fn beside(collection: &str) -> Result<Roots> {
        let path = format!("{collection}.roots");
        let text = fs::read(&path).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(Vec::new()) } else { Err(e) })?;
        let whole = text.iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
        if whole < text.len() {
            OpenOptions::new().write(true).open(&path)?.set_len(whole as u64)?;
        }
        let mut visits = ByBoard::default();
        for p in String::from_utf8_lossy(&text[..whole]).lines().filter_map(|line| line.parse::<Position>().ok()) {
            *visits.entry(p.board).or_default() += 1;
        }
        Ok(Roots { path, visits })
    }

    /// How often quiet play has gone back from it.
    pub fn visits(&self, b: &Board) -> u32 {
        self.visits.get(b).copied().unwrap_or(0)
    }

    pub fn visit(&mut self, b: &Board) -> Result<()> {
        *self.visits.entry(*b).or_default() += 1;
        let line = format!("{}\n", position(b, Color::Black));
        OpenOptions::new().append(true).create(true).open(&self.path)?.write_all(line.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_line_is_no_visit() {
        let path = std::env::temp_dir().join(format!("puzzles-{}-lines", std::process::id())).to_str().unwrap().to_string();
        let beside = format!("{path}.roots");
        let [a, b] = ["B:Wf6:Bh6,h8", "B:Wc1,Kd8:Bc3,a5"].map(|fen| fen.parse::<Position>().unwrap().board);
        let mut roots = Roots::beside(&path).unwrap();
        assert!(roots.visits(&a) == 0 && fs::metadata(&beside).is_err());
        [a, b, a].iter().for_each(|b| roots.visit(b).unwrap());
        let whole = fs::read_to_string(&beside).unwrap();
        assert_eq!(whole, "B:Wf6:Bh6,h8\nB:Wc1,Kd8:Bc3,a5\nB:Wf6:Bh6,h8\n");
        // Stopped in the middle of the third line, it would be another position.
        fs::write(&beside, whole.trim_end().trim_end_matches(",h8")).unwrap();
        let mut roots = Roots::beside(&path).unwrap();
        assert_eq!([a, b].map(|b| roots.visits(&b)), [1, 1]);
        roots.visit(&a).unwrap();
        assert_eq!(fs::read_to_string(&beside).unwrap(), whole);
        fs::remove_file(beside).unwrap();
    }
}
