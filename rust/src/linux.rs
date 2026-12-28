//! X11 through xdotool, wmctrl and scrot, with grim and wl-clipboard on Wayland.
//! Accessibility uses the AT-SPI helper in `native/linux/background.py`.
use crate::{
    geometry::scaled_size,
    process::{self, TempDir, has, run},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const HELPER: (&str, &str) = (
    "background.py",
    include_str!("../../native/linux/background.py"),
);

pub fn call(method: &str, p: &V) -> Result<V> {
    match method {
        "getStatus" => status(),
        "getCursorPosition" => cursor(),
        "getActiveWindow" => Ok(active()),
        "listWindows" => Ok(json!({"windows":windows()?})),
        "windowAtPoint" => Ok(json!({"id":window_at(&windows()?, p)})),
        "screenshot" => screenshot(p),
        "getUiTree" => tree(p),
        "hostedProcesses" => Ok(json!({"processes":[]})),
        "background" => {
            require_x11()?;
            ensure!(
                p["window"]["processName"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty()),
                "Cannot verify the X11 window process"
            );
            process::helper("python3", HELPER, p)
        }
        "mouseMove" => {
            move_to(p["x"].as_i64(), p["y"].as_i64())?;
            Ok(json!({"x":p["x"],"y":p["y"]}))
        }
        "mouseClick" | "mouseDown" | "mouseUp" | "mouseScroll" => {
            if p["x"].is_i64() && p["y"].is_i64() {
                move_to(p["x"].as_i64(), p["y"].as_i64())?;
            }
            for args in mouse_commands(method, p) {
                run("xdotool", &args, None)?;
            }
            cursor()
        }
        "mouseDrag" => {
            run("xdotool", &drag_command(p)?, None)?;
            Ok(json!({"x":p["toX"],"y":p["toY"]}))
        }
        "typeText" => {
            let delay = p["delayMs"].as_u64().unwrap_or(5).to_string();
            // "--" keeps text such as "-v" from being read as an option.
            run(
                "xdotool",
                &[
                    "type",
                    "--delay",
                    &delay,
                    "--clearmodifiers",
                    "--",
                    p["text"].as_str().context("Missing text")?,
                ],
                None,
            )?;
            if p["pressEnter"] == true {
                run("xdotool", &["key", "Return"], None)?;
            }
            Ok(V::Null)
        }
        "keyPress" => {
            let mut keys: Vec<&str> = p["modifiers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(V::as_str)
                .map(key)
                .collect();
            keys.push(key(text(p, "key")?));
            let repeat = p["repeat"].as_u64().unwrap_or(1).clamp(1, 100).to_string();
            done(run(
                "xdotool",
                &["key", "--repeat", &repeat, &keys.join("+")],
                None,
            ))
        }
        "keyDown" => done(run("xdotool", &["keydown", key(text(p, "key")?)], None)),
        "keyUp" => done(run("xdotool", &["keyup", key(text(p, "key")?)], None)),
        "keyHold" => {
            let name = key(text(p, "key")?);
            run("xdotool", &["keydown", name], None)?;
            std::thread::sleep(Duration::from_millis(
                p["durationMs"].as_u64().unwrap_or(300).clamp(10, 10_000),
            ));
            done(run("xdotool", &["keyup", name], None))
        }
        "focusWindow" => {
            run(
                "xdotool",
                &["windowactivate", "--sync", text(p, "id")?],
                None,
            )?;
            Ok(active())
        }
        "minimizeWindow" => done(run("xdotool", &["windowminimize", text(p, "id")?], None)),
        "maximizeWindow" => wmctrl(&[
            "-ir",
            text(p, "id")?,
            "-b",
            "add,maximized_vert,maximized_horz",
        ]),
        "restoreWindow" => wmctrl(&[
            "-ir",
            text(p, "id")?,
            "-b",
            "remove,maximized_vert,maximized_horz",
        ]),
        "resizeWindow" => {
            let n = |k: &str| p[k].as_i64().unwrap_or(-1);
            let frame = format!("0,{},{},{},{}", n("x"), n("y"), n("width"), n("height"));
            wmctrl(&["-ir", text(p, "id")?, "-e", &frame])
        }
        "closeWindow" => wmctrl(&["-ic", text(p, "id")?]),
        "launchApp" => {
            let target = text(p, "target")?;
            let args: Vec<&str> = p["args"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(V::as_str)
                .collect();
            Ok(json!({"pid":process::launch(target, &args)?,"target":target}))
        }
        "getClipboard" => {
            let out = if has("wl-paste") {
                run::<&str>("wl-paste", &[], None)
            } else {
                run("xclip", &["-selection", "clipboard", "-o"], None)
            };
            Ok(json!({"text":out?}))
        }
        "setClipboard" => {
            let value = p["text"].as_str().context("Missing text")?;
            if has("wl-copy") {
                process::run_detached::<&str>("wl-copy", &[], value)?;
            } else {
                process::run_detached("xclip", &["-selection", "clipboard", "-i"], value)?;
            }
            Ok(V::Null)
        }
        _ => bail!("Unsupported platform operation"),
    }
}

fn done(result: Result<String>) -> Result<V> {
    result.map(|_| V::Null)
}
fn wmctrl(args: &[&str]) -> Result<V> {
    done(run("wmctrl", args, None))
}
fn text<'a>(p: &'a V, k: &str) -> Result<&'a str> {
    p[k].as_str().with_context(|| format!("Missing {k}"))
}

pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}
fn require_x11() -> Result<()> {
    ensure!(!wayland(), "Accessibility needs an X11 session on Linux");
    Ok(())
}

