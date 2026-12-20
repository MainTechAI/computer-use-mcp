//! Exercise actual MCP requests without accessing a desktop or injecting OS input.
use crate::{driver::Driver, policy::Policy, protocol::Protocol};
use anyhow::Result;
use serde_json::{Value as V, json};
use std::cell::RefCell;
use std::rc::Rc;

struct Fixture {
    window: V,
    extra_windows: Vec<V>,
    cursor: V,
    cursor_over_target: Option<bool>,
    controls: Option<V>,
    sent: Vec<(String, V)>,
}
type Fake = Rc<RefCell<Fixture>>;

impl Driver for Fake {
    fn call(&mut self, method: &str, p: &V) -> Result<V> {
        let mut f = self.borrow_mut();
        let data = match method {
            "getStatus" => json!({"virtualBounds":{"x":-1600,"y":0,"width":3520,"height":1080}}),
            "getCursorPosition" => f.cursor.clone(),
            "getActiveWindow" => f.window.clone(),
            "listWindows" => {
                let mut windows = vec![f.window.clone()];
                windows.extend(f.extra_windows.iter().cloned());
                json!({"windows": windows})
            }
            "screenshot" => {
                f.sent.push((method.into(), p.clone()));
                let mut m = json!({"originX":-1600,"originY":0,"imageWidth":800,"imageHeight":450,"scaleX":2,"scaleY":2});
                if let Some(r) = p.get("region").filter(|v| v.is_object()) {
                    m = json!({"originX":r["x"],"originY":r["y"],"imageWidth":r["width"],"imageHeight":r["height"],"scaleX":1,"scaleY":1});
                }
                let mut shot = json!({"base64":"YWJj","mimeType":"image/png","mapping":m,"cursor":f.cursor});
                if let Some(over) = f.cursor_over_target {
                    shot["cursorOverTarget"] = over.into();
                }
                shot
            }
            "background" if p["action"] == "inspect" => f.controls.clone().unwrap_or_else(|| {
                json!({"controls":[{"key":"native-secret","role":"Button","name":"Apply","actions":["invoke"]}]})
            }),
            "getUiTree" => json!({"elements":[
                {"role":"Edit","isPassword":true,"isEnabled":true,"name":"private","value":"private"},
                {"role":"Button","isEnabled":true,"name":"Apply","center":{"x":-1500,"y":80}}
            ]}),
            "getClipboard" => json!({"text":"test"}),
            _ => {
                f.sent.push((method.into(), p.clone()));
                if method == "typeText" {
                    f.window["title"] = "KeePass".into();
                }
                json!({"x":42,"y":24})
            }
        };
        Ok(data)
    }
}
fn setup(policy: Policy) -> (Protocol<Fake>, Fake) {
    let f = Rc::new(RefCell::new(Fixture {
        window: json!({"id":"5","pid":14,"processName":"Example","title":"Test","isMinimized":false,"bounds":{"x":-1600,"y":0,"width":800,"height":450}}),
        extra_windows: vec![],
        cursor: json!({"x":10,"y":10}),
        cursor_over_target: None,
        controls: None,
        sent: vec![],
    }));
    (Protocol::new(f.clone(), policy).unwrap(), f)
}
fn call(p: &mut Protocol<Fake>, name: &str, a: V) -> V {
    p.handle(json!({"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":format!("computer_{name}"),"arguments":a}})).unwrap()["result"].take()
}
fn data(p: &mut Protocol<Fake>, name: &str, a: V) -> V {
    let result = call(p, name, a);
    assert_ne!(result["isError"], true, "{result}");
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}
fn denied(p: &mut Protocol<Fake>, name: &str, a: V) {
    assert_eq!(call(p, name, a)["isError"], true);
}

#[test]
fn cursor_stays_visible_on_last_scaled_pixel() {
    let m = json!({"originX":-1600,"originY":0,"imageWidth":800,"imageHeight":450,"scaleX":2,"scaleY":2});
    assert_eq!(
        crate::geometry::image_point(&json!({"x":-1,"y":899}), &m),
        Some(json!({"x":799,"y":449}))
    );
    assert_eq!(
        crate::geometry::image_point(&json!({"x":0,"y":899}), &m),
        None
    );
}

