mod background;
mod input;
mod inspect;

use crate::{driver::Driver, geometry, policy::Policy};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::time::Duration;

pub struct Session<D> {
    driver: D,
    policy: Policy,
    capture: V,
    snapshot: Option<background::Snapshot>,
}

pub fn message(text: String) -> V {
    json!({"content":[{"type":"text","text":text}]})
}
fn delay(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms))
}
fn defaults(args: &V, mut base: V) -> V {
    base.as_object_mut()
        .unwrap()
        .extend(args.as_object().unwrap().clone());
    base
}
fn action(a: &V) -> &str {
    a["action"].as_str().unwrap_or_default()
}
fn required<'a>(a: &'a V, k: &str) -> Result<&'a str> {
    a[k].as_str()
        .filter(|v| !v.trim().is_empty())
        .with_context(|| format!("Missing {k}"))
}

impl<D: Driver> Session<D> {
    pub fn new(driver: D, policy: Policy) -> Self {
        Self {
            driver,
            policy,
            capture: V::Null,
            snapshot: None,
        }
    }

    fn read(&mut self, method: &str) -> Result<V> {
        self.driver.call(method, &json!({}))
    }

    fn find(&mut self, a: &V) -> Result<V> {
        let id = a["windowId"].as_str().map(str::trim);
        let title = a["title"].as_str().or_else(|| a["windowTitle"].as_str());
        let process = a["processName"].as_str();
        let contains = |s: &V, q: Option<&str>| {
            q.is_none_or(|q| {
                !q.trim().is_empty()
                    && s.as_str()
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&q.to_lowercase())
            })
        };
        ensure!(
            id.is_some() || title.is_some() || process.is_some(),
            "Specify windowId, title or processName"
        );
        let mut list = self.read("listWindows")?;
        let w = list["windows"]
            .as_array_mut()
            .context("No windows")?
            .iter_mut()
            .find(|w| {
                if let Some(id) = id {
                    w["id"] == id
                } else {
                    contains(&w["title"], title) && contains(&w["processName"], process)
                }
            })
            .context("No matching window")?;
        self.policy.target(w)?;
        Ok(w.take())
    }
    fn check_cursor(&mut self) -> Result<V> {
        let c = self.read("getCursorPosition")?;
        self.policy.cursor(&c)?;
        Ok(c)
    }
    fn check_input(&mut self) -> Result<V> {
        // Check the foreground *after* potentially slow worker initialization.
        if !self.policy.dry {
            self.driver.prepare()?;
        }
        let c = self.check_cursor()?;
        let window = self.read("getActiveWindow")?;
        self.policy.target(&window)?;
        Ok(c)
    }

    fn screenshot(&mut self, a: &V, extra: V) -> Result<V> {
        let mut p = defaults(
            a,
            json!({"maxWidth":self.policy.width,"format":"jpeg","quality":85,"showCursor":true}),
        );
        if ["windowId", "windowTitle", "processName"]
            .iter()
            .any(|k| a.get(*k).is_some())
        {
            let w = self.find(a)?;
            p["windowId"] = w["id"].clone();
            p["pid"] = w["pid"].clone();
            #[cfg(target_os = "linux")]
            {
                ensure!(w["isMinimized"] == false, "Window unavailable");
                p["region"] = w["bounds"].clone();
            }
        }
        #[cfg(target_os = "linux")]
        if p["display"] == "all" && p["region"].is_null() {
            p["region"] = self.read("getStatus")?["virtualBounds"].take();
        }
        let mut shot = self.driver.call("screenshot", &p)?;
        let c = &shot["mapping"];
        let mut meta = defaults(
            &extra,
            json!({"capture":c,
            "cursor":{"screen":shot["cursor"],"image":geometry::image_point(&shot["cursor"],c)},
            "activeWindow":shot["activeWindow"],
            "coordinateHint":"Use image coordinates by default, or coordSpace=screen for physical pixels."}),
        );
        meta["capture"]["mimeType"] = shot["mimeType"].clone();
        if a["includeWindows"] == true {
            meta["windows"] = self.read("listWindows")?["windows"].take();
        }
        self.capture = c.clone();
        let mut out = message(meta.to_string());
        let mut image = json!({"type":"image","mimeType":shot["mimeType"]});
        image["data"] = shot["base64"].take();
        out["content"].as_array_mut().unwrap().push(image);
        Ok(out)
    }

    fn windows(&mut self, a: &V) -> Result<V> {
        let op = action(a);
        if !matches!(op, "list" | "active") && !self.policy.dry {
            self.driver.prepare()?;
        }
        match op {
            "list" => {
                let mut list = self.read("listWindows")?;
                list["count"] = list["windows"]
                    .as_array()
                    .map(Vec::len)
                    .unwrap_or_default()
                    .into();
                Ok(list)
            }
            "active" => Ok(json!({"activeWindow":self.read("getActiveWindow")?})),
            "launch" => {
                let target = required(a, "target")?;
                self.policy.check_names(target, "")?;
                self.check_cursor()?;
                if self.policy.dry {
                    return Ok(json!({"dryRun":true,"action":op,"target":target}));
                }
                self.driver.call("launchApp", a)
            }
            _ => {
                let w = self.find(a)?;
                self.check_cursor()?;
                let mut result = json!({"action":op,"window":w,"dryRun":self.policy.dry,"ok":true});
                if !self.policy.dry {
                    let method = match op {
                        "focus" | "focus_window" => "focusWindow",
                        "resize" => "resizeWindow",
                        "maximize" => "maximizeWindow",
                        "minimize" => "minimizeWindow",
                        "restore" => "restoreWindow",
                        "close" => "closeWindow",
                        _ => bail!("Unknown window action"),
                    };
                    let mut p = a.clone();
                    p["id"] = w["id"].clone();
                    let value = self.driver.call(method, &p)?;
                    if method == "focusWindow" {
                        result["activeWindow"] = value;
                    }
                }
                Ok(result)
            }
        }
    }
    fn clipboard(&mut self, a: &V) -> Result<V> {
        if action(a) == "get" {
            return self.read("getClipboard");
        }
        let text = a["text"].as_str().context("Supply clipboard text")?;
        if !self.policy.dry {
            self.driver.call("setClipboard", a)?;
        }
        Ok(json!({"ok":true,"dryRun":self.policy.dry,"length":text.encode_utf16().count()}))
    }

    pub fn call(&mut self, name: &str, a: &V) -> Result<V> {
        let mut result = match name {
            "computer_status" => {
                let mut status = self.read("getStatus")?;
                status["policy"] = self.policy.describe();
                status["lastCapture"] = self.capture.clone();
                status
            }
            "computer_screenshot" => return self.screenshot(a, json!({})),
            "computer_zoom" => {
                let bounds = self.read("getStatus")?;
                let region = geometry::zoom(a, &self.capture, &bounds["virtualBounds"])?;
                return self.screenshot(
                    &defaults(a, json!({"region":region,"format":"png","maxWidth":1600})),
                    json!({}),
                );
            }
            "computer_windows" => self.windows(a)?,
            "computer_background" => self.background(a)?,
            "computer_ui_tree" => return self.tree(a),
            "computer_clipboard" => self.clipboard(a)?,
            "computer_keyboard" => self.keyboard(a)?,
            "computer_mouse" => self.mouse(a)?,
            "computer_wait" => self.wait(a)?,
            "computer_batch" => self.batch(a)?,
            _ => bail!("Unknown tool"),
        };
        if a["screenshotAfter"]
            .as_bool()
            .unwrap_or(matches!(name, "computer_batch" | "computer_wait"))
        {
            if name != "computer_wait" {
                delay(a["afterDelayMs"].as_u64().unwrap_or(250));
            }
            let mut p = json!({});
            if !self.capture["displayIndex"].is_null() {
                p["display"] = self.capture["displayIndex"].clone();
            }
            let mut extra = json!({});
            extra[name.trim_start_matches("computer_")] = result.take();
            return self.screenshot(&p, extra);
        }
        Ok(message(result.to_string()))
    }
}
