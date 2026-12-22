//! Report what an action changed, so an agent need not guess a condition or
//! read the whole window again.
use super::*;
use std::time::Instant;

const MAX_LINES: usize = 20;
const SETTLE: Duration = Duration::from_millis(600);

/// What a window showed at one moment, without positions.
pub(super) struct View {
    title: V,
    lines: Vec<String>,
    complete: bool,
    /// Every open window, because an action often opens a dialog.
    windows: Vec<V>,
}

fn clip(line: &str) -> String {
    match line.char_indices().nth(240) {
        Some((end, _)) => format!("{}...", &line[..end]),
        None => line.into(),
    }
}

impl View {
    fn changes(&self, before: &View) -> Vec<String> {
        let mut out = vec![];
        if self.title != before.title {
            out.push(format!("- title {}", before.title));
            out.push(format!("+ title {}", self.title));
        }
        // A cut off list shifts when it grows, so lines missing from it prove nothing.
        if self.complete {
            let removed = inspect::difference(&before.lines, &self.lines);
            out.extend(removed.iter().map(|l| format!("- {}", clip(l))));
        }
        let added = inspect::difference(&self.lines, &before.lines);
        out.extend(added.iter().map(|l| format!("+ {}", clip(l))));
        out
    }

    fn new_windows(&self, before: &View) -> Vec<V> {
        let known = |w: &V| before.windows.iter().any(|old| old["id"] == w["id"]);
        self.windows
            .iter()
            .filter(|w| !known(w))
            .map(|w| json!({"id":w["id"],"title":w["title"],"processName":w["processName"]}))
            .collect()
    }
}

impl<D: Driver> Session<D> {
    pub(super) fn view(&mut self, target: &V) -> Result<View> {
        let mut list = self.read("listWindows")?;
        let windows = match list["windows"].take() {
            V::Array(windows) => windows,
            _ => vec![],
        };
        let current = self.refresh_target(target)?;
        self.hosted(&current)?;
        let tree = self.driver.call(
            "getUiTree",
            &json!({"windowId":target["id"],"maxDepth":15,"maxElements":500}),
        )?;
        inspect::check_observation(&tree, target)?;
        let elements = tree["elements"].as_array().into_iter().flatten();
        Ok(View {
            title: current["title"].clone(),
            lines: elements.map(|el| inspect::describe(el, false)).collect(),
            complete: tree["truncated"] != true,
            windows,
        })
    }

    /// The action already ran, so a failed read is reported and never returned
    /// as an error that would invite a retry.
    pub(super) fn report_changes(&mut self, target: &V, before: Result<View>, result: &mut V) {
        let Ok(before) = before else {
            result["changesError"] = "Could not read the window before the action.".into();
            return;
        };
        let start = Instant::now();
        let mut last: Option<(Vec<String>, Vec<V>, bool)> = None;
        // Wait for the first change, then until two reads agree.
        loop {
            delay(100);
            let view = match self.view(target) {
                Ok(view) => view,
                Err(e) => {
                    result["changesError"] = crate::protocol::recovery(&e.to_string());
                    return;
                }
            };
            let now = (
                view.changes(&before),
                view.new_windows(&before),
                view.complete && before.complete,
            );
            let settled = !(now.0.is_empty() && now.1.is_empty()) && last.as_ref() == Some(&now);
            last = Some(now);
            if settled || start.elapsed() >= SETTLE {
                break;
            }
        }
        let (mut changes, windows, complete) = last.unwrap_or_default();
        if changes.len() > MAX_LINES {
            result["moreChanges"] = (changes.len() - MAX_LINES).into();
            changes.truncate(MAX_LINES);
        }
        result["changes"] = changes.into();
        if !complete {
            result["changesIncomplete"] = true.into();
        }
        if !windows.is_empty() {
            result["newWindows"] = windows.into();
        }
    }
}
