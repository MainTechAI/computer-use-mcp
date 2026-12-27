use super::*;
use std::fmt::Write;
use std::time::Instant;

// Multiset subtraction preserves duplicate labels and ignores enumeration order.
pub(super) fn difference<'a>(lines: &'a [String], other: &[String]) -> Vec<&'a str> {
    let mut counts = std::collections::HashMap::new();
    for line in other {
        *counts.entry(line.as_str()).or_insert(0usize) += 1;
    }
    lines
        .iter()
        .map(String::as_str)
        .filter(|line| {
            if let Some(n) = counts.get_mut(line)
                && *n > 0
            {
                *n -= 1;
                false
            } else {
                true
            }
        })
        .collect()
}

/// Count roles for a hint, the most common first.
pub(super) fn tally<'a>(roles: impl Iterator<Item = (&'a str, u64)>) -> String {
    let mut counts = std::collections::BTreeMap::new();
    for (role, n) in roles {
        *counts.entry(role).or_insert(0u64) += n;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let counts: Vec<_> = counts
        .iter()
        .map(|(role, n)| format!("{role} {n}"))
        .collect();
    counts.join(", ")
}

/// Role, name and state of an element without its position.
pub(super) fn describe(el: &V, with_id: bool) -> String {
    let mut out = el["role"].as_str().unwrap_or("control").to_owned();
    if el["isPassword"] == true {
        return out + " (password)";
    }
    for (k, sep) in [("name", " "), ("value", " = "), ("automationId", " #")] {
        if (with_id || k != "automationId") && non_empty(&el[k]).is_some() {
            out += &format!("{sep}{}", el[k]);
        }
    }
    if let Some(state) = el["toggleState"].as_str() {
        out += &format!(" (toggle={state})");
    }
    for (k, shown, label) in [
        ("isSelected", true, " (selected)"),
        ("isEnabled", false, " (disabled)"),
        ("isOffscreen", true, " (offscreen)"),
    ] {
        if el[k] == shown {
            out += label;
        }
    }
    out
}

pub(super) fn check_observation(tree: &V, target: &V) -> Result<()> {
    if let Some(window) = tree.get("window") {
        ensure!(
            window["id"] == target["id"] && window["pid"] == target["pid"],
            "Window changed during accessibility inspection. List windows again."
        );
    }
    Ok(())
}

pub(super) fn validate_condition(c: &V) -> Result<()> {
    let state = c.get("value").is_some() || c.get("toggleState").is_some();
    ensure!(
        !(state || c.get("absent").is_some() || c.get("untilText").is_some())
            || non_empty(&c["untilText"]).is_some(),
        "Missing non-empty untilText. Supply it with value, toggleState or absent."
    );
    ensure!(
        !state || c["absent"] != true,
        "Invalid condition. Use absent without value or toggleState."
    );
    Ok(())
}

// Report the control an unmet condition was checked against, preferring one that
// is enabled and exposes the requested state. Passwords never reach this point.
fn observed(matches: &[&V], c: &V) -> V {
    let relevant = |el: &V| {
        (c["value"].is_null() || el["value"].is_string())
            && (c["toggleState"].is_null() || el["toggleState"].is_string())
    };
    let Some(el) = matches
        .iter()
        .find(|el| el["isEnabled"] == true && relevant(el))
        .or_else(|| matches.iter().find(|el| relevant(el)))
        .or_else(|| matches.first())
    else {
        return V::Null;
    };
    let mut out = json!({"name":el["name"],"role":el["role"],"enabled":el["isEnabled"]});
    for k in ["value", "valueTruncated", "toggleState"] {
        if let Some(v) = el.get(k).filter(|v| !v.is_null()) {
            out[k] = v.clone();
        }
    }
    out
}

impl<D: Driver> Session<D> {
    fn active_target(&mut self) -> Result<V> {
        let w = self.read("getActiveWindow")?;
        self.policy.target(&w)?;
        Ok(w)
    }

    pub(super) fn tree(&mut self, a: &V) -> Result<V> {
        self.driver.prepare()?;
        let target = if ["windowId", "title", "processName"]
            .iter()
            .any(|k| a.get(*k).is_some())
        {
            self.find(a)?
        } else {
            self.active_target()?
        };
        let mut p = defaults(
            a,
            json!({"maxDepth":6,"maxElements":150,"includeOffscreen":false}),
        );
        p["windowId"] = target["id"].clone();
        p.as_object_mut().unwrap().remove("diff");
        self.hosted(&target)?;
        self.say(&target, "Read the window");
        let tree = self.driver.call("getUiTree", &p)?;
        check_observation(&tree, &target)?;
        let compatible = self
            .capture_window
            .as_ref()
            .is_none_or(|old| same_frame(old, &target));
        let els = tree["elements"].as_array().context("Missing UI elements")?;
        let mut out = format!(
            "Window: {} ({}, id={})\nElements ({}{}):\n",
            target["title"],
            target["processName"],
            target["id"],
            els.len(),
            if tree["truncated"] == true {
                ", truncated"
            } else {
                ""
            }
        );
        let mut lines = Vec::new();
        for el in els {
            let mut out = String::new();
            let depth = el["depth"].as_u64().unwrap_or_default().min(6);
            out.push_str(&"  ".repeat(depth as usize));
            out.push_str(&describe(el, true));
            if el["isPassword"] == true {
                lines.push(out);
                continue;
            }
            let pt = &el["center"];
            write!(out, " @screen:{},{}", pt["x"], pt["y"])?;
            if compatible && let Some(img) = geometry::image_point(pt, &self.capture) {
                write!(out, " @img:{},{}", img["x"], img["y"])?;
            }
            lines.push(out);
        }
        // A removed row must never advertise coordinates from an unrelated capture.
        let frame = if compatible && !self.capture.is_null() {
            let c = &self.capture;
            json!([
                c["originX"],
                c["originY"],
                c["imageWidth"],
                c["imageHeight"],
                c["scaleX"],
                c["scaleY"]
            ])
        } else {
            V::Null
        };
        let key = json!([
            target["pid"],
            target["processName"],
            target["title"],
            p,
            frame
        ]);
        let old = self
            .trees
            .iter()
            .position(|(k, _)| *k == key)
            .and_then(|i| self.trees.remove(i));
        // Partial results cannot reliably indicate removals.
        let complete = tree["truncated"] != true;
        if a["diff"] == true
            && complete
            && let Some((_, previous)) = old
        {
            let added = difference(&lines, &previous);
            let removed = difference(&previous, &lines);
            writeln!(out, "Changes (+{}, -{}):", added.len(), removed.len())?;
            for line in removed {
                writeln!(out, "- {line}")?;
            }
            for line in added {
                writeln!(out, "+ {line}")?;
            }
        } else {
            if a["diff"] == true {
                writeln!(
                    out,
                    "Full snapshot (no complete baseline or truncated result)"
                )?;
            }
            out.push_str(&lines.join("\n"));
            let depth = p["maxDepth"].as_u64().unwrap_or(6);
            if els.is_empty() && (p.get("query").is_some() || p.get("roles").is_some()) {
                write!(
                    out,
                    "Nothing matched down to maxDepth {depth}. Available roles: {}",
                    self.roles_in(&p)?
                )?;
            }
            if depth < 15 && els.iter().any(|el| el["depth"].as_u64() >= Some(depth)) {
                write!(
                    out,
                    "\nStopped at maxDepth {depth}. Raise it (up to 15) to read deeper, for example into web pages."
                )?;
            }
        }
        if complete {
            self.trees.push_back((key, lines));
            if self.trees.len() > 8 {
                self.trees.pop_front();
            }
        }
        Ok(message(out))
    }

    // Only reached when a filter matched nothing, so another read is worth it.
    fn roles_in(&mut self, p: &V) -> Result<String> {
        let mut p = p.clone();
        for k in ["query", "roles"] {
            p.as_object_mut().unwrap().remove(k);
        }
        p["maxElements"] = 500.into();
        let tree = self.driver.call("getUiTree", &p)?;
        let els = tree["elements"].as_array().into_iter().flatten();
        Ok(tally(
            els.map(|el| (el["role"].as_str().unwrap_or("control"), 1)),
        ))
    }

    pub(super) fn refresh_target(&mut self, w: &V) -> Result<V> {
        let current = self.find(&json!({"windowId":w["id"]}))?;
        ensure!(
            same_window(w, &current),
            "Window changed. List windows and capture again."
        );
        ensure!(
            current["isMinimized"] == false,
            "Window minimized. Restore it first."
        );
        Ok(current)
    }

    pub(super) fn wait(&mut self, a: &V, target: Option<&V>) -> Result<V> {
        let ms = a["ms"].as_u64().context("Missing duration")?;
        validate_condition(a)?;
        let text = activity::wait(a);
        if a["untilText"].is_string() {
            let result = self.wait_for_condition(target, a, ms, Some(&text))?;
            if result["matched"] != true {
                self.driver.finish_step(false);
            }
            return Ok(result);
        }
        // The outcome depends on the window after the delay, not on this look.
        match target.map(|w| self.refresh_target(w)) {
            Some(Ok(current)) => self.say(&current, &text),
            Some(Err(_)) => {}
            None => self.say(&V::Null, &text),
        }
        delay(ms);
        let mut result = json!({"waitedMs":ms});
        if let Some(w) = target {
            self.refresh_target(w)?;
            result["windowId"] = w["id"].clone();
        }
        Ok(result)
    }

    /// The step is text for the user if the wait is not part of another one.
    pub(super) fn wait_for_condition(
        &mut self,
        target: Option<&V>,
        c: &V,
        ms: u64,
        step: Option<&str>,
    ) -> Result<V> {
        let query = required(c, "untilText")?.trim();
        let absent = c["absent"] == true;
        self.driver.prepare()?;
        let start = Instant::now();
        let needle = query.to_lowercase();
        let w = match target {
            Some(w) => w.clone(),
            None => self.active_target()?,
        };
        self.hosted(&w)?;
        if let Some(text) = step {
            // The window may come from an older capture.
            if target.is_some() {
                self.refresh_target(&w)?;
            }
            self.say(&w, text);
        }
        let p = json!({
            "windowId":w["id"], "query":query, "maxElements":100,
            "maxDepth":15, "requireComplete":absent
        });
        loop {
            if target.is_some() {
                self.refresh_target(&w)?;
            } else {
                ensure!(
                    same_window(&w, &self.active_target()?),
                    "Focus changed. Take a new screenshot."
                );
            }
            let tree = self.driver.call("getUiTree", &p)?;
            check_observation(&tree, &w)?;
            let elapsed = start.elapsed().as_millis() as u64;
            let elements = tree["elements"]
                .as_array()
                .context("Missing accessibility elements")?;
            let named: Vec<&V> = elements
                .iter()
                .filter(|el| {
                    el["isPassword"] != true
                        && el["isOffscreen"] != true
                        && el["name"]
                            .as_str()
                            .is_some_and(|s| s.to_lowercase().contains(&needle))
                })
                .collect();
            let found = named.iter().find(|el| {
                absent
                    || (el["isEnabled"] == true
                        && (c["value"].is_null()
                            || (el["valueTruncated"] != true && el["value"] == c["value"]))
                        && (c["toggleState"].is_null() || el["toggleState"] == c["toggleState"]))
            });
            if absent {
                if found.is_none() && tree["truncated"] == false && tree["window"].is_object() {
                    // A disappearing window can yield an empty tree during a long scan.
                    self.refresh_target(&w)?;
                    return Ok(
                        json!({"waitedMs":start.elapsed().as_millis() as u64,"matched":true,"windowId":w["id"]}),
                    );
                }
            } else if let Some(el) = found {
                return Ok(
                    json!({"waitedMs":elapsed,"matched":true,"windowId":w["id"],"role":el["role"],"screen":el["center"]}),
                );
            }
            if elapsed >= ms {
                let mut out = json!({"waitedMs":elapsed,"matched":false,"windowId":w["id"],"observed":observed(&named, c)});
                if tree["truncated"] == true {
                    out["scanTruncated"] = true.into();
                }
                return Ok(out);
            }
            delay((ms - elapsed).min(200));
        }
    }
}
