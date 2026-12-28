mod activity;
pub mod background;
mod changes;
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
    capture_window: Option<V>,
    snapshots: std::collections::HashMap<String, background::Snapshot>,
    ref_prefix: String,
    ref_count: u64,
    trees: std::collections::VecDeque<(V, Vec<String>)>,
    agent: String,
}

fn same_window(a: &V, b: &V) -> bool {
    ["id", "pid", "processName"].iter().all(|k| a[*k] == b[*k])
}

fn same_frame(a: &V, b: &V) -> bool {
    same_window(a, b) && a["bounds"] == b["bounds"] && b["isMinimized"] == false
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
fn non_empty(v: &V) -> Option<&str> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty())
}
fn contains_ci(field: &V, needle: &str) -> bool {
    field
        .as_str()
        .unwrap_or_default()
        .to_lowercase()
        .contains(&needle.to_lowercase())
}
fn matches_process(field: &V, needle: &str) -> bool {
    let haystack = field.as_str().unwrap_or_default().to_lowercase();
    let lower = needle.to_lowercase();
    haystack.contains(&lower)
        || lower
            .strip_suffix(".exe")
            .is_some_and(|stem| !stem.is_empty() && haystack.contains(stem))
}
fn window_filters(a: &V) -> (Option<&str>, Option<&str>, Option<&str>) {
    (
        non_empty(&a["windowId"]),
        non_empty(&a["title"]).or_else(|| non_empty(&a["windowTitle"])),
        non_empty(&a["processName"]),
    )
}
fn matches_window(w: &V, id: Option<&str>, title: Option<&str>, process: Option<&str>) -> bool {
    id.is_none_or(|id| w["id"] == id)
        && title.is_none_or(|q| contains_ci(&w["title"], q))
        && process.is_none_or(|q| matches_process(&w["processName"], q))
}

impl<D: Driver> Session<D> {
    pub fn new(driver: D, policy: Policy) -> Self {
        Self {
            driver,
            policy,
            capture: V::Null,
            capture_window: None,
            snapshots: Default::default(),
            ref_prefix: String::new(),
            ref_count: 0,
            trees: Default::default(),
            agent: activity::agent_name(&V::Null),
        }
    }

    fn read(&mut self, method: &str) -> Result<V> {
        self.driver.call(method, &json!({}))
    }

    fn find(&mut self, a: &V) -> Result<V> {
        let (id, title, process) = window_filters(a);
        ensure!(
            id.is_some() || title.is_some() || process.is_some(),
            "Specify windowId, title or processName"
        );
        let mut list = self.read("listWindows")?;
        let w = list["windows"]
            .as_array_mut()
            .context("No windows")?
            .iter_mut()
            .find(|w| matches_window(w, id, title, process))
            .with_context(|| {
                let mut parts = vec![];
                if let Some(v) = id {
                    parts.push(format!("windowId={v:?}"));
                }
                if let Some(v) = title {
                    parts.push(format!("title={v:?}"));
                }
                if let Some(v) = process {
                    parts.push(format!("processName={v:?}"));
                }
                format!(
                    "No matching window ({}). Call computer_windows with action=\"list\" to see open windows.",
                    parts.join(", ")
                )
            })?;
        self.policy.target(w)?;
        Ok(w.take())
    }
    fn check_cursor(&mut self) -> Result<V> {
        let c = self.read("getCursorPosition")?;
        self.policy.cursor(&c)?;
        Ok(c)
    }
    /// The pointer position and the window that has the focus.
    fn check_input(&mut self) -> Result<(V, V)> {
        // Check the foreground *after* potentially slow worker initialization.
        if !self.policy.dry {
            self.driver.prepare_input()?;
        }
        let c = self.check_cursor()?;
        let window = self.read("getActiveWindow")?;
        self.policy.target(&window)?;
        Ok((c, window))
    }

