//! Live Windows test against two non-activating fixture windows that it starts
//! itself. Leave the mouse idle, then run:
//! cargo test --release --test background -- --ignored --nocapture
#![cfg(windows)]
mod common;
use common::Client;
use serde_json::{Value as V, json};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

struct Fixture(Child);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for_idle_pointer(client: &mut Client) {
    let started = Instant::now();
    let mut idle = Instant::now();
    let mut last = client.data("status", json!({}))["cursor"].take();
    while idle.elapsed() < Duration::from_millis(1200) {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "Pointer is busy. Run when idle."
        );
        sleep(Duration::from_millis(250));
        let cursor = client.data("status", json!({}))["cursor"].take();
        if cursor != last {
            idle = Instant::now();
            last = cursor;
        }
    }
}

fn timed(client: &mut Client, label: &str, args: V) -> V {
    let start = Instant::now();
    let result = client.inspect(args);
    println!("{label}: {} ms", start.elapsed().as_millis());
    result
}

/// The extended style of the server's cursor if it is directly above a window.
fn agent_cursor(client: &Client, window: &V) -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let target = window.as_str().unwrap().parse::<isize>().unwrap();
    let mut pid = 0;
    unsafe {
        let above = GetWindow(target as _, GW_HWNDPREV);
        GetWindowThreadProcessId(above, &mut pid);
        (pid == client.pid() && IsWindowVisible(above) != 0)
            .then(|| GetWindowLongW(above, GWL_EXSTYLE) as u32)
    }
}

/// The extended style of the server's activity widget.
fn activity_widget(client: &Client) -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let mut found = std::ptr::null_mut();
    loop {
        let mut pid = 0;
        unsafe {
            found = FindWindowExW(
                std::ptr::null_mut(),
                found,
                class.as_ptr(),
                std::ptr::null(),
            );
            if found.is_null() {
                return None;
            }
            GetWindowThreadProcessId(found, &mut pid);
            let style = GetWindowLongW(found, GWL_EXSTYLE) as u32;
            if pid == client.pid() && IsWindowVisible(found) != 0 && style & WS_EX_TOPMOST != 0 {
                return Some(style);
            }
        }
    }
}

/// The list of an open dropdown in a process.
fn open_list(pid: u32) -> Option<V> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let class: Vec<u16> = "ComboLBox\0".encode_utf16().collect();
    let mut list = std::ptr::null_mut();
    loop {
        let mut owner = 0;
        unsafe {
            list = FindWindowExW(std::ptr::null_mut(), list, class.as_ptr(), std::ptr::null());
            GetWindowThreadProcessId(list, &mut owner);
        }
        if list.is_null() {
            return None;
        }
        if owner == pid && unsafe { IsWindowVisible(list) } != 0 {
            return Some((list as isize).to_string().into());
        }
    }
}

fn controls(result: &V) -> &Vec<V> {
    result["controls"].as_array().unwrap()
}

