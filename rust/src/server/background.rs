use super::*;
use std::collections::HashMap;
use std::time::Instant;

const REF_LIFETIME: Duration = Duration::from_secs(60);
const MAX_REFS: usize = 2500;
/// Separates an error from the list of refs that follows it.
pub const REFS: &str = "\nUse a ref from this list:\n";

struct Ref {
    control: V,
    expires: Instant,
}

/// Usable refs of one window. Later inspections add to them and a control that
/// is seen again keeps its ref.
pub(super) struct Snapshot {
    target: V,
    refs: HashMap<String, Ref>,
}

fn same_target(a: &V, b: &V) -> bool {
    same_window(a, b) && a["title"] == b["title"]
}

fn clip(text: &str) -> String {
    match text.char_indices().nth(160) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.into(),
    }
}

/// One control per line. JSON strings keep app text from forging a line.
fn line(id: &str, c: &V) -> String {
    let text = |k: &str| V::from(clip(c[k].as_str().unwrap_or_default()));
    let mut out = format!(
        "{id} {} {}",
        c["role"].as_str().unwrap_or("control"),
        text("name")
    );
    if c["value"].is_string() {
        out += &format!(" = {}", text("value"));
    }
    out + &format!(" [{}]", actions(c).collect::<Vec<_>>().join(","))
}

fn actions(c: &V) -> impl Iterator<Item = &str> {
    let list = c["actions"].as_array().into_iter().flatten();
    list.filter_map(V::as_str)
}

/// Three letters and a number, see `new_ref`.
fn looks_like_ref(id: &str) -> bool {
    let first = id.split_whitespace().next().unwrap_or(id);
    let number = first.trim_start_matches(|c: char| c.is_ascii_lowercase());
    first.len() - number.len() == 3
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
}

fn matches_filter(c: &V, query: Option<&str>, roles: &[&str]) -> bool {
    let role = c["role"].as_str().unwrap_or_default();
    (roles.is_empty() || roles.iter().any(|r| r.eq_ignore_ascii_case(role)))
        && query.is_none_or(|q| {
            ["name", "role", "value"]
                .iter()
                .any(|k| contains_ci(&c[*k], q))
        })
}

fn available_roles(response: &V, raw: &[V]) -> String {
    match response["availableRoles"].as_object() {
        Some(m) => inspect::tally(m.iter().map(|(k, n)| (k.as_str(), n.as_u64().unwrap_or(0)))),
        None => inspect::tally(raw.iter().map(|c| (c["role"].as_str().unwrap_or("?"), 1))),
    }
}

impl<D: Driver> Session<D> {
    pub(super) fn background(&mut self, a: &V) -> Result<V> {
        let op = action(a);
        ensure!(
            (op == "setValue") == a["text"].is_string(),
            "Only setValue requires and accepts text"
        );
        let has_inspect_filters = !a["query"].is_null()
            || !a["roles"].is_null()
            || !a["maxControls"].is_null()
            || !a["offset"].is_null();
        ensure!(
            op == "inspect" || !has_inspect_filters || a["ref"].is_null(),
            "Only inspect accepts query, roles, maxControls, or offset"
        );
        let verify = a.get("verify");
        if let Some(v) = verify {
            ensure!(
                op != "inspect" && non_empty(&v["untilText"]).is_some(),
                "Only actions accept verify with non-empty untilText"
            );
            inspect::validate_condition(v)?;
        }
        let window_id = required(a, "windowId")?.trim();
        if let Some(text) = a["text"].as_str() {
            ensure!(
                !text.contains('\0') && text.encode_utf16().count() <= 16000,
                "Invalid replacement text"
            );
        }
        if op == "inspect" || !self.policy.dry {
            self.driver.prepare()?;
        }
        let target = self.find(a)?;
        ensure!(
            target["isMinimized"] == false,
            "Target window '{}' is minimized. Restore it before using background controls.",
            target["title"].as_str().unwrap_or("")
        );
        ensure!(
            target["pid"].as_u64().unwrap_or_default() > 0,
            "Target window has no identifiable process ID"
        );
        let mut p = json!({"window":target,"action":op});
        if op == "inspect" {
            ensure!(a["ref"].is_null(), "Inspect without a ref");
            for k in ["query", "roles", "maxControls", "offset"] {
                if let Some(v) = a.get(k) {
                    p[k] = v.clone();
                }
            }
            return self.inspect(target, &p);
        }

        let known = match non_empty(&a["ref"]) {
            Some(id) => self.known(id, window_id, &target),
            None => Err(anyhow::anyhow!(
                "Missing ref. {op} needs the ref of a control."
            )),
        };
        let (id, control) = match known {
            Ok(found) => found,
            Err(e) => {
                // A ref that is out of date must not turn into a name.
                let name = non_empty(&a["ref"]).filter(|id| !looks_like_ref(id));
                let name = name.or(non_empty(&a["query"]));
                self.by_name(e, op, name, &target)?
            }
        };
        let actions: Vec<&str> = actions(&control).collect();
        ensure!(
            actions.contains(&op),
            "Action '{op}' unsupported by this control. It supports: {}",
            actions.join(", ")
        );
        p["key"] = control["key"].clone();
        let text = activity::control(op, &control, &a["text"]);
        if op == "setValue" {
            p["text"] = a["text"].clone();
        }
        p["hosted"] = self.hosted(&target)?;
        let before = self.read("getActiveWindow")?;
        let cursor = self.check_cursor()?;
        if self.policy.dry {
            return Ok(json!({"windowId":target["id"],"ref":id,"action":op,"dryRun":true}));
        }
        self.say(&target, &text);
        let view = self.view(&target);
        if self.policy.agent_cursor {
            self.driver.point_at(&p);
        }
        self.driver.call("background", &p)?;
        // The user may be working. Never undo focus or pointer changes.
        let focus = self
            .read("getActiveWindow")
            .ok()
            .filter(|w| !before.is_null() && !w.is_null())
            .map(|w| w["id"] != before["id"]);
        let moved = self.read("getCursorPosition").ok().map(|pt| pt != cursor);
        let mut result = json!({"windowId":target["id"],"ref":id,"action":op,"dispatched":true,"focusChanged":focus,"cursorChanged":moved});
        // A failed observation must never turn a dispatched action into a retry.
        if let Some(v) = verify {
            match self.wait_for_condition(
                Some(&target),
                v,
                v["timeoutMs"].as_u64().unwrap_or(3000),
                None,
            ) {
                Ok(check) => {
                    result["verified"] = check["matched"].clone();
                    result["timedOut"] = (check["matched"] != true).into();
                    result["waitedMs"] = check["waitedMs"].clone();
                    for k in ["observed", "scanTruncated"] {
                        if let Some(v) = check.get(k) {
                            result[k] = v.clone();
                        }
                    }
                }
                Err(e) => {
                    result["verified"] = false.into();
                    result["timedOut"] = false.into();
                    result["verificationError"] = crate::protocol::recovery(&e.to_string());
                }
            }
        }
        self.report_changes(&target, view, &mut result);
        Ok(result)
    }

