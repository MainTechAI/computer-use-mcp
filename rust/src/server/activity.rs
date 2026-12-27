//! Short descriptions of what the agent does, for the user to read on screen.
//! Text the agent types or copies is never part of them, only its length.
use super::*;

/// App text on one line, without characters that reorder or hide other text.
fn clean(text: &str, limit: usize) -> String {
    let hidden = |c: &char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let spaced: String = text
        .chars()
        .filter(|c| !hidden(c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(limit * 4)
        .collect();
    let words = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    match words.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", words[..end].trim_end()),
        None => words,
    }
}

fn characters(text: &V) -> String {
    match text.as_str().unwrap_or_default().chars().count() {
        1 => "1 character".into(),
        n => format!("{n} characters"),
    }
}

/// "claude-code" becomes "Claude Code" and "codex-mcp-client" becomes "Codex".
pub(super) fn agent_name(client: &V) -> String {
    if let Some(title) = non_empty(&client["title"]) {
        return clean(title, 40);
    }
    let name = client["name"].as_str().unwrap_or_default();
    let name = name.strip_suffix("-mcp-client").unwrap_or(name);
    let words = name.split(['-', '_', ' ']).filter(|w| !w.is_empty());
    let words: Vec<String> = words
        .map(|w| {
            let mut letters = w.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect()
        })
        .collect();
    match clean(&words.join(" "), 40) {
        name if name.is_empty() => "Agent".into(),
        name => name,
    }
}

pub(super) fn control(op: &str, control: &V, text: &V) -> String {
    let name = clean(control["name"].as_str().unwrap_or_default(), 60);
    let target = if name.is_empty() {
        let role = control["role"].as_str().unwrap_or("control");
        let role = clean(role, 30).to_lowercase();
        let vowel = role.starts_with(['a', 'e', 'i', 'o', 'u']);
        format!("{} {role}", if vowel { "an" } else { "a" })
    } else {
        format!("“{name}”")
    };
    match op {
        "invoke" => format!("Press {target}"),
        "toggle" => format!("Toggle {target}"),
        "select" => format!("Select {target}"),
        _ if text == "" => format!("Clear {target}"),
        _ => format!("Fill in {target}"),
    }
}

pub(super) fn mouse(op: &str, p: &V) -> String {
    match op {
        "move" => "Move the pointer".into(),
        "down" => "Hold the mouse button".into(),
        "up" => "Release the mouse button".into(),
        "drag" => "Drag".into(),
        "scroll" => {
            let (x, y) = (p["deltaX"].as_i64(), p["deltaY"].as_i64());
            let direction = match (x.unwrap_or_default(), y.unwrap_or_default()) {
                (_, 1..) => "down",
                (_, ..=-1) => "up",
                (..=-1, _) => "left",
                (1.., _) => "right",
                _ => return "Scroll".into(),
            };
            format!("Scroll {direction}")
        }
        _ => {
            let click = match p["button"].as_str() {
                Some("right") => "Right-click",
                Some("middle") => "Middle-click",
                _ => "Click",
            };
            match p["clickCount"].as_u64() {
                Some(2) if click == "Click" => "Double-click".into(),
                Some(n @ 2..) => format!("{click} {n} times"),
                _ => click.into(),
            }
        }
    }
}

pub(super) fn keyboard(op: &str, p: &V) -> String {
    if op == "type" {
        let enter = if p["pressEnter"] == true {
            " and press Enter"
        } else {
            ""
        };
        return format!("Type {}{enter}", characters(&p["text"]));
    }
    let modifiers = p["modifiers"].as_array().into_iter().flatten();
    let modifiers: Vec<&str> = modifiers.filter_map(V::as_str).collect();
    let key = p["key"].as_str().unwrap_or_default();
    // Single keys can spell out a text. Shortcuts cannot.
    let shortcut = key.chars().count() == 1 && modifiers.iter().any(|m| *m != "shift");
    let shown = if shortcut || input::is_named(key) {
        key
    } else {
        "a character key"
    };
    let keys = modifiers
        .into_iter()
        .filter(|_| shown == key)
        .chain([shown]);
    let keys: Vec<String> = keys
        .map(|k| match k {
            "ctrl" => "Ctrl".into(),
            "shift" => "Shift".into(),
            "alt" => "Alt".into(),
            "meta" if cfg!(windows) => "Win".into(),
            "meta" => "Meta".into(),
            k if k.chars().count() == 1 => k.to_uppercase(),
            k => k.into(),
        })
        .collect();
    let verb = match op {
        "down" | "hold" => "Hold",
        "up" => "Release",
        _ => "Press",
    };
    let times = match p["repeat"].as_u64() {
        Some(n @ 2..) => format!(" {n} times"),
        _ => String::new(),
    };
    format!("{verb} {}{times}", keys.join("+"))
}

pub(super) fn clipboard(a: &V) -> String {
    if action(a) == "get" {
        "Read the clipboard".into()
    } else {
        format!("Copy {}", characters(&a["text"]))
    }
}

pub(super) fn wait(a: &V) -> String {
    let Some(name) = non_empty(&a["untilText"]) else {
        return "Wait".into();
    };
    let end = if a["absent"] == true { " to go" } else { "" };
    format!("Wait for “{}”{end}", clean(name, 60))
}

/// A path can hold personal folder names and a URL can hold a token.
pub(super) fn launch(target: &str) -> String {
    let short = match target.split_once("://") {
        Some((_, rest)) => {
            let host = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
            host.rsplit('@').next().unwrap_or_default()
        }
        // Such as mailto: or ms-settings:. A single letter is a drive.
        None if target.find(':').is_some_and(|at| at > 1) => {
            let scheme = target.split(':').next().unwrap_or_default();
            return format!("Open a {} link", clean(scheme, 20));
        }
        None => {
            let path = target.trim_end_matches(['/', '\\']);
            path.rsplit(['/', '\\']).next().unwrap_or_default()
        }
    };
    match clean(short, 60) {
        name if name.is_empty() => "Open an app".into(),
        name => format!("Open {name}"),
    }
}

pub(super) fn window(op: &str) -> &'static str {
    match op {
        "minimize" => "Minimize the window",
        "maximize" => "Maximize the window",
        "restore" => "Restore the window",
        "resize" => "Move or resize the window",
        "close" => "Close the window",
        _ => "Switch to the window",
    }
}