    fn screenshot(&mut self, a: &V, extra: V, expected: Option<&V>) -> Result<V> {
        let mut p = defaults(
            a,
            json!({"maxWidth":self.policy.width,"format":"jpeg","quality":85,"showCursor":true}),
        );
        let mut target_window = None;
        if ["windowId", "windowTitle", "processName"]
            .iter()
            .any(|k| a.get(*k).is_some())
        {
            let w = self.find(a)?;
            if let Some(old) = expected {
                ensure!(
                    same_window(old, &w),
                    "Window changed. List windows and capture again."
                );
                ensure!(
                    w["isMinimized"] == false,
                    "Window minimized. Restore it first."
                );
                if p["region"].is_object() {
                    ensure!(
                        same_frame(old, &w),
                        "Captured window moved or resized. Take a new screenshot."
                    );
                }
            }
            p["windowId"] = w["id"].clone();
            p["pid"] = w["pid"].clone();
            #[cfg(target_os = "linux")]
            {
                ensure!(
                    w["isMinimized"] == false,
                    "Cannot capture minimized window '{}'. Restore it first.",
                    w["title"].as_str().unwrap_or("")
                );
                if p["region"].is_null() && w["bounds"].is_object() {
                    p["region"] = w["bounds"].clone();
                }
            }
            target_window = Some(w);
        }
        #[cfg(target_os = "linux")]
        if p["display"] == "all" && p["region"].is_null() {
            p["region"] = self.read("getStatus")?["virtualBounds"].take();
        }
        let text = match (&target_window, a["region"].is_object()) {
            (_, true) => "Zoom in",
            (Some(_), _) => "Look at the window",
            _ => "Look at the screen",
        };
        self.say(target_window.as_ref().unwrap_or(&V::Null), text);
        let mut shot = self.driver.call("screenshot", &p)?;
        let c = &shot["mapping"];
        let cursor_over_target = shot["cursorOverTarget"].as_bool().unwrap_or(true);
        let cursor_image = if cursor_over_target {
            geometry::image_point(&shot["cursor"], c)
        } else {
            None
        };
        let mut cursor_meta = json!({"screen":shot["cursor"],"image":cursor_image});
        if target_window.is_some() {
            cursor_meta["overTarget"] = cursor_over_target.into();
        }
        let mut meta = defaults(
            &extra,
            json!({"capture":c,
            "cursor":cursor_meta,
            "activeWindow":shot["activeWindow"],
            "coordinateHint":"Use image coordinates by default, or coordSpace=screen for physical pixels."}),
        );
        self.capture_window = target_window.clone();
        if let Some(w) = target_window {
            meta["targetWindow"] = w;
        }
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
                self.say(&V::Null, "List open windows");
                let mut list = self.read("listWindows")?;
                let (id, title, process) = window_filters(a);
                let filtered = id.is_some() || title.is_some() || process.is_some();
                let total = list["windows"].as_array().map(Vec::len).unwrap_or_default();
                if filtered && let Some(windows) = list["windows"].as_array_mut() {
                    windows.retain(|w| matches_window(w, id, title, process));
                    list["totalCount"] = total.into();
                }
                list["count"] = list["windows"]
                    .as_array()
                    .map(Vec::len)
                    .unwrap_or_default()
                    .into();
                Ok(list)
            }
            "active" => {
                self.say(&V::Null, "Check the active window");
                Ok(json!({"activeWindow":self.read("getActiveWindow")?}))
            }
            "launch" => {
                let target = required(a, "target")?;
                self.policy.check_names(target, "")?;
                self.check_cursor()?;
                if self.policy.dry {
                    return Ok(json!({"dryRun":true,"action":op,"target":target}));
                }
                self.say(&V::Null, &activity::launch(target));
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
                    self.say(&w, activity::window(op));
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
            self.say(&V::Null, &activity::clipboard(a));
            return self.read("getClipboard");
        }
        let text = a["text"].as_str().context("Supply clipboard text")?;
        if !self.policy.dry {
            self.say(&V::Null, &activity::clipboard(a));
            self.driver.call("setClipboard", a)?;
        }
        Ok(json!({"ok":true,"dryRun":self.policy.dry,"length":text.encode_utf16().count()}))
    }

    pub fn call(&mut self, name: &str, a: &V) -> Result<V> {
        let result = self.run(name, a);
        self.driver.finish_step(result.is_ok());
        result
    }

    fn run(&mut self, name: &str, a: &V) -> Result<V> {
        let mut wait_target = None;
        let mut result = match name {
            "computer_status" => {
                self.say(&V::Null, "Check the displays");
                let mut status = self.read("getStatus")?;
                status["policy"] = self.policy.describe();
                status["lastCapture"] = self.capture.clone();
                if let Some(input) = self.driver.input_status() {
                    status["input"] = input;
                }
                status
            }
            "computer_screenshot" => return self.screenshot(a, json!({}), None),
            "computer_zoom" => {
                let bounds = self.read("getStatus")?;
                let region = geometry::zoom(a, &self.capture, &bounds["virtualBounds"])?;
                let mut p = defaults(a, json!({"region":region,"format":"png","maxWidth":1600}));
                if a["coordSpace"] != "screen"
                    && let Some(w) = &self.capture_window
                {
                    p["windowId"] = w["id"].clone();
                }
                let expected = self.capture_window.clone();
                return self.screenshot(&p, json!({}), expected.as_ref());
            }
            "computer_windows" => self.windows(a)?,
            "computer_background" => self.background(a)?,
            "computer_ui_tree" => return self.tree(a),
            "computer_clipboard" => self.clipboard(a)?,
            "computer_keyboard" => self.keyboard(a)?,
            "computer_mouse" => self.mouse(a)?,
            "computer_wait" => {
                wait_target = if a["windowId"].is_string() {
                    Some(self.find(a)?)
                } else {
                    self.capture_window.clone()
                };
                self.wait(a, wait_target.as_ref())?
            }
            "computer_batch" => self.batch(a)?,
            _ => bail!("Unknown tool"),
        };
        let wanted = a["screenshotAfter"]
            .as_bool()
            .unwrap_or(matches!(name, "computer_batch" | "computer_wait"));
        // Without the screenshot tool the model may not be able to see at all.
        if wanted && self.policy.offers("computer_screenshot") {
            if name != "computer_wait" {
                delay(a["afterDelayMs"].as_u64().unwrap_or(250));
            }
            let mut p = json!({});
            if let Some(target) = &wait_target {
                p["windowId"] = target["id"].clone();
            } else if !self.capture["displayIndex"].is_null() {
                p["display"] = self.capture["displayIndex"].clone();
            }
            let mut extra = json!({});
            extra[name.trim_start_matches("computer_")] = result.take();
            return self.screenshot(&p, extra, wait_target.as_ref());
        }
        Ok(message(match result {
            V::String(text) => text,
            other => other.to_string(),
        }))
    }
}