fn key(name: &str) -> &str {
    match name {
        "Enter" => "Return",
        "Space" => "space",
        "Backspace" => "BackSpace",
        "PageUp" => "Prior",
        "PageDown" => "Next",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        "ctrl" => "Control_L",
        "shift" => "Shift_L",
        "alt" => "Alt_L",
        "meta" => "Super_L",
        other => other,
    }
}

fn button(p: &V) -> &'static str {
    match p["button"].as_str() {
        Some("middle") => "2",
        Some("right") => "3",
        _ => "1",
    }
}

fn move_to(x: Option<i64>, y: Option<i64>) -> Result<()> {
    let (x, y) = x.zip(y).context("Missing coordinates")?;
    run(
        "xdotool",
        &["mousemove", "--sync", &x.to_string(), &y.to_string()],
        None,
    )
    .map(|_| ())
}

fn mouse_commands(method: &str, p: &V) -> Vec<Vec<String>> {
    let click = |count: u64, button: &str| {
        ["click", "--repeat", &count.to_string(), button]
            .map(String::from)
            .to_vec()
    };
    match method {
        "mouseDown" => vec![vec!["mousedown".into(), button(p).into()]],
        "mouseUp" => vec![vec!["mouseup".into(), button(p).into()]],
        "mouseScroll" => [("deltaY", "4", "5"), ("deltaX", "6", "7")]
            .into_iter()
            .filter_map(|(axis, negative, positive)| {
                let delta = p[axis].as_i64().filter(|d| *d != 0)?;
                let notches = ((delta.unsigned_abs() + 60) / 120).max(1);
                Some(click(notches, if delta > 0 { positive } else { negative }))
            })
            .collect(),
        _ => vec![click(
            p["clickCount"].as_u64().unwrap_or(1).clamp(1, 3),
            button(p),
        )],
    }
}

fn drag_command(p: &V) -> Result<Vec<String>> {
    let n = |k: &str| -> Result<String> {
        Ok(p[k]
            .as_i64()
            .with_context(|| format!("Missing {k}"))?
            .to_string())
    };
    let (sync, held) = ("--sync".to_string(), button(p).to_string());
    Ok(vec![
        "mousemove".into(),
        sync.clone(),
        n("fromX")?,
        n("fromY")?,
        "mousedown".into(),
        held.clone(),
        "mousemove".into(),
        sync,
        n("toX")?,
        n("toY")?,
        "mouseup".into(),
        held,
    ])
}

