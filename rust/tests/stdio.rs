//! Drive the real executable over stdio. The first two tests need no desktop.
mod common;
use base64::{Engine, engine::general_purpose::STANDARD};
use common::{BIN, Client};
use serde_json::{Value as V, json};
use std::process::Command;

#[test]
fn negotiates_lists_tools_and_validates_arguments() {
    let mut client = Client::start(true);
    let tools = client.request("tools/list", json!({}))["tools"].take();
    let checked_in: V = serde_json::from_str(include_str!("../tools.json")).unwrap();
    assert_eq!(tools, checked_in);
    let invalid = client.tool("mouse", json!({"action":"oops"}));
    assert_eq!(invalid["isError"], true);
    let waited = client.data("wait", json!({"ms":50,"screenshotAfter":false}));
    assert_eq!(waited["waitedMs"], 50);
}

#[test]
fn prints_a_registration_for_this_binary() {
    let out = Command::new(BIN).arg("--print-config").output().unwrap();
    let config: V = serde_json::from_slice(&out.stdout).unwrap();
    let server = &config["mcpServers"]["desktop-control"];
    let command = std::fs::canonicalize(server["command"].as_str().unwrap()).unwrap();
    assert_eq!(command, std::fs::canonicalize(BIN).unwrap());
    assert_eq!(server["env"]["COMPUTER_USE_FAILSAFE_CORNER"], "true");
    let bad = Command::new(BIN).args(["--probe", "extra"]).output();
    assert!(!bad.unwrap().status.success());
}

#[test]
fn refuses_to_start_with_a_misspelled_input_mode() {
    let out = Command::new(BIN)
        .env("COMPUTER_USE_INPUT", "drivers")
        .output();
    let out = out.unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("COMPUTER_USE_INPUT must be"), "{error}");
}

#[test]
#[ignore = "reads the real desktop, run with --ignored on a desktop you can inspect"]
fn desktop_reads_and_zoom() {
    let mut client = Client::start(true);
    let status = client.data("status", json!({}));
    assert_eq!(status["policy"]["dryRun"], true);
    assert!(!status["displays"].as_array().unwrap().is_empty());
    let list = client.data("windows", json!({"action":"list"}));
    assert_eq!(list["windows"].as_array().unwrap().len(), list["count"]);

    let mut capture = |name: &str, args: V| -> V {
        let shot = client.tool(name, args);
        let text = shot["content"][0]["text"].as_str().unwrap();
        assert_ne!(shot["isError"], true, "{text}");
        let c = serde_json::from_str::<V>(text).unwrap()["capture"].take();
        assert_eq!(shot["content"][1]["mimeType"], "image/png");
        let png = STANDARD
            .decode(shot["content"][1]["data"].as_str().unwrap())
            .unwrap();
        assert!(png.starts_with(b"\x89PNG") && png[png.len() - 8..].starts_with(b"IEND"));
        let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!(size(16), c["imageWidth"]);
        assert_eq!(size(20), c["imageHeight"]);
        c
    };
    let screen = capture(
        "screenshot",
        json!({"format":"png","maxWidth":640,"showCursor":false}),
    );
    let zoom = capture("zoom", json!({"x1":0,"y1":0,"x2":32,"y2":32}));
    let scale = screen["scaleX"].as_f64().unwrap();
    assert_eq!(zoom["sourceWidth"], (32.0 * scale).ceil() as i64);
    assert_eq!(zoom["originX"], screen["originX"]);

    // Includes a worker ping on Windows, where captures do not need the worker.
    let check = Command::new(BIN).arg("--check").output().unwrap();
    assert!(check.status.success());
}