    /// The control that a ref from an earlier inspection stands for.
    fn known(&self, id: &str, window_id: &str, target: &V) -> Result<(String, V)> {
        let snap = self.snapshots.get(window_id).context(
            "No active background inspection. Call computer_background with action=\"inspect\" first.",
        )?;
        ensure!(
            same_target(&snap.target, target),
            "Target window changed since the last inspection (or ref belongs to a different window). Inspect this window again."
        );
        // Some models repeat the line of a control instead of its ref. A name can
        // start with the ref of another control, so compare the rest as well.
        let id = id.trim();
        let first = id.split_whitespace().next().unwrap_or(id);
        let known = snap.refs.get(first);
        let known = known
            .filter(|r| {
                // At least up to the end of the quoted name.
                let c = &r.control;
                let start = line(first, &json!({"role":c["role"],"name":c["name"]}));
                let start = start.trim_end_matches(" []");
                first == id || id.starts_with(start) && line(first, c).starts_with(id)
            })
            .context("Unknown ref for this window. Inspect this window again.")?;
        ensure!(
            Instant::now() < known.expires,
            "Background ref expired (refs are valid for 60 seconds). Inspect this window again."
        );
        Ok((first.into(), known.control.clone()))
    }

    /// The only control with this name that can do the action. Otherwise the
    /// error lists the current refs, which saves the agent a step.
    fn by_name(
        &mut self,
        error: anyhow::Error,
        op: &str,
        name: Option<&str>,
        target: &V,
    ) -> Result<(String, V)> {
        for query in name.map(Some).into_iter().chain([None]) {
            let mut p =
                json!({"window":target,"action":"inspect","maxControls":40,"requireComplete":true});
            if let Some(query) = query {
                p["query"] = query.into();
            }
            self.driver.prepare()?;
            let started = Instant::now();
            let list = self.inspect(target.clone(), &p)?;
            let list = list.as_str().unwrap_or_default();
            let has = |note: &str| list.contains(&format!("\n{note}"));
            if let Some(name) = query
                && !has("More: ")
                && !has("Incomplete scan")
                && !has("Skipped ")
            {
                let window_id = target["id"].as_str().unwrap_or_default();
                let refs = self.snapshots.get(window_id).into_iter();
                // Earlier refs stay valid, but may stand for controls that are gone.
                let listed = refs
                    .flat_map(|s| &s.refs)
                    .filter(|(_, r)| r.expires >= started + REF_LIFETIME);
                let mut found = listed.filter(|(_, r)| {
                    let same = r.control["name"].as_str().map(str::to_lowercase);
                    same == Some(name.to_lowercase()) && actions(&r.control).any(|a| a == op)
                });
                if let (Some((id, r)), None) = (found.next(), found.next()) {
                    return Ok((id.clone(), r.control.clone()));
                }
            }
            if query.is_none() || !has("Available roles: ") {
                return Err(anyhow::anyhow!("{error}{REFS}{list}"));
            }
        }
        Err(error)
    }

