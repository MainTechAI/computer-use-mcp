//! Turn the text of a background inspection back into data for assertions.
use serde_json::{Value as V, json};

/// Take one JSON string from the start of the text.
fn quoted(text: &str) -> (V, &str) {
    let mut stream = serde_json::Deserializer::from_str(text).into_iter::<V>();
    let value = stream.next().unwrap().unwrap();
    let end = stream.byte_offset();
    (value, &text[end..])
}

pub fn parse(text: &str) -> V {
    let mut lines = text.lines();
    let head = lines.next().unwrap();
    let (mut controls, mut notes) = (vec![], vec![]);
    for line in lines {
        let Some((start, _)) = line.split_once('"').filter(|_| line.ends_with(']')) else {
            notes.push(line);
            continue;
        };
        let (id, role) = start.trim_end().split_once(' ').unwrap();
        let (name, rest) = quoted(&line[start.len()..]);
        let mut control = json!({"ref":id,"role":role,"name":name});
        let mut rest = rest;
        if let Some(value) = rest.strip_prefix(" = ") {
            (control["value"], rest) = quoted(value);
        }
        let actions = rest.trim().trim_matches(['[', ']']);
        control["actions"] = actions.split(',').collect();
        controls.push(control);
    }
    json!({"head":head,"controls":controls,"notes":notes})
}