/// Read `xrandr --query` lines such as `DP-1 connected primary 1920x1080+0+0 ...`.
fn parse_displays(out: &str) -> Vec<V> {
    let mut list = Vec::new();
    for line in out.lines() {
        let mut words = line.split_whitespace();
        let (Some(name), Some("connected")) = (words.next(), words.next()) else {
            continue;
        };
        let mut mode = words.next();
        let primary = mode == Some("primary");
        if primary {
            mode = words.next();
        }
        // A connected but disabled output has no geometry.
        let geometry = mode.and_then(|m| {
            let (width, rest) = m.split_once('x')?;
            let mut n = rest.split('+').map(|s| s.parse::<i64>().ok());
            Some((
                width.parse::<i64>().ok()?,
                n.next()??,
                n.next()??,
                n.next()??,
            ))
        });
        let Some((width, height, x, y)) = geometry else {
            continue;
        };
        let bounds = json!({"x":x,"y":y,"width":width,"height":height});
        list.push(
            json!({"index":list.len(),"id":name,"name":name,"primary":primary,
            "bounds":bounds,"workArea":bounds,"scaleFactor":1}),
        );
    }
    list
}

fn displays() -> Vec<V> {
    let list = run("xrandr", &["--query"], None)
        .map(|out| parse_displays(&out))
        .unwrap_or_default();
    if !list.is_empty() {
        return list;
    }
    let bounds = json!({"x":0,"y":0,"width":1920,"height":1080});
    vec![
        json!({"index":0,"id":"default","name":"Default Display","primary":true,
        "bounds":bounds,"workArea":bounds,"scaleFactor":1}),
    ]
}

fn virtual_bounds(displays: &[V]) -> V {
    let edges = |k: &str, size: &str| {
        let sides = displays.iter().map(|d| {
            let start = d["bounds"][k].as_i64().unwrap_or(0);
            (start, start + d["bounds"][size].as_i64().unwrap_or(0))
        });
        sides
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap_or_default()
    };
    let ((x, right), (y, bottom)) = (edges("x", "width"), edges("y", "height"));
    json!({"x":x,"y":y,"width":right - x,"height":bottom - y})
}

fn parse_cursor(out: &str) -> Option<V> {
    let axis = |prefix: &str| {
        out.lines()
            .find_map(|l| l.trim().strip_prefix(prefix)?.parse::<i64>().ok())
    };
    Some(json!({"x":axis("X=")?,"y":axis("Y=")?}))
}
fn cursor() -> Result<V> {
    parse_cursor(&run("xdotool", &["getmouselocation", "--shell"], None)?)
        .context("Cannot read cursor")
}

fn status() -> Result<V> {
    let displays = displays();
    let input = has("xdotool");
    let capture = ["scrot", "grim", "import"].into_iter().any(has);
    let granted = |ok| if ok { "granted" } else { "denied" };
    Ok(json!({
        "platform":"linux",
        "driverName":if wayland() { "linux-wayland" } else { "linux-x11-xdotool" },
        "dpiAware":true,
        "virtualBounds":virtual_bounds(&displays),
        "displays":displays,
        "cursor":if input { cursor()? } else { json!({"x":0,"y":0}) },
        "activeWindow":if input { active() } else { V::Null },
        "permissions":{
            "screenCapture":granted(capture),"inputControl":granted(input),"accessibility":"unknown",
            "notes":if input && capture { "Linux desktop driver ready." }
                else { "Install xdotool, scrot (or grim on Wayland), wmctrl, and xclip for full Linux computer use." }
        }
    }))
}

fn process_name(pid: u64) -> String {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

// xdotool prints decimal window IDs while wmctrl prints the same IDs in hex.
fn xid(id: &str) -> Option<u64> {
    match id.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => id.parse().ok(),
    }
}

/// Read `wmctrl -lpG` lines: id, desktop, pid, x, y, width, height, host, title.
fn parse_window(line: &str) -> Option<(&str, u64, [i64; 4], &str)> {
    let mut rest = line.trim();
    let mut word = || {
        let (word, tail) = rest.split_once(char::is_whitespace)?;
        rest = tail.trim_start();
        Some(word)
    };
    let id = word()?;
    word()?.parse::<i64>().ok()?;
    let pid = word()?.parse().ok()?;
    let mut frame = [0; 4];
    for n in &mut frame {
        *n = word()?.parse().ok()?;
    }
    word()?;
    (!rest.is_empty()).then_some((id, pid, frame, rest))
}