#[test]
#[ignore = "operates real fixture windows, needs an idle pointer"]
fn background_control_keeps_focus_and_pointer() {
    let mut client = Client::start(false);
    wait_for_idle_pointer(&mut client);
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/background-windows.ps1"
    );
    let fixture = Fixture(
        Command::new("powershell.exe")
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let find = |client: &mut Client, title: &str| {
        let list = client.data("windows", json!({"action":"list","title":title}));
        let list = list["windows"].as_array().unwrap();
        list.iter()
            .find(|w| w["pid"] == fixture.0.id())
            .map(|w| w["id"].clone())
    };
    let (mut window, mut dense) = (None, None);
    for _ in 0..100 {
        window = find(&mut client, "MCP background fixture");
        dense = find(&mut client, "MCP pagination fixture");
        if window.is_some() && dense.is_some() {
            break;
        }
        sleep(Duration::from_millis(100));
    }
    let (window, dense) = window.zip(dense).expect("Fixtures not visible");

    // The fixture embeds a window of a second process, like WebView2 does.
    let started = Instant::now();
    let embedded = loop {
        let list = client.inspect(json!({"windowId":window,"query":"Embedded"}));
        if let Some(control) = controls(&list).first() {
            break control["ref"].clone();
        }
        assert!(started.elapsed() < Duration::from_secs(15), "{list}");
        sleep(Duration::from_millis(200));
    };
    let pressed = client.data(
        "background",
        json!({"windowId":window,"action":"invoke","ref":embedded}),
    );
    assert_eq!(
        pressed["changes"],
        json!([r#"- Button "Embedded""#, r#"+ Button "Embedded pressed""#])
    );
    assert_eq!(pressed["focusChanged"], false);
    // Also WS_EX_TOOLWINDOW, which keeps it out of window lists.
    let widget = activity_widget(&client).expect("No activity widget");
    assert_eq!(widget & 0x0808_00a0, 0x0808_00a0);
    // WS_EX_NOACTIVATE, WS_EX_LAYERED and WS_EX_TRANSPARENT, but not WS_EX_TOPMOST.
    let style = agent_cursor(&client, &window).expect("No agent cursor above the window");
    assert_eq!(style & 0x0808_0028, 0x0808_0020);
    client.tool("screenshot", json!({"maxWidth":320}));
    assert_eq!(agent_cursor(&client, &window), None);

    let everything = json!({"windowId":window});
    let first = client.inspect(everything.clone());
    assert!(controls(&first).iter().all(|c| c["name"] != "Protected"));

    // Inspecting another window must not invalidate the refs above.
    let page = |query: &str, offset: u64, max: u64| {
        json!({"windowId":dense,"query":query,"roles":["Button"],
            "offset":offset,"maxControls":max})
    };
    let small = timed(&mut client, "Cold search", page("Page item", 250, 5));
    assert_eq!(controls(&small).len(), 5);
    assert_eq!(
        small["head"],
        format!(
            "Window {}: controls 251-255 of 260 matching (263 in total)",
            dense.as_str().unwrap()
        )
    );
    let full = timed(&mut client, "Full page", page("Page item", 0, 250));
    assert_eq!(full["notes"], json!(["More: repeat with offset=250"]));
    let last = timed(&mut client, "Last page", page("Page item", 250, 250));
    assert_eq!(controls(&last).len(), 10);
    let name = last["controls"][9]["name"].as_str().unwrap();
    let exact = timed(&mut client, "Exact search", page(name, 0, 250));
    assert_eq!(controls(&exact).len(), 1);
    assert_eq!(exact["controls"][0]["name"], name);

    // A narrower search and one without results must not invalidate these refs either.
    client.inspect(json!({"windowId":window,"query":"Option"}));
    let none = client.inspect(json!({"windowId":window,"roles":["textbox"]}));
    assert!(
        none["notes"][0].as_str().unwrap().contains("Edit 1"),
        "{none}"
    );

    let diff = json!({"windowId":window,"query":"Option","diff":true});
    assert!(client.text("ui_tree", diff.clone()).contains("toggle=Off"));
    let before = client.data("status", json!({}));
    assert_ne!(before["activeWindow"]["id"], window);
    for (name, action, text, mut verify) in [
        ("Input", "setValue", Some("T3 ✓"), json!({"value":"T3 ✓"})),
        ("Option", "toggle", None, json!({"toggleState":"On"})),
        ("Apply", "invoke", None, json!({"absent":true})),
    ] {
        let control = controls(&first).iter().find(|c| c["name"] == name).unwrap();
        verify["untilText"] = name.into();
        verify["timeoutMs"] = 2000.into();
        let mut args =
            json!({"windowId":window,"action":action,"ref":control["ref"],"verify":verify});
        if let Some(text) = text {
            args["text"] = text.into();
        }
        let result = client.data("background", args);
        assert_eq!(result["verified"], true, "{result}");
        assert_eq!(result["dispatched"], true);
        let expected = match action {
            "setValue" => r#"+ Edit "Input" = "T3 ✓""#,
            "toggle" => r#"+ CheckBox "Option" (toggle=On)"#,
            _ => r#"+ Button "Passed""#,
        };
        let changes = result["changes"].as_array().unwrap();
        assert!(changes.iter().any(|c| c == expected), "{result}");
        assert_eq!(result["focusChanged"], false, "{action} changed focus");
        assert_eq!(result["cursorChanged"], false, "{action} moved the pointer");
        if action == "setValue" {
            let updated = timed(&mut client, "Changed name", page("Updated item", 0, 250));
            assert_eq!(controls(&updated).len(), 1);
        }
        if action == "toggle" {
            let changes = client.text("ui_tree", diff.clone());
            assert!(changes.contains("Changes (+1, -1)"), "{changes}");
            let line = |mark: &str, state: &str| {
                changes
                    .lines()
                    .any(|l| l.starts_with(mark) && l.contains(state))
            };
            assert!(line("- ", "toggle=Off") && line("+ ", "toggle=On"));
            let unmet = client.data(
                "wait",
                json!({"windowId":window,"untilText":"Option","toggleState":"Off","ms":50,"screenshotAfter":false}),
            );
            assert_eq!(
                unmet["observed"],
                json!({"name":"Option","role":"CheckBox","enabled":true,"toggleState":"On"})
            );
        }
    }
    // An open list belongs to the desktop. Reading must not continue into other windows.
    let sizes = controls(&first)
        .iter()
        .find(|c| c["name"] == "Sizes")
        .unwrap();
    let toggle_list = json!({"windowId":window,"action":"invoke","ref":sizes["ref"]});
    client.tool("background", toggle_list.clone());
    sleep(Duration::from_millis(300));
    // The list covers the button that opened it, but not the agent's cursor.
    let list = open_list(fixture.0.id()).expect("The list did not open");
    let cursor = agent_cursor(&client, &list);
    let tree = client.text(
        "ui_tree",
        json!({"windowId":window,"maxDepth":4,"maxElements":100}),
    );
    client.tool("background", toggle_list);
    sleep(Duration::from_millis(300));
    assert!(cursor.is_some(), "The open list covers the agent cursor");
    let style = agent_cursor(&client, &window).expect("The cursor left the window");
    assert_eq!(style & 0x0808_0028, 0x0808_0020, "The cursor stayed on top");
    // Do not print the tree: a failure would contain text from the user's windows.
    assert!(tree.contains("Large"), "The list did not open");
    assert!(
        !tree.contains("MCP pagination fixture") && !tree.contains("Page item"),
        "Read past the open list into another window"
    );
    let waited = client.data(
        "wait",
        json!({"windowId":window,"untilText":"Passed","ms":2000,"screenshotAfter":false}),
    );
    assert_eq!(waited["matched"], true);
    let after = client.data("status", json!({}));
    assert_eq!(after["activeWindow"]["id"], before["activeWindow"]["id"]);
    assert_eq!(after["cursor"], before["cursor"]);
    let added = timed(&mut client, "Changed structure", page("New item", 0, 250));
    assert_eq!(controls(&added).len(), 1);
    let last = client.inspect(everything);
    assert!(controls(&last).iter().any(|c| c["name"] == "Passed"));
}
