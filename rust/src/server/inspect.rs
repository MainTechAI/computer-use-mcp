use super::*;
use std::fmt::Write;
use std::time::Instant;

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
        let tree = self.driver.call("getUiTree", &p)?;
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
        for el in els {
            let depth = el["depth"].as_u64().unwrap_or_default().min(6);
            write!(
                out,
                "{}{}",
                "  ".repeat(depth as usize),
                el["role"].as_str().unwrap_or("control")
            )?;
            if el["isPassword"] == true {
                out.push_str(" (password)\n");
                continue;
            }
            for (k, sep) in [("name", " "), ("value", " = "), ("automationId", " #")] {
                if el[k].as_str().is_some_and(|s| !s.is_empty()) {
                    write!(out, "{sep}{}", el[k])?;
                }
            }
            if el["isEnabled"] == false {
                out.push_str(" (disabled)")
            }
            if el["isOffscreen"] == true {
                out.push_str(" (offscreen)")
            }
            let pt = &el["center"];
            write!(out, " @screen:{},{}", pt["x"], pt["y"])?;
            if let Some(img) = geometry::image_point(pt, &self.capture) {
                write!(out, " @img:{},{}", img["x"], img["y"])?;
            }
            out.push('\n');
        }
        Ok(message(out))
    }

    pub(super) fn wait(&mut self, a: &V) -> Result<V> {
        let ms = a["ms"].as_u64().context("Missing duration")?;
        let Some(query) = a["untilText"].as_str() else {
            delay(ms);
            return Ok(json!({"waitedMs":ms}));
        };
        self.driver.prepare()?;
        let start = Instant::now();
        let needle = query.to_lowercase();
        let w = self.active_target()?;
        let p = json!({"windowId":w["id"],"query":query,"maxElements":100});
        loop {
            let active = self.active_target()?;
            ensure!(
                active["id"] == w["id"] && active["pid"] == w["pid"],
                "Focus changed"
            );
            let tree = self.driver.call("getUiTree", &p)?;
            let elapsed = start.elapsed().as_millis() as u64;
            if let Some(el) = tree["elements"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|el| {
                    el["isPassword"] != true
                        && el["isOffscreen"] != true
                        && el["isEnabled"] == true
                        && el["name"]
                            .as_str()
                            .is_some_and(|s| s.to_lowercase().contains(&needle))
                })
            {
                return Ok(
                    json!({"waitedMs":elapsed,"matched":true,"windowId":w["id"],"role":el["role"],"screen":el["center"]}),
                );
            }
            if elapsed >= ms {
                return Ok(json!({"waitedMs":elapsed,"matched":false}));
            }
            delay((ms - elapsed).min(200));
        }
    }
}