fn windows() -> Result<Vec<V>> {
    if !has("wmctrl") {
        return Ok(vec![]);
    }
    let out = run("wmctrl", &["-lpG"], None)?;
    let focused = active()["id"].as_str().and_then(xid);
    Ok(out
        .lines()
        .filter_map(parse_window)
        .map(|(id, pid, [x, y, width, height], title)| {
            json!({"id":id,"pid":pid,"processName":process_name(pid),"title":title,
                "bounds":{"x":x,"y":y,"width":width,"height":height},
                "isMinimized":false,"isFocused":focused.is_some() && xid(id) == focused})
        })
        .collect())
}

fn active() -> V {
    let query = |args: &[&str]| {
        run("xdotool", args, None)
            .ok()
            .map(|s| s.trim().to_string())
    };
    let Some(id) = query(&["getactivewindow"]) else {
        return V::Null;
    };
    let Some(title) = query(&["getwindowname", &id]) else {
        return V::Null;
    };
    let pid = query(&["getwindowpid", &id])
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    json!({"id":id,"pid":pid,"processName":if pid > 0 { process_name(pid) } else { String::new() },
        "title":title,"bounds":{"x":0,"y":0,"width":0,"height":0},"isMinimized":false,"isFocused":true})
}

// wmctrl does not promise stacking order, so overlapping windows are ambiguous.
fn window_at(windows: &[V], pt: &V) -> V {
    let inside = |b: &V, k: &str, size: &str| {
        let (Some(n), Some(start)) = (pt[k].as_i64(), b[k].as_i64()) else {
            return false;
        };
        n >= start && n < start + b[size].as_i64().unwrap_or(0)
    };
    let mut hits = windows
        .iter()
        .filter(|w| inside(&w["bounds"], "x", "width") && inside(&w["bounds"], "y", "height"));
    match (hits.next(), hits.next()) {
        (Some(w), None) if w["isFocused"] == true => w["id"].clone(),
        _ => V::Null,
    }
}

fn tree(p: &V) -> Result<V> {
    require_x11()?;
    let wanted = p["windowId"].as_str();
    let window = windows()?
        .into_iter()
        .find(|w| match wanted {
            Some(id) => w["id"].as_str().and_then(xid) == xid(id),
            None => w["isFocused"] == true,
        })
        .filter(|w| w["processName"].as_str().is_some_and(|s| !s.is_empty()))
        .context("No visible window with a verified X11 process")?;
    let mut request = p.clone();
    request["action"] = "tree".into();
    request["window"] = window;
    let mut tree = process::helper("python3", HELPER, &request)?;
    if let Some(id) = wanted
        && tree["window"].is_object()
    {
        tree["window"]["id"] = id.into();
    }
    Ok(tree)
}

