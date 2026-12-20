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
            target["isMinimized"] == false && target["pid"].as_u64().unwrap_or_default() > 0,
            "Window minimized or missing PID"
        );
        let mut p = json!({"window":target,"action":op});
        if op == "inspect" {
            ensure!(a["ref"].is_null(), "Inspect without a ref");
            self.snapshot = None;
            let response = self.driver.call("background", &p)?;
            let prefix = getrandom::u64().map_err(|_| anyhow::anyhow!("No system randomness"))?;
            let mut refs = HashMap::new();
            let mut items = vec![];
            for (i, c) in response["controls"]
                .as_array()
                .into_iter()
                .flatten()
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
            let out = json!({"windowId":target["id"],"controls":items,"truncated":response["truncated"]==true});
            self.snapshot = Some(Snapshot {
                target,
                refs,
                expires: Instant::now() + Duration::from_secs(60),
            });
            return Ok(out);
        }

        let id = required(a, "ref")?;
        let control = self
            .snapshot
            .as_ref()
            .filter(|s| {
                Instant::now() < s.expires
                    && ["id", "pid", "processName", "title"]
                        .iter()
                        .all(|k| s.target[*k] == target[*k])
            })
            .and_then(|s| s.refs.get(id))
            .context("Stale ref. Inspect this window again")?;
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
