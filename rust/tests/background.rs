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
    let result = client.data("background", args);
    println!("{label}: {} ms", start.elapsed().as_millis());
    result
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

    let inspect = json!({"windowId":window,"action":"inspect"});
    let first = client.data("background", inspect.clone());
    assert!(controls(&first).iter().all(|c| c["name"] != "Protected"));

    // Inspecting another window must not invalidate the refs above.
    let page = |query: &str, offset: u64, max: u64| {
        json!({"windowId":dense,"action":"inspect","query":query,"roles":["Button"],
            "offset":offset,"maxControls":max})
    };
    let small = timed(&mut client, "Cold search", page("Page item", 250, 5));
    assert_eq!(controls(&small).len(), 5);
    assert_eq!(small["matchedControls"], 260);
    let full = timed(&mut client, "Full page", page("Page item", 0, 250));
    assert_eq!(full["nextOffset"], 250);
    let last = timed(&mut client, "Last page", page("Page item", 250, 250));
    assert_eq!(controls(&last).len(), 10);
    let name = last["controls"][9]["name"].as_str().unwrap();
    let exact = timed(&mut client, "Exact search", page(name, 0, 250));
    assert_eq!(controls(&exact).len(), 1);
    assert_eq!(exact["controls"][0]["name"], name);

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
    let last = client.data("background", inspect);
    assert!(controls(&last).iter().any(|c| c["name"] == "Passed"));
}
