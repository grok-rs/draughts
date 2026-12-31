//! Reads JSON, as far as the collection needs it.

#[derive(Debug, PartialEq)]
pub enum Json {
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
    /// `true`, `false` or `null`.
    Word(String),
}

impl Json {
    pub fn read(text: &str) -> Option<Json> {
        let mut rest = text;
        let json = value(&mut rest, DEEPEST)?;
        rest.trim().is_empty().then_some(json)
    }

    pub fn get(&self, name: &str) -> Option<&Json> {
        let Json::Map(all) = self else { return None };
        all.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    pub fn text(&self) -> Option<&str> {
        if let Json::Text(s) = self { Some(s) } else { None }
    }

    pub fn number(&self) -> Option<f64> {
        if let Json::Number(n) = self { Some(*n) } else { None }
    }

    pub fn list(&self) -> Option<&[Json]> {
        if let Json::List(l) = self { Some(l) } else { None }
    }
}

/// Lists in lists, and no deeper: every level takes room on the stack, and the text may come from anybody.
const DEEPEST: u32 = 8;

/// Takes a sign from the front, if it is there.
fn sign(rest: &mut &str, sign: char) -> bool {
    let after = rest.trim_start().strip_prefix(sign);
    *rest = after.unwrap_or(rest);
    after.is_some()
}

fn value(rest: &mut &str, depth: u32) -> Option<Json> {
    let depth = depth.checked_sub(1)?;
    if sign(rest, '"') {
        // No text here has a character that needs a backslash.
        let (text, after) = rest.split_once('"')?;
        *rest = after;
        return (!text.contains('\\')).then(|| Json::Text(text.into()));
    }
    if sign(rest, '[') {
        let mut list = Vec::new();
        while !sign(rest, ']') {
            if !list.is_empty() && !sign(rest, ',') {
                return None;
            }
            list.push(value(rest, depth)?);
        }
        return Some(Json::List(list));
    }
    if sign(rest, '{') {
        let mut map = Vec::new();
        while !sign(rest, '}') {
            if !map.is_empty() && !sign(rest, ',') {
                return None;
            }
            let Json::Text(name) = value(rest, depth)? else { return None };
            if !sign(rest, ':') {
                return None;
            }
            map.push((name, value(rest, depth)?));
        }
        return Some(Json::Map(map));
    }
    let start = rest.trim_start();
    let end = start.find(|c: char| !c.is_ascii_alphanumeric() && !"+-.".contains(c)).unwrap_or(start.len());
    let (word, after) = start.split_at(end);
    *rest = after;
    match word {
        "true" | "false" | "null" => Some(Json::Word(word.into())),
        _ => word.parse().ok().map(Json::Number),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_python_writes() {
        let json =
            Json::read(r#" {"id": "a1", "kings": [0, -1.5e1], "none": [], "answers": {"c5-d4": "e3:c5"}, "x": null} "#).unwrap();
        assert_eq!(json.get("id").and_then(Json::text), Some("a1"));
        assert_eq!(json.get("kings").and_then(Json::list), Some(&[Json::Number(0.0), Json::Number(-15.0)][..]));
        assert_eq!(json.get("answers").and_then(|a| a.get("c5-d4")), Some(&Json::Text("e3:c5".into())));
        assert_eq!(json.get("none").and_then(Json::list), Some(&[][..]));
        for wrong in ["", "[1", "[1 2]", "{\"a\"}", "{\"a\": 1} 2", "nothing", "\"a"] {
            assert_eq!(Json::read(wrong), None, "{wrong}");
        }
        assert!(Json::read(&"[".repeat(1_000_000)).is_none() && Json::read("[[[[[[[1]]]]]]]").is_some());
    }
}
