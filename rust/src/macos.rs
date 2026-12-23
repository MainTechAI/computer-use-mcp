//! CoreGraphics input and window reads run in `native/macos/desktop.swift`.
//! Accessibility uses `native/macos/background.swift`. Captures use the built-in
//! screencapture and sips tools.
use crate::{
    geometry::scaled_size,
    process::{self, TempDir, run},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::time::{SystemTime, UNIX_EPOCH};

const BACKGROUND: (&str, &str) = (
    "background.swift",
    include_str!("../../native/macos/background.swift"),
);
const DESKTOP: (&str, &str) = (
    "desktop.swift",
    include_str!("../../native/macos/desktop.swift"),
);

pub fn call(method: &str, p: &V) -> Result<V> {
    match method {
        "getStatus" | "getCursorPosition" | "listWindows" | "windowAtPoint" | "mouseMove"
        | "mouseClick" | "mouseDown" | "mouseUp" | "mouseDrag" | "mouseScroll" | "setClipboard" => {
            desktop(method, p)
        }
        "keyDown" | "keyUp" | "keyHold" | "keyPress" => with_key(method, p),
        "getActiveWindow" => Ok(desktop(method, p)?["window"].take()),
        "typeText" => {
            desktop(method, p)?;
            if p["pressEnter"] == true {
                press("Enter", &[])?;
            }
            Ok(V::Null)
        }
        "screenshot" => screenshot(p),
        "getUiTree" => {
            let window = windows()?
                .into_iter()
                .find(|w| match p["windowId"].as_str() {
                    Some(id) => w["id"] == id,
                    None => w["isFocused"] == true,
                })
                .context("No visible window for accessibility inspection")?;
            let mut request = p.clone();
            request["action"] = "tree".into();
            request["window"] = window;
            process::helper("swift", BACKGROUND, &request)
        }
        "hostedProcesses" => Ok(json!({"processes":[]})),
        "background" => process::helper("swift", BACKGROUND, p),
        "focusWindow" => focus(p),
        "restoreWindow" => focus(p).map(|_| V::Null),
        "minimizeWindow" => {
            let pid = find(p)?["pid"].clone();
            script(&format!(
                "tell application \"System Events\" to tell (first process whose unix id is {pid}) to set value of attribute \"AXMinimized\" of window 1 to true"
            ))
        }
        "maximizeWindow" => {
            focus(p)?;
            press("f", &["ctrl", "meta"])
        }
        "closeWindow" => {
            focus(p)?;
            press("w", &["meta"])
        }
        "resizeWindow" => {
            let w = find(p)?;
            let n = |k: &str| p[k].as_i64().or(w["bounds"][k].as_i64()).unwrap_or(0);
            script(&format!(
                "tell application \"System Events\" to tell (first process whose unix id is {}) to tell window 1\nset position to {{{}, {}}}\nset size to {{{}, {}}}\nend tell",
                w["pid"],
                n("x"),
                n("y"),
                n("width"),
                n("height")
            ))
        }
        "launchApp" => {
            let target = p["target"].as_str().context("Missing target")?;
            let mut args = vec!["-a", target];
            let extra: Vec<&str> = p["args"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(V::as_str)
                .collect();
            if !extra.is_empty() {
                args.push("--args");
                args.extend(extra);
            }
            run("open", &args, None)?;
            Ok(json!({"pid":null,"target":target}))
        }
        "getClipboard" => Ok(json!({"text":run::<&str>("pbpaste", &[], None)?})),
        _ => bail!("Unsupported platform operation"),
    }
}

fn desktop(method: &str, p: &V) -> Result<V> {
    process::helper("swift", DESKTOP, &json!({"method":method,"params":p}))
}

fn script(source: &str) -> Result<V> {
    run("osascript", &["-e", source], None).map(|_| V::Null)
}

fn windows() -> Result<Vec<V>> {
    match desktop("listWindows", &json!({}))?["windows"].take() {
        V::Array(list) => Ok(list),
        _ => bail!("Unreadable window list"),
    }
}
fn find(p: &V) -> Result<V> {
    windows()?
        .into_iter()
        .find(|w| w["id"] == p["id"])
        .context("No matching window. List windows again")
}

fn focus(p: &V) -> Result<V> {
    let pid = find(p)?["pid"].clone();
    script(&format!(
        "tell application \"System Events\" to set frontmost of first process whose unix id is {pid} to true"
    ))?;
    Ok(desktop("getActiveWindow", &json!({}))?["window"].take())
}

fn press(key: &str, modifiers: &[&str]) -> Result<V> {
    with_key("keyPress", &json!({"key":key,"modifiers":modifiers}))
}
fn with_key(method: &str, p: &V) -> Result<V> {
    let name = p["key"].as_str().context("Missing key")?;
    let mut p = p.clone();
    p["code"] = keycode(name)
        .with_context(|| format!("Unsupported macOS key name {name:?}"))?
        .into();
    desktop(method, &p)
}

fn keycode(name: &str) -> Option<u16> {
    let lower = name.to_ascii_lowercase();
    Some(match lower.as_str() {
        "a" => 0,
        "s" => 1,
        "d" => 2,
        "f" => 3,
        "h" => 4,
        "g" => 5,
        "z" => 6,
        "x" => 7,
        "c" => 8,
        "v" => 9,
        "b" => 11,
        "q" => 12,
        "w" => 13,
        "e" => 14,
        "r" => 15,
        "y" => 16,
        "t" => 17,
        "1" => 18,
        "2" => 19,
        "3" => 20,
        "4" => 21,
        "6" => 22,
        "5" => 23,
        "=" => 24,
        "9" => 25,
        "7" => 26,
        "-" => 27,
        "8" => 28,
        "0" => 29,
        "]" => 30,
        "o" => 31,
        "u" => 32,
        "[" => 33,
        "i" => 34,
        "p" => 35,
        "enter" => 36,
        "l" => 37,
        "j" => 38,
        "'" => 39,
        "k" => 40,
        ";" => 41,
        "\\" => 42,
        "," => 43,
        "/" => 44,
        "n" => 45,
        "m" => 46,
        "." => 47,
        "tab" => 48,
        "space" => 49,
        "`" => 50,
        "backspace" => 51,
        "escape" => 53,
        "meta" => 55,
        "shift" => 56,
        "capslock" => 57,
        "alt" => 58,
        "ctrl" => 59,
        "f17" => 64,
        "f18" => 79,
        "f19" => 80,
        "f20" => 90,
        "f5" => 96,
        "f6" => 97,
        "f7" => 98,
        "f3" => 99,
        "f8" => 100,
        "f9" => 101,
        "f11" => 103,
        "f13" => 105,
        "f16" => 106,
        "f14" => 107,
        "f10" => 109,
        "f12" => 111,
        "f15" => 113,
        "insert" => 114,
        "home" => 115,
        "pageup" => 116,
        "delete" => 117,
        "f4" => 118,
        "end" => 119,
        "f2" => 120,
        "pagedown" => 121,
        "f1" => 122,
        "arrowleft" => 123,
        "arrowright" => 124,
        "arrowdown" => 125,
        "arrowup" => 126,
        _ => return None,
    })
}

struct Plan {
    args: Vec<String>,
    bounds: V,
    index: V,
    label: String,
}

/// A region wins over a window so a zoom keeps its exact crop.
fn plan(p: &V, status: &V, window: Option<&V>) -> Result<Plan> {
    if p["region"].is_object() {
        let r = &p["region"];
        return Ok(Plan {
            args: vec![
                "-R".into(),
                format!("{},{},{},{}", r["x"], r["y"], r["width"], r["height"]),
            ],
            bounds: r.clone(),
            index: V::Null,
            label: "region".into(),
        });
    }
    if let Some(w) = window {
        let id = w["id"].as_str().context("Missing window ID")?;
        return Ok(Plan {
            args: vec!["-l".into(), id.into()],
            bounds: w["bounds"].clone(),
            index: V::Null,
            label: format!("window {id}"),
        });
    }
    let list = status["displays"].as_array().context("No displays")?;
    let d = match p["display"].as_u64() {
        Some(i) => list.get(i as usize),
        None => list
            .iter()
            .find(|d| d["primary"] == true)
            .or_else(|| list.first()),
    }
    .context("No such display")?;
    let index = d["index"].as_u64().context("Missing display index")?;
    Ok(Plan {
        args: vec!["-D".into(), (index + 1).to_string()],
        bounds: d["bounds"].clone(),
        index: index.into(),
        label: format!("display {index}"),
    })
}

fn screenshot(p: &V) -> Result<V> {
    let status = desktop("getStatus", &json!({}))?;
    let window = match p["windowId"].as_str() {
        Some(id) if !p["region"].is_object() => Some(find(&json!({"id":id}))?),
        _ => None,
    };
    let plan = plan(p, &status, window.as_ref())?;
    let n = |k: &str| -> Result<i32> {
        let v = plan.bounds[k]
            .as_i64()
            .with_context(|| format!("Missing {k}"))?;
        Ok(i32::try_from(v)?)
    };
    let (x, y, w, h) = (n("x")?, n("y")?, n("width")?, n("height")?);
    ensure!(w > 0 && h > 0, "Capture has empty bounds");

    let dir = TempDir::new()?;
    let png = p["format"] == "png";
    let raw = dir.file("raw.png");
    let file = dir.file(if png { "out.png" } else { "out.jpg" });
    let mut args: Vec<String> = ["-x", "-t", "png"].map(String::from).to_vec();
    if p["showCursor"] != false {
        args.push("-C".into());
    }
    args.extend(plan.args);
    args.push(raw.clone());
    run("screencapture", &args, None)?;

    let (iw, ih) = scaled_size(w, h, p);
    let mut args = vec!["-z".into(), ih.to_string(), iw.to_string()];
    let format = if png { "png" } else { "jpeg" };
    args.extend(["-s", "format", format].map(String::from));
    if !png {
        args.extend(["-s".into(), "formatOptions".into()]);
        args.push(p["quality"].as_u64().unwrap_or(85).to_string());
    }
    args.extend([raw, "--out".into(), file.clone()]);
    run("sips", &args, None)?;
    Ok(json!({
        "base64":dir.read_base64(&file)?,"mimeType":format!("image/{format}"),
        "cursor":status["cursor"],"activeWindow":status["activeWindow"],
        "mapping":{"originX":x,"originY":y,"sourceWidth":w,"sourceHeight":h,"imageWidth":iw,"imageHeight":ih,
            "scaleX":f64::from(w)/f64::from(iw),"scaleY":f64::from(h)/f64::from(ih),
            "displayIndex":plan.index,"label":plan.label,
            "capturedAt":SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64}
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_normalized_key_names() {
        assert_eq!(keycode("Enter"), Some(36));
        assert_eq!(keycode("F12"), Some(111));
        assert_eq!(keycode("A"), Some(0));
        assert_eq!(keycode("ArrowUp"), Some(126));
        assert_eq!(keycode("VolumeUp"), None);
    }

    #[test]
    fn capture_prefers_region_then_window_then_display() {
        let frame = json!({"x":0,"y":0,"width":100,"height":50});
        let status = json!({"displays":[
            {"index":0,"primary":false,"bounds":frame},
            {"index":1,"primary":true,"bounds":{"x":100,"y":0,"width":200,"height":90}}
        ]});
        let window = json!({"id":"7","bounds":frame});
        let region = json!({"region":{"x":-5,"y":2,"width":30,"height":40}});
        assert_eq!(
            plan(&region, &status, Some(&window)).unwrap().args,
            ["-R", "-5,2,30,40"]
        );
        assert_eq!(
            plan(&json!({}), &status, Some(&window)).unwrap().args,
            ["-l", "7"]
        );
        let primary = plan(&json!({}), &status, None).unwrap();
        assert_eq!(primary.args, ["-D", "2"]);
        assert_eq!(primary.index, 1);
        assert_eq!(primary.bounds["width"], 200);
        assert!(plan(&json!({"display":5}), &status, None).is_err());
    }
}
