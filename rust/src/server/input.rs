use super::*;
use std::sync::LazyLock;

static KEYS: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../keys.json")).unwrap());

/// Whether a normalized key is a known one like Enter or F5 instead of text.
pub(super) fn is_named(key: &str) -> bool {
    let function = key.strip_prefix('F').and_then(|n| n.parse::<u8>().ok());
    function.is_some_and(|n| (1..=24).contains(&n))
        || (key.chars().count() > 1 && KEYS.as_object().unwrap().values().any(|v| v == key))
}

fn normalize(s: &str) -> String {
    let lower = s.to_lowercase();
    if let Some(v) = KEYS[&lower].as_str() {
        return v.into();
    }
    if let Some(f) = lower.strip_prefix('f')
        && let Ok(n @ 1..=24) = f.parse::<u8>()
    {
        return format!("F{n}");
    }
    s.into()
}

fn chord(raw: &str, extra: &V) -> Result<(String, Vec<String>)> {
    let s = raw.trim();
    let plus = s == "+" || s.ends_with("++");
    let mut keys = s
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    let key = if plus {
        "+".into()
    } else {
        normalize(keys.pop().context("Missing key")?)
    };
    let mut modifiers = Vec::new();
    for token in extra
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(V::as_str)
        .chain(keys)
    {
        let m = normalize(token);
        ensure!(
            matches!(m.as_str(), "ctrl" | "shift" | "alt" | "meta"),
            "Unknown key modifier"
        );
        if m != key && !modifiers.contains(&m) {
            modifiers.push(m);
        }
    }
    Ok((key, modifiers))
}

fn scroll(a: &V) -> (i32, i32) {
    let delta = |k: &str| a[k].as_f64().unwrap_or_default().round() as i32;
    if a["deltaX"].is_number() || a["deltaY"].is_number() {
        return (delta("deltaX"), delta("deltaY"));
    }
    let amount = (a["amount"].as_f64().unwrap_or(3.0) * 120.0).round() as i32;
    match a["direction"].as_str() {
        Some("up") => (0, -amount),
        Some("left") => (-amount, 0),
        Some("right") => (amount, 0),
        _ => (0, amount),
    }
}

impl<D: Driver> Session<D> {
    pub(super) fn keyboard(&mut self, a: &V) -> Result<V> {
        let result = self.keyboard_action(a);
        self.release_if_failed(result)
    }
    pub(super) fn mouse(&mut self, a: &V) -> Result<V> {
        let result = self.mouse_action(a);
        self.release_if_failed(result)
    }
    /// If input is refused, the agent may not get to release what it holds.
    fn release_if_failed(&mut self, result: Result<V>) -> Result<V> {
        if result.is_err() {
            self.driver.release_input();
        }
        result
    }

    fn keyboard_action(&mut self, a: &V) -> Result<V> {
        let op = action(a);
        let mut detail = json!({"action":op,"dryRun":self.policy.dry});
        let (method, p) = if op == "type" {
            let text = a["text"].as_str().context("Missing text")?;
            detail["length"] = text.encode_utf16().count().into();
            (
                "typeText",
                defaults(a, json!({"delayMs":0,"pressEnter":false})),
            )
        } else {
            let (key, modifiers) = chord(required(a, "key")?, &a["modifiers"])?;
            detail["key"] = key.clone().into();
            match op {
                "press" => {
                    let repeat = a["repeat"].as_u64().unwrap_or(1);
                    detail["modifiers"] = json!(modifiers);
                    detail["repeat"] = repeat.into();
                    (
                        "keyPress",
                        json!({"key":key,"modifiers":modifiers,"repeat":repeat,"delayMs":a["delayMs"].as_u64().unwrap_or(25)}),
                    )
                }
                "down" => ("keyDown", json!({"key":key})),
                "up" => ("keyUp", json!({"key":key})),
                "hold" => {
                    let ms = a["durationMs"].as_u64().unwrap_or(300);
                    detail["durationMs"] = ms.into();
                    ("keyHold", json!({"key":key,"durationMs":ms}))
                }
                _ => bail!("Unknown keyboard action"),
            }
        };
        let (_, window) = self.check_input()?;
        if !self.policy.dry {
            self.say(&window, &activity::keyboard(op, &p));
            self.driver.call(method, &p)?;
        }
        Ok(detail)
    }