#[test]
fn handshake_and_runtime_limits() {
    let (mut p, _) = setup(Policy {
        max_steps: 1,
        ..Policy::default()
    });
    assert!(
        p.handle(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .is_none()
    );
    let list = p
        .handle(json!({"jsonrpc":"2.0","id":"ok","method":"tools/list"}))
        .unwrap();
    assert_eq!(list["id"], "ok");
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 11);
    let batch = tools
        .iter()
        .find(|t| t["name"] == "computer_batch")
        .unwrap();
    assert_eq!(batch["inputSchema"]["properties"]["steps"]["maxItems"], 1);
    denied(
        &mut p,
        "batch",
        json!({"steps":[{"action":"click"},{"action":"click"}]}),
    );
    denied(&mut p, "mouse", json!({"action":"click","holdMs":10000}));
    denied(
        &mut p,
        "batch",
        json!({"steps":[{"action":"click","holdMs":10000}]}),
    );
    denied(&mut p, "wait", json!({"ms":-1}));
    denied(&mut p, "bogus", json!({}));
}
#[test]
fn dry_run_covers_all_mutations() {
    let (mut p, f) = setup(Policy {
        dry: true,
        ..Policy::default()
    });
    for (name, args) in [
        ("mouse", json!({"action":"right_click"})),
        ("keyboard", json!({"action":"type","text":"private"})),
        ("clipboard", json!({"action":"set","text":"private"})),
        ("windows", json!({"action":"close","windowId":"5"})),
        ("windows", json!({"action":"launch","target":"sample"})),
        (
            "batch",
            json!({"steps":[{"action":"focus_window","title":"test"},{"action":"press","key":"ctrl++"}],"screenshotAfter":false}),
        ),
    ] {
        let r = data(&mut p, name, args);
        assert_eq!(r["dryRun"], true);
        assert!(!r.to_string().contains("private"));
    }
    let inspected = data(
        &mut p,
        "background",
        json!({"action":"inspect","windowId":"5"}),
    );
    let r = data(
        &mut p,
        "background",
        json!({"action":"invoke","windowId":"5","ref":inspected["controls"][0]["ref"]}),
    );
    assert_eq!(r["dryRun"], true);
    assert!(f.borrow().sent.is_empty());
}
#[test]
fn mapping_and_zoom_replace_last_capture() {
    let (mut p, f) = setup(Policy::default());
    let shot = call(&mut p, "screenshot", json!({"includeWindows":true}));
    assert_eq!(shot["content"][1]["data"], "YWJj");
    f.borrow_mut().sent.clear();
    data(&mut p, "mouse", json!({"action":"move","x":800,"y":450}));
    let pt = f.borrow().sent[0].1.clone();
    assert_eq!(pt["x"], -2);
    assert_eq!(pt["y"], 898);
    denied(&mut p, "mouse", json!({"action":"move","x":801,"y":0}));
    denied(&mut p, "mouse", json!({"action":"click","x":4}));
    let z = data(&mut p, "zoom", json!({"x1":100,"y1":20,"x2":50,"y2":60}));
    assert_eq!(z["capture"]["originX"], -1500);
    assert_eq!(z["capture"]["imageWidth"], 100);
    let status = data(&mut p, "status", json!({}));
    assert_eq!(status["lastCapture"]["originY"], 40);
    f.borrow_mut().sent.clear();
    data(
        &mut p,
        "mouse",
        json!({"action":"drag","fromX":0,"fromY":0,"toX":10,"toY":20}),
    );
    let f = f.borrow();
    assert_eq!(f.sent[0].1["fromX"], -1500);
    assert_eq!(f.sent[0].1["toY"], 60);
}
#[test]
fn aliases_and_scroll() {
    let (mut p, f) = setup(Policy::default());
    data(
        &mut p,
        "keyboard",
        json!({"action":"press","key":"Control+ctrl++"}),
    );
    data(
        &mut p,
        "keyboard",
        json!({"action":"press","key":"cmd+return"}),
    );
    data(
        &mut p,
        "mouse",
        json!({"action":"scroll","amount":2,"direction":"up"}),
    );
    let f = f.borrow();
    assert_eq!(f.sent[0].1["modifiers"], json!(["ctrl"]));
    assert_eq!(f.sent[0].1["key"], "+");
    assert_eq!(f.sent[1].1["modifiers"], json!(["meta"]));
    assert_eq!(f.sent[1].1["key"], "Enter");
    assert_eq!(f.sent[2].1["deltaY"], -240);
}
#[test]
fn stale_capabilities_and_private_keys() {
    let (mut p, f) = setup(Policy::default());
    let inspect = json!({"action":"inspect","windowId":"5"});
    let first = data(&mut p, "background", inspect.clone());
    assert!(!first.to_string().contains("native-secret"));
    let mut op = json!({"action":"invoke","ref":first["controls"][0]["ref"],"windowId":"5"});
    let second = data(&mut p, "background", inspect);
    denied(&mut p, "background", op.clone());
    op["ref"] = second["controls"][0]["ref"].clone();
    op["action"] = "toggle".into();
    denied(&mut p, "background", op.clone());
    op["action"] = "invoke".into();
    let result = data(&mut p, "background", op.clone());
    assert_eq!(result["dispatched"], true);
    assert_eq!(result["focusChanged"], false);
    f.borrow_mut().window["pid"] = 22.into();
    denied(&mut p, "background", op);
    let f = f.borrow();
    assert_eq!(f.sent.len(), 1);
    assert_eq!(f.sent[0].0, "background");
    assert_eq!(f.sent[0].1["key"], "native-secret");
}
#[test]
fn guard_each_step_without_echoing_text() {
    let (mut p, f) = setup(Policy::default());
    let r = call(
        &mut p,
        "batch",
        json!({"steps":[{"action":"type","text":"private"},{"action":"click"}]}),
    );
    assert_eq!(r["isError"], true);
    assert!(r.to_string().contains("completedBeforeError"));
    assert!(!r.to_string().contains("private"));
    denied(
        &mut p,
        "background",
        json!({"action":"inspect","windowId":"5"}),
    );
    denied(&mut p, "ui_tree", json!({"windowId":"5"}));
    denied(&mut p, "windows", json!({"action":"focus","windowId":"5"}));
    assert_eq!(f.borrow().sent.len(), 1);
}
#[test]
fn failsafe_and_allowlist() {
    let (mut p, f) = setup(Policy {
        failsafe: true,
        allowed: vec!["example".into()],
        ..Policy::default()
    });
    f.borrow_mut().cursor = json!({"x":0,"y":1});
    denied(&mut p, "mouse", json!({"action":"click"}));
    f.borrow_mut().cursor = json!({"x":120,"y":20});
    f.borrow_mut().window["processName"] = "Other".into();
    denied(&mut p, "keyboard", json!({"action":"press","key":"a"}));
    assert!(f.borrow().sent.is_empty());
}
#[test]
fn accessibility_redacts_passwords_and_waits_for_enabled_controls() {
    let (mut p, _) = setup(Policy::default());
    data(&mut p, "screenshot", json!({}));
    let tree = call(&mut p, "ui_tree", json!({}));
    let text = tree["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("@img:50,40") && !text.contains("private"));
    let found = data(
        &mut p,
        "wait",
        json!({"ms":100,"untilText":"app","screenshotAfter":false}),
    );
    assert_eq!(found["matched"], true);
    let hidden = data(
        &mut p,
        "wait",
        json!({"ms":50,"untilText":"private","screenshotAfter":false}),
    );
    assert_eq!(hidden["matched"], false);
}
#[test]
fn windows_list_filters_and_target_metadata() {
    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().extra_windows = vec![
        json!({"id":"9","pid":99,"processName":"Notepad","title":"notes.txt - Notepad","isMinimized":false}),
        json!({"id":"12","pid":120,"processName":"explorer","title":"Downloads - File Explorer","isMinimized":false}),
    ];

    let all = data(&mut p, "windows", json!({"action":"list"}));
    assert_eq!(all["count"], 3);
    assert!(all["totalCount"].is_null());

    let by_proc = data(
        &mut p,
        "windows",
        json!({"action":"list","processName":"notepad.exe"}),
    );
    assert_eq!(by_proc["count"], 1);
    assert_eq!(by_proc["totalCount"], 3);
    assert_eq!(by_proc["windows"][0]["id"], "9");

    let by_title = data(
        &mut p,
        "windows",
        json!({"action":"list","title":"downloads"}),
    );
    assert_eq!(by_title["count"], 1);
    assert_eq!(by_title["totalCount"], 3);
    assert_eq!(by_title["windows"][0]["id"], "12");

    let by_id = data(&mut p, "windows", json!({"action":"list","windowId":"5"}));
    assert_eq!(by_id["count"], 1);
    assert_eq!(by_id["windows"][0]["processName"], "Example");

    let none = data(
        &mut p,
        "windows",
        json!({"action":"list","processName":"notepad","title":"Downloads"}),
    );
    assert_eq!(none["count"], 0);
    assert_eq!(none["totalCount"], 3);

    let shot = data(&mut p, "screenshot", json!({"windowTitle":"Downloads"}));
    assert_eq!(shot["targetWindow"]["id"], "12");
    assert_eq!(shot["targetWindow"]["processName"], "explorer");

    let missing = call(&mut p, "screenshot", json!({"windowTitle":"NoSuchWindow"}));
    assert_eq!(missing["isError"], true);
    let err = missing["content"][0]["text"].as_str().unwrap();
    assert!(
        err.contains("NoSuchWindow") && err.contains("action=\"list\""),
        "{err}"
    );
}
#[test]
fn background_errors_are_actionable() {
    let (mut p, f) = setup(Policy::default());

    let no_snap = call(
        &mut p,
        "background",
        json!({"action":"invoke","windowId":"5","ref":"abc-1"}),
    );
    assert_eq!(no_snap["isError"], true);
    assert!(
        no_snap["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("action=\"inspect\"")
    );

    let inspected = data(
        &mut p,
        "background",
        json!({"action":"inspect","windowId":"5"}),
    );
    let good_ref = inspected["controls"][0]["ref"].clone();

    let unknown = call(
        &mut p,
        "background",
        json!({"action":"invoke","windowId":"5","ref":"wrong-ref"}),
    );
    assert_eq!(unknown["isError"], true);
    assert!(
        unknown["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Unknown ref")
    );

    f.borrow_mut().window["title"] = "Changed Title".into();
    let changed = call(
        &mut p,
        "background",
        json!({"action":"invoke","windowId":"5","ref":good_ref}),
    );
    assert_eq!(changed["isError"], true);
    assert!(
        changed["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("changed since the last inspection")
    );

    f.borrow_mut().window["isMinimized"] = true.into();
    let minimized = call(
        &mut p,
        "background",
        json!({"action":"inspect","windowId":"5"}),
    );
    assert_eq!(minimized["isError"], true);
    assert!(
        minimized["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("minimized")
    );
}
#[test]
fn zoom_tracks_window_capture_and_cursor_over_target() {
    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().cursor = json!({"x":-1500,"y":100});
    f.borrow_mut().cursor_over_target = Some(false);

    let shot = data(&mut p, "screenshot", json!({"windowId":"5"}));
    assert_eq!(shot["targetWindow"]["id"], "5");
    assert_eq!(shot["cursor"]["overTarget"], false);
    assert!(shot["cursor"]["image"].is_null());

    f.borrow_mut().sent.clear();
    let zoomed = data(&mut p, "zoom", json!({"x1":10,"y1":20,"x2":60,"y2":80}));
    assert_eq!(zoomed["targetWindow"]["id"], "5");
    assert_eq!(f.borrow().sent[0].1["windowId"], "5");
    assert!(f.borrow().sent[0].1["region"].is_object());

    f.borrow_mut().sent.clear();
    let screen_zoom = data(
        &mut p,
        "zoom",
        json!({"x1":0,"y1":0,"x2":100,"y2":100,"coordSpace":"screen"}),
    );
    assert!(screen_zoom["targetWindow"].is_null());
    assert!(f.borrow().sent[0].1["windowId"].is_null());
}
#[test]
fn background_inspect_filters_and_caps() {
    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().controls = Some(json!({"controls":[
        {"key":"k1","role":"Button","name":"Save","actions":["invoke"]},
        {"key":"k2","role":"Edit","name":"Address Bar","value":"C:\\docs","actions":["setValue"]},
        {"key":"k3","role":"Edit","name":"Search","value":"","actions":["setValue"]},
        {"key":"k4","role":"ListItem","name":"notes.pdf","actions":["invoke","select"]}
    ]}));

    let edits = data(
        &mut p,
        "background",
        json!({"action":"inspect","windowId":"5","roles":["edit"]}),
    );
    assert_eq!(edits["controls"].as_array().unwrap().len(), 2);
    assert_eq!(edits["totalControls"], 4);
    assert_eq!(edits["truncated"], false);

    let by_query = data(
        &mut p,
        "background",
        json!({"action":"inspect","windowId":"5","query":"docs"}),
    );
    assert_eq!(by_query["controls"].as_array().unwrap().len(), 1);
    assert_eq!(by_query["controls"][0]["name"], "Address Bar");
    assert_eq!(by_query["totalControls"], 4);

    let capped = data(
        &mut p,
        "background",
        json!({"action":"inspect","windowId":"5","roles":["Edit"],"maxControls":1}),
    );
    assert_eq!(capped["controls"].as_array().unwrap().len(), 1);
    assert_eq!(capped["totalControls"], 4);
    assert_eq!(capped["matchedControls"], 2);
    assert_eq!(capped["truncated"], true);

    denied(
        &mut p,
        "background",
        json!({"action":"invoke","windowId":"5","ref":"abc","query":"Save"}),
    );
}
