use super::*;
use std::collections::HashMap;
use std::time::Instant;

pub(super) struct Snapshot {
    target: V,
    expires: Instant,
    refs: HashMap<String, V>,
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
            op == "inspect" || !has_inspect_filters,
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
            self.snapshots
                .retain(|id, s| id != window_id && Instant::now() < s.expires);
            for k in ["query", "roles", "maxControls", "offset"] {
                if let Some(v) = a.get(k) {
                    p[k] = v.clone();
                }
            }
            let response = self.driver.call("background", &p)?;
            let prefix = getrandom::u64().map_err(|_| anyhow::anyhow!("No system randomness"))?;
            let query = non_empty(&a["query"]).map(str::to_lowercase);
            let roles: Option<Vec<String>> = a["roles"].as_array().and_then(|arr| {
                let list: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase)
                    .collect();
                (!list.is_empty()).then_some(list)
            });
            let max_controls = a["maxControls"].as_u64().unwrap_or(250) as usize;
            let offset = a["offset"].as_u64().unwrap_or_default() as usize;
            let native_page = response["matchedControls"].is_u64();
            let raw_controls = response["controls"].as_array();
            let total_controls = response["totalControls"]
                .as_u64()
                .unwrap_or_else(|| raw_controls.map(Vec::len).unwrap_or_default() as u64);
            let filtered = query.is_some() || roles.is_some();
            let matched: Vec<&V> = raw_controls
                .into_iter()
                .flatten()
                .filter(|c| {
                    if native_page {
                        return true;
                    }
                    let role_ok = roles.as_ref().is_none_or(|wanted| {
                        let role = c["role"].as_str().unwrap_or_default().to_lowercase();
                        wanted.iter().any(|r| r == &role)
                    });
                    let query_ok = query.as_ref().is_none_or(|q| {
                        ["name", "role", "value"].iter().any(|k| {
                            c[*k]
                                .as_str()
                                .is_some_and(|s| s.to_lowercase().contains(q.as_str()))
                        })
                    });
                    role_ok && query_ok
                })
                .collect();
            let matched_count = response["matchedControls"]
                .as_u64()
                .map_or(matched.len(), |n| n as usize);
            let capped = matched_count > offset + max_controls;
            let skip = if native_page { 0 } else { offset };
            let mut refs = HashMap::new();
            let mut items = vec![];
            for (i, c) in matched
                .into_iter()
                .skip(skip)
                .take(max_controls)
                .enumerate()
            {
                let id = format!("{prefix:016x}-{}", i + 1);
                let mut public =
                    json!({"ref":id,"name":c["name"],"role":c["role"],"actions":c["actions"]});
                if c["value"].is_string() {
                    public["value"] = c["value"].clone();
                }
                items.push(public);
                refs.insert(id, c.clone());
            }
            let mut out = json!({
                "windowId": target["id"],
                "controls": items,
                "truncated": response["truncated"] == true || capped
            });
            if filtered || capped || offset > 0 {
                out["totalControls"] = total_controls.into();
            }
            if capped || offset > 0 {
                out["matchedControls"] = matched_count.into();
            }
            if capped {
                out["nextOffset"] = (offset + max_controls).into();
            }
            if response["truncated"] == true {
                out["scanTruncated"] = true.into();
            }
            if self.snapshots.len() >= 16
                && let Some(id) = self
                    .snapshots
                    .iter()
                    .min_by_key(|(_, s)| s.expires)
                    .map(|(id, _)| id.clone())
            {
                self.snapshots.remove(&id);
            }
            self.snapshots.insert(
                window_id.to_owned(),
                Snapshot {
                    target,
                    refs,
                    expires: Instant::now() + Duration::from_secs(60),
                },
            );
            return Ok(out);
        }

        let id = required(a, "ref")?;
        let snap = self.snapshots.get(window_id).context(
            "No active background inspection. Call computer_background with action=\"inspect\" first.",
        )?;
        ensure!(
            Instant::now() < snap.expires,
            "Background ref expired (refs are valid for 60 seconds). Inspect this window again."
        );
        ensure!(
            ["id", "pid", "processName", "title"]
                .iter()
                .all(|k| snap.target[*k] == target[*k]),
            "Target window changed since the last inspection (or ref belongs to a different window). Inspect this window again."
        );
        let control = snap.refs.get(id).with_context(|| {
            format!("Unknown ref '{id}' for this window. Inspect this window again.")
        })?;
        ensure!(
            control["actions"]
                .as_array()
                .is_some_and(|v| v.contains(&a["action"])),
            "Action unsupported by this control"
        );
        p["key"] = control["key"].clone();
        if op == "setValue" {
            p["text"] = a["text"].clone();
        }
        let before = self.read("getActiveWindow")?;
        let cursor = self.check_cursor()?;
        if self.policy.dry {
            return Ok(json!({"windowId":target["id"],"ref":id,"action":op,"dryRun":true}));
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
            match self.wait_for_condition(Some(&target), v, v["timeoutMs"].as_u64().unwrap_or(3000))
            {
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
        Ok(result)
    }
}
