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
        let has_inspect_filters =
            !a["query"].is_null() || !a["roles"].is_null() || !a["maxControls"].is_null();
        ensure!(
            op == "inspect" || !has_inspect_filters,
            "Only inspect accepts query, roles, or maxControls"
        );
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
            self.snapshot = None;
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
            let raw_controls = response["controls"].as_array();
            let total_controls = raw_controls.map(Vec::len).unwrap_or_default();
            let filtered = query.is_some() || roles.is_some();
            let matched: Vec<&V> = raw_controls
                .into_iter()
                .flatten()
                .filter(|c| {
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
            let matched_count = matched.len();
            let capped = matched_count > max_controls;
            let mut refs = HashMap::new();
            let mut items = vec![];
            for (i, c) in matched.into_iter().take(max_controls).enumerate() {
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
            if filtered || capped {
                out["totalControls"] = total_controls.into();
            }
            if capped {
                out["matchedControls"] = matched_count.into();
            }
            self.snapshot = Some(Snapshot {
                target,
                refs,
                expires: Instant::now() + Duration::from_secs(60),
            });
            return Ok(out);
        }

        let id = required(a, "ref")?;
        let snap = self.snapshot.as_ref().context(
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
        Ok(
            json!({"windowId":target["id"],"ref":id,"action":op,"dispatched":true,"focusChanged":focus,"cursorChanged":moved}),
        )
    }
}