    /// IDs of other processes that draw inside this window. Fails for a blocked app.
    pub(super) fn hosted(&mut self, target: &V) -> Result<V> {
        let reply = self
            .driver
            .call("hostedProcesses", &json!({"window":target}))?;
        let list = reply["processes"].as_array().into_iter().flatten();
        list.map(|p| {
            self.policy
                .hosted(p["processName"].as_str().unwrap_or_default())?;
            Ok(p["pid"].clone())
        })
        .collect()
    }

    fn new_ref(&mut self) -> Result<String> {
        if self.ref_prefix.is_empty() {
            // Refs from an earlier server process must not name a control of this one.
            let seed = getrandom::u64().map_err(|_| anyhow::anyhow!("No system randomness"))?;
            let letter = |n: u64| char::from(b'a' + (n % 26) as u8);
            self.ref_prefix = [seed, seed / 26, seed / 676].map(letter).iter().collect();
        }
        self.ref_count += 1;
        Ok(format!("{}{}", self.ref_prefix, self.ref_count))
    }

    fn inspect(&mut self, target: V, p: &V) -> Result<V> {
        let mut p = p.clone();
        p["hosted"] = self.hosted(&target)?;
        self.say(&target, "Read the window");
        let response = self.driver.call("background", &p)?;
        let query = non_empty(&p["query"]);
        let roles: Vec<&str> = p["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(non_empty)
            .collect();
        let limit = p["maxControls"].as_u64().unwrap_or(250) as usize;
        let offset = p["offset"].as_u64().unwrap_or_default() as usize;
        let count = |k: &str| response[k].as_u64().map(|n| n as usize);
        let raw = response["controls"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        // Helpers filter and page themselves and report how many controls matched.
        let page: Vec<&V> = match count("matchedControls") {
            Some(_) => raw.iter().take(limit).collect(),
            None => raw
                .iter()
                .filter(|c| matches_filter(c, query, &roles))
                .collect(),
        };
        let matched = count("matchedControls").unwrap_or(page.len());
        let total = count("totalControls").unwrap_or(raw.len());
        let skip = if count("matchedControls").is_some() {
            0
        } else {
            offset
        };
        let page: Vec<&V> = page.into_iter().skip(skip).take(limit).collect();

        let window_id = target["id"].as_str().unwrap_or_default().to_owned();
        let now = Instant::now();
        let mut refs = self
            .snapshots
            .remove(&window_id)
            .filter(|s| same_target(&s.target, &target))
            .map(|s| s.refs)
            .unwrap_or_default();
        let known: HashMap<String, String> = refs
            .iter()
            .filter_map(|(id, r)| Some((r.control["key"].as_str()?.to_owned(), id.clone())))
            .collect();
        refs.retain(|_, r| now < r.expires);
        if refs.len() + page.len() > MAX_REFS {
            refs.clear();
        }
        let mut lines = vec![];
        for c in &page {
            let id = match c["key"].as_str().and_then(|k| known.get(k)) {
                Some(id) => id.clone(),
                None => self.new_ref()?,
            };
            lines.push(line(&id, c));
            refs.insert(
                id,
                Ref {
                    control: (*c).clone(),
                    expires: now + REF_LIFETIME,
                },
            );
        }
        self.snapshots
            .retain(|_, s| s.refs.values().any(|r| now < r.expires));
        if self.snapshots.len() >= 16 {
            let newest = |s: &Snapshot| s.refs.values().map(|r| r.expires).max();
            let oldest = self.snapshots.iter().min_by_key(|(_, s)| newest(s));
            if let Some(id) = oldest.map(|(id, _)| id.clone()) {
                self.snapshots.remove(&id);
            }
        }

        let mut out = format!("Window {window_id}: ");
        let filtered = query.is_some() || !roles.is_empty();
        out += &if page.len() < matched {
            let end = offset + page.len();
            let of = if filtered { " matching" } else { "" };
            format!("controls {}-{end} of {matched}{of}", (offset + 1).min(end))
        } else if filtered {
            format!("{matched} matching controls")
        } else {
            format!("{matched} controls")
        };
        if filtered {
            out += &format!(" ({total} in total)");
        }
        for l in &lines {
            out += "\n";
            out += l;
        }
        if offset + page.len() < matched && !page.is_empty() {
            out += &format!("\nMore: repeat with offset={}", offset + page.len());
        }
        if matched == 0 {
            out += &if total == 0 {
                "\nNothing here can be operated by ref. Read the window with computer_ui_tree or computer_screenshot.".into()
            } else {
                format!("\nAvailable roles: {}", available_roles(&response, raw))
            };
        }
        if let Some(n) = count("skippedControls").filter(|n| *n > 0) {
            out += &format!(
                "\nSkipped {n} controls owned by another process. computer_ui_tree can read them."
            );
        }
        if response["truncated"] == true {
            out += "\nIncomplete scan: the window is still loading or too large, so controls may be missing.";
        }
        self.snapshots.insert(window_id, Snapshot { target, refs });
        Ok(out.into())
    }
}