fn screenshot(p: &V) -> Result<V> {
    let status = status()?;
    let displays = status["displays"].as_array().context("No displays")?;
    let display = match p["display"].as_u64() {
        Some(i) => displays.get(i as usize).context("No such display")?,
        None => displays
            .iter()
            .find(|d| d["primary"] == true)
            .unwrap_or(&displays[0]),
    };
    let region = p["region"].is_object();
    let rect = if region {
        &p["region"]
    } else {
        &display["bounds"]
    };
    let n = |k: &str| -> Result<i32> {
        let v = rect[k].as_i64().with_context(|| format!("Missing {k}"))?;
        Ok(i32::try_from(v)?)
    };
    let (x, y, w, h) = (n("x")?, n("y")?, n("width")?, n("height")?);
    ensure!(w > 0 && h > 0, "Capture has empty bounds");

    let dir = TempDir::new()?;
    let raw = dir.file("raw.png");
    if has("grim") {
        run("grim", &["-g", &format!("{x},{y} {w}x{h}"), &raw], None)?;
    } else if has("scrot") {
        run("scrot", &["-a", &format!("{x},{y},{w},{h}"), &raw], None)?;
    } else if has("import") {
        let crop = format!("{w}x{h}+{x}+{y}");
        run("import", &["-window", "root", "-crop", &crop, &raw], None)?;
    } else {
        bail!("No screenshot tool. Install scrot (X11), grim (Wayland) or imagemagick");
    }

    // Without ImageMagick return the native-size PNG and a mapping to match.
    let (mut file, mut mime, mut iw, mut ih) = (raw.clone(), "image/png", w, h);
    if has("convert") {
        (iw, ih) = scaled_size(w, h, p);
        let mut args = vec![raw, "-resize".into(), format!("{iw}x{ih}!")];
        if p["format"] == "png" {
            file = dir.file("out.png");
        } else {
            file = dir.file("out.jpg");
            mime = "image/jpeg";
            args.push("-quality".into());
            args.push(p["quality"].as_u64().unwrap_or(85).to_string());
        }
        args.push(file.clone());
        run("convert", &args, None)?;
    }
    Ok(json!({
        "base64":dir.read_base64(&file)?,"mimeType":mime,
        "cursor":status["cursor"],"activeWindow":status["activeWindow"],
        "mapping":{"originX":x,"originY":y,"sourceWidth":w,"sourceHeight":h,"imageWidth":iw,"imageHeight":ih,
            "scaleX":f64::from(w)/f64::from(iw),"scaleY":f64::from(h)/f64::from(ih),
            "displayIndex":if region { V::Null } else { display["index"].clone() },
            "label":if region { "region" } else { "display" },
            "capturedAt":SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64}
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_xrandr_layouts_including_negative_origins_and_disabled_outputs() {
        let list = parse_displays(
            "Screen 0: minimum 8 x 8, current 3520 x 1080\n\
             HDMI-1 connected 1600x900+-1600+20 (normal left) 1mm x 1mm\n   1600x900 60.00*+\n\
             DP-1 connected primary 1920x1080+0+0 (normal) 1mm x 1mm\n\
             DP-2 connected (normal left inverted)\nDP-3 disconnected (normal)\n",
        );
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0]["bounds"],
            json!({"x":-1600,"y":20,"width":1600,"height":900})
        );
        assert_eq!(
            (&list[1]["index"], &list[1]["primary"]),
            (&json!(1), &json!(true))
        );
        assert_eq!(
            virtual_bounds(&list),
            json!({"x":-1600,"y":0,"width":3520,"height":1080})
        );
    }

    #[test]
    fn reads_wmctrl_rows_and_cursor() {
        assert_eq!(
            parse_window("0x03a00007  0 4242   10   -5   800  600  my-host  Notes  - draft"),
            Some(("0x03a00007", 4242, [10, -5, 800, 600], "Notes  - draft"))
        );
        assert_eq!(parse_window("0x1 -1 9 0 0 5 5 host "), None);
        assert_eq!(parse_window(""), None);
        assert_eq!(xid("0x03a00007"), xid("60817415"));
        assert_eq!(
            parse_cursor("X=12\nY=34\nSCREEN=0\nWINDOW=5\n"),
            Some(json!({"x":12,"y":34}))
        );
    }

    #[test]
    fn hit_test_rejects_overlaps_and_unfocused_windows() {
        let w = |id: &str, x: i32, focused: bool| json!({"id":id,"isFocused":focused,"bounds":{"x":x,"y":0,"width":100,"height":100}});
        let list = [w("a", 0, true), w("b", 50, false)];
        assert_eq!(window_at(&list, &json!({"x":10,"y":10})), "a");
        assert_eq!(window_at(&list, &json!({"x":60,"y":10})), V::Null);
        assert_eq!(window_at(&list, &json!({"x":120,"y":10})), V::Null);
        assert_eq!(window_at(&list, &json!({"x":10,"y":100})), V::Null);
    }

    #[test]
    fn builds_xdotool_mouse_commands() {
        assert_eq!(
            mouse_commands("mouseScroll", &json!({"deltaY":-240,"deltaX":10})),
            [
                ["click", "--repeat", "2", "4"],
                ["click", "--repeat", "1", "7"]
            ]
        );
        assert_eq!(
            mouse_commands("mouseClick", &json!({"button":"right","clickCount":9})),
            [["click", "--repeat", "3", "3"]]
        );
        assert_eq!(
            drag_command(&json!({"fromX":-5,"fromY":1,"toX":2,"toY":3}))
                .unwrap()
                .join(" "),
            "mousemove --sync -5 1 mousedown 1 mousemove --sync 2 3 mouseup 1"
        );
    }
}
