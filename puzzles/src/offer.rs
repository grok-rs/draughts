//! A puzzle that anybody may have written: one line with a board and moves, and who found it. Nothing else in it is
//! believed. The lines of `fill` and of the collection are read, too, because they have the same two fields.

use crate::compose::Puzzle;
use crate::json::Json;
use crate::solve::replay;
use crate::{position, texts};
use shashki::{Color, Position};
use std::fmt;

/// Characters in a line, white moves, and characters in the note on how it was found. The longest line of the collection
/// has 746 and 15 moves.
pub const LINE: usize = 4_096;
const MOVES: usize = 20;
const NOTE: usize = 200;

/// Whether it can be a name on GitHub.
pub fn is_name(text: &str) -> bool {
    (1..=39).contains(&text.len()) && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn is_source(text: &str) -> bool {
    text == "program" || text == "person"
}

#[derive(Clone)]
pub struct Offer {
    /// Its number or name, if it has one.
    pub id: Option<String>,
    pub puzzle: Puzzle,
    /// A name on GitHub, `program` or `person`, and a note, each only if it is there.
    pub by: Option<String>,
    pub source: Option<String>,
    pub found: Option<String>,
}

impl Offer {
    /// Reads a line, or says why it is none.
    pub fn read(line: &str) -> Result<Offer, String> {
        if line.len() > LINE {
            return Err(format!("the line has more than {LINE} characters"));
        }
        let json = Json::read(line).filter(|j| matches!(j, Json::Map(_))).ok_or("this is no JSON object")?;
        let fen = json.get("fen").and_then(Json::text).ok_or("there is no \"fen\"")?;
        let first: Position = fen.parse().map_err(|e| format!("{e}"))?;
        if first.side != Color::White {
            return Err("White has to be the side to move".into());
        }
        let list = json.get("moves").and_then(Json::list).ok_or("there are no \"moves\"")?;
        let moves: Vec<&str> = list.iter().map(Json::text).collect::<Option<_>>().ok_or("a move is no text")?;
        if moves.len().is_multiple_of(2) {
            return Err("the moves have to begin and end with White".into());
        }
        if moves.len() > 2 * MOVES - 1 {
            return Err(format!("White has more than {MOVES} moves"));
        }
        let Some(line) = replay(&first.board, moves.iter().copied()) else {
            let legal = |n: &usize| replay(&first.board, moves[..*n].iter().copied()).is_some();
            let wrong = (1..=moves.len()).find(|n| !legal(n)).expect("one of them is wrong");
            return Err(format!("move {wrong} is not legal there"));
        };
        let text = |name: &str, is_good: fn(&str) -> bool| match json.get(name) {
            None => Ok(None),
            Some(Json::Text(t)) if is_good(t) => Ok(Some(t.clone())),
            Some(_) => Err(format!("\"{name}\" is not what it has to be")),
        };
        Ok(Offer {
            id: text("id", |t| t.len() <= 16 && t.chars().all(|c| c.is_ascii_alphanumeric()))?,
            puzzle: Puzzle::new(line),
            by: text("by", is_name)?,
            source: text("source", is_source)?,
            found: text("found", |t| t.chars().count() <= NOTE && !t.chars().any(char::is_control))?,
        })
    }
}

/// As it is sent: what the program can work out is left out.
impl fmt::Display for Offer {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let fen = position(&self.puzzle.board, Color::White);
        write!(f, "{{\"fen\":\"{fen}\",\"moves\":[\"{}\"]", texts(&self.puzzle).join("\",\""))?;
        for (name, text) in [("by", &self.by), ("source", &self.source), ("found", &self.found)] {
            if let Some(text) = text {
                write!(f, ",\"{name}\":\"{text}\"")?;
            }
        }
        write!(f, "}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str =
        r#"{"fen":"W:Wa3,g3:Be5","moves":["a3-b4","e5-d4","g3-f4"],"by":"octo-cat","source":"program","found":"seed 7"}"#;

    #[test]
    fn an_offer_is_read_and_written() {
        let offer = Offer::read(GOOD).unwrap();
        assert_eq!(offer.by.as_deref(), Some("octo-cat"));
        assert_eq!(offer.to_string(), Offer::read(&offer.to_string()).unwrap().to_string());
        // Every line of the collection is one, whatever else stands in it.
        for line in include_str!("../collection.jsonl").lines().step_by(50) {
            assert!(Offer::read(line).is_ok_and(|o| o.id.is_some() && o.by.is_none()), "{line}");
        }
    }

    #[test]
    fn what_is_no_offer_is_refused_with_the_reason() {
        let with = |old: &str, new: &str| {
            assert!(GOOD.contains(old));
            GOOD.replace(old, new)
        };
        let long = format!("[\"a3-b4\"{}]", ",\"e5-d4\",\"g3-f4\"".repeat(MOVES));
        for (line, why) in [
            ("[".repeat(LINE), "no JSON"),
            (" ".repeat(LINE + 1), "more than 4096"),
            ("7".into(), "no JSON object"),
            (with("fen", "pen"), "\"fen\""),
            (with("e5\"", "e4\""), "square"),
            (with("W:W", "B:W"), "side to move"),
            (with("moves", "ways"), "\"moves\""),
            (with("\"a3-b4\"", "7"), "no text"),
            (with(",\"g3-f4\"", ""), "end with White"),
            (with("[\"a3-b4\",\"e5-d4\",\"g3-f4\"]", "[]"), "end with White"),
            (with("[\"a3-b4\",\"e5-d4\",\"g3-f4\"]", &long), "more than 20 moves"),
            (with("e5-d4", "e5-e4"), "move 2 is not legal"),
            (with("octo-cat", "<b>octo</b>"), "\"by\""),
            (with("program", "friend"), "\"source\""),
            (with("seed 7", &"7".repeat(NOTE + 1)), "\"found\""),
            (with("seed 7", "a\u{7}b"), "\"found\""),
            (with("\"seed 7\"", "7"), "\"found\""),
        ] {
            let said = Offer::read(&line).err().unwrap_or_else(|| panic!("taken: {line}"));
            assert!(said.contains(why), "{said}: {line}");
        }
    }
}