impl<D: Driver> Session<D> {
    pub fn connected(&mut self, client: &V) {
        self.agent = agent_name(client);
    }

    /// Tell the user about something that is really about to happen. Call it
    /// after the policy checks and never for a dry run of an action.
    pub(super) fn say(&mut self, window: &V, text: &str) {
        if self.policy.activity_widget {
            let app = clean(window["processName"].as_str().unwrap_or_default(), 40);
            self.driver.show_step(&self.agent, &app, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_agent() {
        for (client, name) in [
            (json!({"name":"claude-code"}), "Claude Code"),
            (json!({"name":"codex-mcp-client"}), "Codex"),
            (json!({"name":"x","title":"T3\nCode"}), "T3 Code"),
            (json!({"name":" "}), "Agent"),
            (V::Null, "Agent"),
        ] {
            assert_eq!(agent_name(&client), name);
        }
    }

    #[test]
    fn describes_steps_without_their_content() {
        let named = json!({"name":"Sa\u{202e}ve\n now","role":"Button"});
        assert_eq!(control("invoke", &named, &V::Null), "Press “Save now”");
        let unnamed = json!({"name":"","role":"Edit"});
        assert_eq!(
            control("setValue", &unnamed, &"secret".into()),
            "Fill in an edit"
        );
        assert_eq!(control("setValue", &unnamed, &"".into()), "Clear an edit");
        assert_eq!(
            keyboard("type", &json!({"text":"secret"})),
            "Type 6 characters"
        );
        assert_eq!(
            keyboard("press", &json!({"key":"s","modifiers":["ctrl","shift"]})),
            "Press Ctrl+Shift+S"
        );
        assert_eq!(
            clipboard(&json!({"action":"set","text":"x"})),
            "Copy 1 character"
        );
        assert_eq!(launch("C:\\Users\\me\\Tool.exe"), "Open Tool.exe");
        assert_eq!(
            launch("https://me:pass@example.com/reset?token=1"),
            "Open example.com"
        );
        assert_eq!(launch("/"), "Open an app");
        assert_eq!(
            launch("mailto:me@example.com?subject=secret"),
            "Open a mailto link"
        );
        assert_eq!(
            keyboard("type", &json!({"text":"ab","pressEnter":true})),
            "Type 2 characters and press Enter"
        );
        assert_eq!(
            keyboard("press", &json!({"key":"Tab","repeat":3})),
            "Press Tab 3 times"
        );
        for (key, modifiers) in [
            ("4", json!([])),
            ("q", json!(["shift"])),
            ("hunter2", json!(["ctrl"])),
        ] {
            for (op, verb) in [
                ("press", "Press"),
                ("down", "Hold"),
                ("hold", "Hold"),
                ("up", "Release"),
            ] {
                assert_eq!(
                    keyboard(op, &json!({"key":key,"modifiers":modifiers})),
                    format!("{verb} a character key")
                );
            }
        }
        assert_eq!(keyboard("down", &json!({"key":"shift"})), "Hold Shift");
        assert_eq!(
            keyboard("press", &json!({"key":"F4","modifiers":["alt"]})),
            "Press Alt+F4"
        );
        assert_eq!(
            mouse("click", &json!({"button":"left","clickCount":5})),
            "Click 5 times"
        );
        assert_eq!(
            mouse("scroll", &json!({"deltaX":0,"deltaY":-360})),
            "Scroll up"
        );
        assert_eq!(
            mouse("click", &json!({"button":"left","clickCount":2})),
            "Double-click"
        );
        assert_eq!(clean(&"a".repeat(80), 60).chars().count(), 61);
    }
}