    fn mouse_action(&mut self, a: &V) -> Result<V> {
        let op = action(a);
        let status = if op == "drag" || op == "move" || a["x"].is_number() || a["y"].is_number() {
            self.read("getStatus")?
        } else {
            V::Null
        };
        let resolve = |x: &str, y: &str| {
            geometry::point(
                a[x].as_f64().context("Missing horizontal coordinate")?,
                a[y].as_f64().context("Missing vertical coordinate")?,
                a["coordSpace"] == "screen",
                &self.capture,
                &status["virtualBounds"],
            )
        };
        let mut p = defaults(a, json!({"button":"left","clickCount":1}));
        let mut detail = json!({"action":op,"dryRun":self.policy.dry});
        let mut dest = None;
        if op != "drag" && (op == "move" || !a["x"].is_null() || !a["y"].is_null()) {
            let pt = resolve("x", "y")?;
            p["x"] = pt["x"].clone();
            p["y"] = pt["y"].clone();
            detail["target"] = json!({"screen":pt});
            dest = Some(pt);
        }
        let method = match op {
            "move" => "mouseMove",
            "down" => "mouseDown",
            "up" => "mouseUp",
            "drag" => {
                let from = resolve("fromX", "fromY")?;
                let to = resolve("toX", "toY")?;
                p["fromX"] = from["x"].clone();
                p["fromY"] = from["y"].clone();
                p["toX"] = to["x"].clone();
                p["toY"] = to["y"].clone();
                detail["from"] = from;
                detail["to"] = to.clone();
                dest = Some(to);
                "mouseDrag"
            }
            "scroll" => {
                let (dx, dy) = scroll(a);
                p["deltaX"] = dx.into();
                p["deltaY"] = dy.into();
                detail["deltaX"] = dx.into();
                detail["deltaY"] = dy.into();
                "mouseScroll"
            }
            "click" | "left_click" | "right_click" | "middle_click" | "double_click"
            | "triple_click" => {
                match op {
                    "right_click" => p["button"] = "right".into(),
                    "middle_click" => p["button"] = "middle".into(),
                    "double_click" => p["clickCount"] = 2.into(),
                    "triple_click" => p["clickCount"] = 3.into(),
                    _ => {}
                }
                detail["button"] = p["button"].clone();
                detail["clickCount"] = p["clickCount"].clone();
                "mouseClick"
            }
            _ => bail!("Unsupported mouse action"),
        };
        let (cursor, _) = self.check_input()?;
        // Never translate a window image into input for a covering window.
        // Leave an unpositioned button release available even after focus changes.
        let mut checked = None;
        if a["coordSpace"] != "screen"
            && (op != "up" || dest.is_some())
            && let Some(old) = self.capture_window.clone()
        {
            let current = self.find(&json!({"windowId":old["id"]}))?;
            ensure!(
                same_frame(&old, &current),
                "Captured window moved or resized. Take a new screenshot."
            );
            let point = dest.as_ref().unwrap_or(&cursor);
            for pt in detail
                .pointer("/from")
                .into_iter()
                .chain(std::iter::once(point))
            {
                let hit = self.driver.call("windowAtPoint", pt)?;
                ensure!(
                    hit["id"] == old["id"],
                    "Captured window is occluded or unavailable at this point. Use computer_background or take a new screenshot."
                );
            }
            checked = Some(old);
        }
        detail["cursor"] = if self.policy.dry {
            dest.unwrap_or(cursor)
        } else {
            // Only the check above tells which app is at that point.
            let window = checked.unwrap_or_default();
            self.say(&window, &activity::mouse(op, &p));
            if self.policy.agent_cursor {
                self.driver.mark_pointer();
            }
            self.driver.call(method, &p)?
        };
        Ok(detail)
    }

    fn step(&mut self, a: &V) -> Result<V> {
        match action(a) {
            "wait" => {
                if !self.policy.dry {
                    self.say(&V::Null, &activity::wait(a));
                }
                delay(a["ms"].as_u64().unwrap_or_default());
                Ok(a.clone())
            }
            "focus_window" => self.windows(a),
            "type" | "press" => self.keyboard(a),
            _ => self.mouse(a),
        }
    }
    pub(super) fn batch(&mut self, a: &V) -> Result<V> {
        let steps = a["steps"].as_array().context("Missing steps")?;
        ensure!(
            steps.len() as u64 <= self.policy.max_steps,
            "Batch too large"
        );
        let mut completed = vec![];
        for (i, step) in steps.iter().enumerate() {
            let result = self.step(step);
            // A later step that is refused must not mark this one as failed.
            self.driver.finish_step(result.is_ok());
            let mut result = result.map_err(|e| {
                anyhow::anyhow!(
                    "{}",
                    json!({"error":e.to_string(),"completedBeforeError":completed})
                )
            })?;
            result["step"] = i.into();
            completed.push(result);
        }
        Ok(json!({"dryRun":self.policy.dry,"completedSteps":completed.len(),"steps":completed}))
    }
}
