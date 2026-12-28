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
    tree: Option<V>,
    hit: Option<String>,
    hosted: Vec<V>,
    after: Option<V>,
    reads: Vec<(String, V)>,
    sent: Vec<(String, V)>,
    /// Steps for the activity widget and how each request ended.
    steps: Vec<String>,
}
#[path = "../tests/common/inspect.rs"]
mod listing;

type Fake = Rc<RefCell<Fixture>>;

impl Driver for Fake {
    fn show_step(&mut self, agent: &str, app: &str, text: &str) {
        self.borrow_mut()
            .steps
            .push(format!("{agent}/{app}: {text}"));
    }
    fn finish_step(&mut self, ok: bool) {
        self.borrow_mut()
            .steps
            .push(if ok { "ok" } else { "failed" }.into());
    }
    fn call(&mut self, method: &str, p: &V) -> Result<V> {
        let mut f = self.borrow_mut();
        f.reads.push((method.into(), p.clone()));
        let data = match method {
            "hostedProcesses" => json!({"processes":f.hosted}),
            "windowAtPoint" => json!({"id":f.hit}),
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
            "getUiTree" => f.tree.clone().unwrap_or_else(||json!({"elements":[
                {"role":"Edit","isPassword":true,"isEnabled":true,"name":"private","value":"private"},
                {"role":"Button","isEnabled":true,"name":"Apply","center":{"x":-1500,"y":80}}
            ]})),
            "getClipboard" => json!({"text":"test"}),
            _ => {
                f.sent.push((method.into(), p.clone()));
                if method == "background"
                    && let Some(tree) = f.after.take()
                {
                    f.tree = Some(tree);
                }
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
        tree: None,
        hit: None,
        hosted: vec![],
        after: None,
        reads: vec![],
        sent: vec![],
        steps: vec![],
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
fn inspect(p: &mut Protocol<Fake>, mut a: V) -> V {
    a["action"] = "inspect".into();
    let result = call(p, "background", a);
    assert_ne!(result["isError"], true, "{result}");
    listing::parse(result["content"][0]["text"].as_str().unwrap())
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
    let inspected = inspect(&mut p, json!({"windowId":"5"}));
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
fn refs_survive_narrower_inspections_and_keep_native_keys_private() {
    let (mut p, f) = setup(Policy::default());
    let first = inspect(&mut p, json!({"windowId":"5"}));
    assert!(!first.to_string().contains("native-secret"));
    let id = first["controls"][0]["ref"].clone();
    assert!(id.as_str().unwrap().len() < 6);
    f.borrow_mut().controls = Some(
        json!({"controls":[{"key":"other","role":"Edit","name":"Name","actions":["setValue"]}]}),
    );
    let second = inspect(&mut p, json!({"windowId":"5","roles":["Edit"]}));
    assert_ne!(second["controls"][0]["ref"], id);
    let mut op = json!({"action":"toggle","ref":id,"windowId":"5"});
    let unsupported = call(&mut p, "background", op.clone());
    assert_eq!(
        unsupported["structuredContent"]["error"]["code"],
        "unsupported_action"
    );
    op["action"] = "invoke".into();
    let result = data(&mut p, "background", op.clone());
    assert_eq!(result["dispatched"], true);
    assert_eq!(result["focusChanged"], false);
    // The same control keeps its ref when it is listed again.
    f.borrow_mut().controls = None;
    assert_eq!(
        inspect(&mut p, json!({"windowId":"5"}))["controls"][0]["ref"],
        id
    );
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

    let inspected = inspect(&mut p, json!({"windowId":"5"}));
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

    let edits = inspect(&mut p, json!({"windowId":"5","roles":["edit"]}));
    assert_eq!(edits["controls"].as_array().unwrap().len(), 2);
    assert_eq!(edits["head"], "Window 5: 2 matching controls (4 in total)");

    let by_query = inspect(&mut p, json!({"windowId":"5","query":"docs"}));
    assert_eq!(by_query["controls"].as_array().unwrap().len(), 1);
    assert_eq!(by_query["controls"][0]["name"], "Address Bar");
    assert_eq!(by_query["controls"][0]["value"], "C:\\docs");

    let capped = inspect(
        &mut p,
        json!({"windowId":"5","roles":["Edit"],"maxControls":1}),
    );
    assert_eq!(capped["controls"].as_array().unwrap().len(), 1);
    assert_eq!(
        capped["head"],
        "Window 5: controls 1-1 of 2 matching (4 in total)"
    );
    assert_eq!(capped["notes"], json!(["More: repeat with offset=1"]));

    let none = inspect(&mut p, json!({"windowId":"5","roles":["textbox"]}));
    assert_eq!(
        none["notes"],
        json!(["Available roles: Edit 2, Button 1, ListItem 1"])
    );

    denied(
        &mut p,
        "background",
        json!({"action":"invoke","windowId":"5","ref":"abc","query":"Save"}),
    );
}

fn other_window(f: &Fake) {
    let mut second = f.borrow().window.clone();
    second["id"] = "9".into();
    second["pid"] = 99.into();
    f.borrow_mut().extra_windows.push(second);
}

#[test]
fn window_wait_keeps_target_and_rejects_replaced_windows() {
    let (mut p, f) = setup(Policy::default());
    other_window(&f);
    data(&mut p, "screenshot", json!({"windowId":"9"}));
    let tree = call(&mut p, "ui_tree", json!({}));
    assert!(!tree.to_string().contains("@img:"));
    assert!(
        call(&mut p, "ui_tree", json!({"windowId":"9"}))
            .to_string()
            .contains("@img:")
    );
    let wait = data(&mut p, "wait", json!({"ms":50,"untilText":"apply"}));
    assert_eq!(wait["wait"]["matched"], true);
    assert_eq!(wait["targetWindow"]["id"], "9");
    assert_eq!(
        f.borrow()
            .reads
            .iter()
            .rev()
            .find(|r| r.0 == "getUiTree")
            .unwrap()
            .1["windowId"],
        "9"
    );
    let zoom = data(&mut p, "zoom", json!({"x1":0,"y1":0,"x2":40,"y2":30}));
    assert_eq!(zoom["targetWindow"]["id"], "9");
    let explicit = data(
        &mut p,
        "wait",
        json!({"ms":50,"windowId":"5","screenshotAfter":false}),
    );
    assert_eq!(explicit["windowId"], "5");
    f.borrow_mut().extra_windows[0]["pid"] = 123.into();
    denied(&mut p, "wait", json!({"ms":50,"untilText":"Apply"}));
    denied(&mut p, "zoom", json!({"x1":0,"y1":0,"x2":40,"y2":30}));
    assert_eq!(
        data(&mut p, "wait", json!({"ms":50,"windowId":"5"}))["targetWindow"]["id"],
        "5"
    );
}

#[test]
fn guard_occluded_and_moved_window_before_any_mouse_dispatch() {
    let (mut p, f) = setup(Policy::default());
    data(&mut p, "screenshot", json!({"windowId":"5"}));
    f.borrow_mut().sent.clear();
    f.borrow_mut().hit = Some("7".into());
    let click = json!({"action":"click","x":10,"y":20});
    let err = call(&mut p, "mouse", click.clone());
    assert_eq!(err["structuredContent"]["error"]["code"], "window_occluded");
    denied(
        &mut p,
        "batch",
        json!({"steps":[click],"screenshotAfter":false}),
    );
    denied(&mut p, "mouse", json!({"action":"click"}));
    denied(
        &mut p,
        "mouse",
        json!({"action":"drag","fromX":0,"fromY":1,"toX":15,"toY":10}),
    );
    assert!(f.borrow().sent.is_empty());
    f.borrow_mut().hit = Some("5".into());
    data(&mut p, "mouse", click.clone());
    f.borrow_mut().window["bounds"]["x"] = 0.into();
    assert_eq!(
        call(&mut p, "mouse", click)["structuredContent"]["error"]["code"],
        "stale_capture"
    );
    assert_eq!(f.borrow().sent.len(), 1);
    data(
        &mut p,
        "mouse",
        json!({"action":"click","coordSpace":"screen","x":100,"y":100}),
    );
}

#[test]
fn verified_actions_keep_other_window_refs_and_never_redispatch() {
    let (mut p, f) = setup(Policy::default());
    other_window(&f);
    let first = inspect(&mut p, json!({"windowId":"9"}));
    inspect(&mut p, json!({"windowId":"5"}));
    let mut op = json!({"windowId":"9","action":"invoke","ref":first["controls"][0]["ref"],"verify":{"untilText":"Apply","timeoutMs":50}});
    let ok = data(&mut p, "background", op.clone());
    assert_eq!(ok["verified"], true);
    assert_eq!(ok["timedOut"], false);
    assert_eq!(f.borrow().reads.last().unwrap().1["windowId"], "9");
    op["verify"]["untilText"] = "private".into();
    let timeout = data(&mut p, "background", op.clone());
    assert_eq!(timeout["timedOut"], true);
    assert_eq!(timeout["dispatched"], true);
    assert_eq!(timeout["verified"], false);
    assert_eq!(timeout["observed"], V::Null);
    op["verify"] = json!({"untilText":"Apply","toggleState":"On","timeoutMs":50});
    let unmet = data(&mut p, "background", op.clone());
    assert_eq!(unmet["verified"], false);
    assert_eq!(unmet["observed"]["name"], "Apply");
    op["verify"] = json!({"untilText":"private","timeoutMs":50});
    f.borrow_mut().tree = Some(json!({"window":{"id":"9","pid":88},"elements":[]}));
    let replaced = data(&mut p, "background", op.clone());
    assert_eq!(replaced["dispatched"], true);
    assert_eq!(replaced["verified"], false);
    assert_eq!(replaced["timedOut"], false);
    assert_eq!(replaced["verificationError"]["code"], "window_unavailable");
    op["verify"] = json!({"untilText":"Save","value":"private","absent":true});
    denied(&mut p, "background", op.clone());
    op["verify"]["untilText"] = " ".into();
    denied(&mut p, "background", op.clone());
    op["verify"] = json!({"untilText":"Apply","other":"private"});
    let invalid = call(&mut p, "background", op.clone());
    assert!(!invalid.to_string().contains("private"));
    assert_eq!(
        invalid["structuredContent"]["error"]["code"],
        "invalid_arguments"
    );
    denied(
        &mut p,
        "background",
        json!({"windowId":"9","action":"inspect","verify":{"untilText":"A"}}),
    );
    assert_eq!(f.borrow().sent.len(), 4);
}

#[test]
fn wait_checks_state_on_one_control_and_needs_complete_reads_for_absence() {
    let (mut p, f) = setup(Policy::default());
    let mut snapshot = json!({"window": {"id":"5","pid":14}, "truncated":false, "elements":[
        {"role":"Edit","name":"Input","value":"","isEnabled":true},
        {"role":"CheckBox","name":"Option","toggleState":"Indeterminate","isEnabled":true},
        {"role":"Edit","name":"Private","isPassword":true,"value":"secret","isEnabled":true}
    ]});
    let mut check = |tree: &V, mut condition: V, expected: bool| {
        f.borrow_mut().tree = Some(tree.clone());
        condition["ms"] = 50.into();
        condition["screenshotAfter"] = false.into();
        let result = data(&mut p, "wait", condition);
        assert_eq!(result["matched"], expected);
        assert!(!result.to_string().contains("secret"));
    };
    check(&snapshot, json!({"untilText":"INPUT","value":""}), true);
    check(&snapshot, json!({"untilText":"Option","value":""}), false);
    check(
        &snapshot,
        json!({"untilText":"Option","toggleState":"Indeterminate"}),
        true,
    );
    check(
        &snapshot,
        json!({"untilText":"Input","toggleState":"Indeterminate"}),
        false,
    );
    check(
        &snapshot,
        json!({"untilText":"Private","value":"secret"}),
        false,
    );
    let field = &mut snapshot["elements"][0];
    field["value"] = "Case ".into();
    check(
        &snapshot,
        json!({"untilText":"Input","value":"case"}),
        false,
    );
    snapshot["elements"][0]["valueTruncated"] = true.into();
    check(
        &snapshot,
        json!({"untilText":"Input","value":"Case "}),
        false,
    );
    let gone = json!({"untilText":"Input","absent":true});
    snapshot["elements"][0]["isEnabled"] = false.into();
    check(&snapshot, gone.clone(), false);
    snapshot["elements"][0]["isOffscreen"] = true.into();
    check(&snapshot, gone.clone(), true);
    snapshot["truncated"] = true.into();
    check(&snapshot, gone, false);
    denied(&mut p, "wait", json!({"ms":50,"value":""}));
}

#[test]
fn unmet_conditions_report_the_relevant_control() {
    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().tree = Some(
        json!({"window":{"id":"5","pid":14},"truncated":true,"elements":[
            {"role":"Text","name":"Option help","isEnabled":true},
            {"role":"CheckBox","name":"Option old","toggleState":"On","isEnabled":false},
            {"role":"CheckBox","name":"Option","toggleState":"Off","isEnabled":true},
            {"role":"Edit","name":"Option secret","isPassword":true,"value":"hunter2","isEnabled":true}
        ]}),
    );
    let mut wait = |mut c: V| {
        c["ms"] = 50.into();
        c["screenshotAfter"] = false.into();
        let result = data(&mut p, "wait", c);
        assert_eq!(result["matched"], false);
        assert_eq!(result["scanTruncated"], true);
        assert!(!result.to_string().contains("hunter2"));
        result["observed"].clone()
    };
    assert_eq!(
        wait(json!({"untilText":"option","toggleState":"On"})),
        json!({"name":"Option","role":"CheckBox","enabled":true,"toggleState":"Off"})
    );
    assert_eq!(
        wait(json!({"untilText":"Option old"})),
        json!({"name":"Option old","role":"CheckBox","enabled":false,"toggleState":"On"})
    );
    assert_eq!(
        wait(json!({"untilText":"option","absent":true}))["name"],
        "Option help"
    );
    assert_eq!(wait(json!({"untilText":"Option secret"})), V::Null);
}

#[test]
fn paged_native_results_do_not_apply_offset_twice() {
    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().controls = Some(
        json!({"controls":[{"role":"Edit","key":"secret","name":"Last","actions":["setValue"]}],"totalControls":450,"matchedControls":251,"truncated":true}),
    );
    let page = inspect(
        &mut p,
        json!({"windowId":"5","offset":250,"maxControls":5,"roles":["Edit"]}),
    );
    assert_eq!(page["controls"][0]["name"], "Last");
    assert_eq!(
        page["head"],
        "Window 5: controls 251-251 of 251 matching (450 in total)"
    );
    let notes = page["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].as_str().unwrap().starts_with("Incomplete scan"));
    assert!(!page.to_string().contains("secret"));
    let f = f.borrow();
    let native = &f.reads.last().unwrap().1;
    assert_eq!(native["offset"], 250);
    assert_eq!(native["roles"], json!(["Edit"]));
}

#[test]
fn tree_diffs_are_scoped_redacted_and_handle_truncation() {
    let (mut p, f) = setup(Policy::default());
    let args = json!({"diff":true});
    let tree = |p: &mut Protocol<Fake>, args: V| {
        call(p, "ui_tree", args)["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(tree(&mut p, args.clone()).contains("Full snapshot"));
    let unchanged = tree(&mut p, args.clone());
    assert!(unchanged.contains("Changes (+0, -0)") && !unchanged.contains("Apply"));
    assert!(tree(&mut p, json!({"diff":true,"query":"Apply"})).contains("Full snapshot"));
    f.borrow_mut().tree =
        Some(json!({"elements":[{"role":"Button","name":"Done","center":{"x":2,"y":3}}]}));
    let diff = tree(&mut p, args.clone());
    assert!(diff.contains("+ Button") && diff.contains("- Button") && !diff.contains("private"));
    let checkbox = |state: &str| {
        json!({"elements":[
            {"role":"CheckBox","name":"Option","toggleState":state},
            {"role":"Edit","name":"private","isPassword":true,"toggleState":"Indeterminate"}
        ]})
    };
    f.borrow_mut().tree = Some(checkbox("Off"));
    tree(&mut p, args.clone());
    f.borrow_mut().tree = Some(checkbox("On"));
    let changed = tree(&mut p, args.clone());
    assert!(
        changed.contains("Changes (+1, -1)")
            && changed.contains("toggle=Off")
            && changed.contains("toggle=On")
    );
    assert!(!changed.contains("Indeterminate"));
    f.borrow_mut().tree = Some(json!({"elements":[],"truncated":true}));
    assert!(tree(&mut p, args.clone()).contains("Full snapshot"));
    f.borrow_mut().tree = None;
    assert!(tree(&mut p, args).contains("Full snapshot"));
}

#[test]
fn actions_report_what_changed() {
    let (mut p, f) = setup(Policy::default());
    let button = |name: &str| {
        json!({"window":{"id":"5","pid":14},"truncated":false,"elements":[
            {"role":"Button","name":name,"isEnabled":true},
            {"role":"Edit","name":"Pin","isPassword":true,"value":"hunter2","isEnabled":true}
        ]})
    };
    f.borrow_mut().tree = Some(button("Apply"));
    let id = inspect(&mut p, json!({"windowId":"5"}))["controls"][0]["ref"].clone();
    let op = json!({"windowId":"5","action":"invoke","ref":id});
    f.borrow_mut().after = Some(button("Passed"));
    let changed = data(&mut p, "background", op.clone());
    assert_eq!(
        changed["changes"],
        json!(["- Button \"Apply\"", "+ Button \"Passed\""])
    );
    assert!(changed["changesIncomplete"].is_null() && changed["newWindows"].is_null());
    assert_eq!(data(&mut p, "background", op.clone())["changes"], json!([]));

    // A cut off list cannot prove that anything disappeared.
    let mut cut = button("Next");
    cut["truncated"] = true.into();
    f.borrow_mut().after = Some(cut);
    let partial = data(&mut p, "background", op.clone());
    assert_eq!(partial["changes"], json!(["+ Button \"Next\""]));
    assert_eq!(partial["changesIncomplete"], true);

    let mut many = button("Next");
    many["elements"] = (0..30)
        .map(|i| json!({"role":"Text","name":format!("Row {i}")}))
        .collect();
    f.borrow_mut().after = Some(many);
    let long = data(&mut p, "background", op.clone());
    assert_eq!(long["changes"].as_array().unwrap().len(), 20);
    assert_eq!(long["moreChanges"], 12);

    // The window closing is an outcome, not a failed action.
    f.borrow_mut().after = Some(json!({"window":{"id":"8","pid":1},"elements":[]}));
    let closed = data(&mut p, "background", op);
    assert_eq!(closed["dispatched"], true);
    assert_eq!(closed["changesError"]["code"], "window_unavailable");
    assert_eq!(f.borrow().sent.len(), 5);
}

#[test]
fn content_from_another_process_is_allowed_unless_that_app_is_blocked() {
    let (mut p, f) = setup(Policy {
        allowed: vec!["example".into()],
        ..Policy::default()
    });
    f.borrow_mut().hosted = vec![json!({"pid":77,"processName":"msedgewebview2"})];
    f.borrow_mut().controls = Some(json!({"controls":[],"totalControls":0,
        "matchedControls":0,"skippedControls":3,"truncated":false}));
    let empty = inspect(&mut p, json!({"windowId":"5"}));
    assert_eq!(f.borrow().reads.last().unwrap().1["hosted"], json!([77]));
    let notes = empty["notes"].to_string();
    assert!(notes.contains("computer_ui_tree") && notes.contains("Skipped 3"));
    f.borrow_mut().hosted = vec![json!({"pid":78,"processName":"Bitwarden"})];
    for (tool, args) in [
        ("background", json!({"windowId":"5","action":"inspect"})),
        ("ui_tree", json!({"windowId":"5"})),
        (
            "wait",
            json!({"windowId":"5","ms":50,"untilText":"a","screenshotAfter":false}),
        ),
    ] {
        let blocked = call(&mut p, tool, args);
        assert_eq!(
            blocked["structuredContent"]["error"]["code"], "policy_denied",
            "{tool}"
        );
    }
}

fn text(result: &V) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

#[test]
fn accepts_a_name_that_means_one_control() {
    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().controls = Some(json!({"controls":[
        {"key":"k1","role":"Edit","name":"Name","actions":["setValue"]},
        {"key":"k2","role":"Text","name":"Save","actions":["select"]},
        {"key":"k3","role":"Button","name":"Save","actions":["invoke"]},
        {"key":"k4","role":"Button","name":"Save as","actions":["invoke"]},
        {"key":"k5","role":"Button","name":"Delete","actions":["invoke"]},
        {"key":"k6","role":"Button","name":"Delete","actions":["invoke"]}
    ]}));
    let sent = |f: &Fake| {
        f.borrow()
            .sent
            .iter()
            .map(|(_, p)| p["key"].clone())
            .collect()
    };
    // No inspection came first. Case does not matter, and "Save as" is another name.
    let act = |a: V| {
        json!({"windowId":"5","action":"invoke"})
            .as_object()
            .map(|o| {
                let mut o = o.clone();
                o.extend(a.as_object().unwrap().clone());
                V::from(o)
            })
            .unwrap()
    };
    let done = data(&mut p, "background", act(json!({"query":"save"})));
    assert_eq!(done["dispatched"], true);
    data(&mut p, "background", act(json!({"ref":"Save as"})));
    let line = format!("{} Button \"Save\" [invoke]", done["ref"].as_str().unwrap());
    data(&mut p, "background", act(json!({"ref":line})));
    let keys: Vec<V> = sent(&f);
    assert_eq!(keys, ["k3", "k4", "k3"]);

    let args = json!({"windowId":5,"action":"setValue","ref":"Name","value":"Ann"});
    let whole = json!(args.to_string());
    let number = json!({"windowId":5,"action":"setValue","ref":"Name","value":5});
    for (args, sent) in [(args, "Ann"), (whole, "Ann"), (number, "5")] {
        data(&mut p, "background", args);
        assert_eq!(f.borrow_mut().sent.pop().unwrap().1["text"], sent);
    }

    // Two of them, part of a name, the wrong kind, or nothing: list the refs.
    for args in [
        json!({"ref":"Delete"}),
        json!({"query":"Sav"}),
        json!({"query":"Name"}),
        json!({"ref":"old9"}),
        json!({}),
    ] {
        let refused = call(&mut p, "background", act(args));
        assert_eq!(refused["isError"], true);
        let said = text(&refused);
        assert!(
            said.contains("Use a ref from this list:\nWindow 5:"),
            "{said}"
        );
        assert!(said.contains("with a ref from the list"), "{said}");
    }
    // A name can start with the ref of another control.
    let id = done["ref"].as_str().unwrap();
    f.borrow_mut().controls = Some(json!({"controls":[
        {"key":"k3","role":"Button","name":"Save","actions":["invoke"]},
        {"key":"k7","role":"Button","name":format!("{id} later"),"actions":["invoke"]},
        {"key":"k8","role":"Button","name":"abc12","actions":["invoke"]}
    ]}));
    for (args, key) in [
        (json!({"query":format!("{id} later")}), "k7"),
        (json!({"ref":id}), "k3"),
        (json!({"query":"abc12"}), "k8"),
    ] {
        data(&mut p, "background", act(args));
        assert_eq!(f.borrow_mut().sent.pop().unwrap().1["key"], key);
    }
    // Part of a line could be a name too. The quoted name settles it.
    denied(
        &mut p,
        "background",
        act(json!({"ref":format!("{id} Button")})),
    );
    let part = format!("{id} Button \"Save\"");
    data(&mut p, "background", act(json!({"ref":part})));
    assert_eq!(f.borrow_mut().sent.pop().unwrap().1["key"], "k3");
    // An old ref is not a name, even if a control is called that.
    denied(&mut p, "background", act(json!({"ref":"abc12"})));

    // A control that replaced one with the same name is the only one now.
    f.borrow_mut().controls = Some(json!({"controls":[
        {"key":"new","role":"Button","name":"Save","actions":["invoke"]}
    ]}));
    data(&mut p, "background", act(json!({"query":"Save"})));
    assert_eq!(f.borrow_mut().sent.pop().unwrap().1["key"], "new");

    // The rest of a long or unfinished list could hold a second one.
    f.borrow_mut().controls.as_mut().unwrap()["truncated"] = true.into();
    denied(&mut p, "background", act(json!({"ref":"Save"})));
    let keys: Vec<V> = sent(&f);
    assert_eq!(keys.len(), 3);
}

#[test]
fn names_of_controls_do_not_decide_the_kind_of_error() {
    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().controls = Some(json!({"controls":[
        {"key":"k","role":"Button","name":"App policy failsafe occluded","actions":["invoke"]}
    ]}));
    let args = json!({"windowId":"5","action":"invoke","ref":"old9"});
    let result = call(&mut p, "background", args);
    assert!(text(&result).contains("App policy failsafe"));
    assert_eq!(result["structuredContent"]["error"]["code"], "stale_ref");
    // The same goes for a name the agent sent.
    f.borrow_mut().controls = Some(json!({"controls":[
        {"key":"a","role":"Button","name":"App policy","actions":["invoke"]},
        {"key":"b","role":"Button","name":"App policy","actions":["invoke"]}
    ]}));
    let args = json!({"windowId":"5","action":"invoke","query":"App policy"});
    let result = call(&mut p, "background", args);
    assert_eq!(result["isError"], true);
    assert_ne!(
        result["structuredContent"]["error"]["code"],
        "policy_denied"
    );
}

#[test]
fn instructions_name_only_offered_tools() {
    let says = |tools: &[&str]| {
        let policy = Policy {
            tools: tools.iter().map(|t| format!("computer_{t}")).collect(),
            ..Policy::default()
        };
        let request = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}});
        let hello = setup(policy).0.handle(request).unwrap();
        hello["result"]["instructions"].as_str().unwrap().to_owned()
    };
    assert!(says(&[]).contains("to computer_mouse or computer_batch. This moves"));
    let mouse = says(&["screenshot", "mouse"]);
    assert!(mouse.contains("to computer_mouse. This moves") && !mouse.contains("batch"));
    // Whatever takes over the user's input comes with the request to ask first.
    for tools in [&["screenshot", "batch"][..], &["background", "keyboard"]] {
        assert!(says(tools).contains("ask before switching"));
    }
    assert!(!says(&["windows", "background"]).contains("ask before switching"));
}

#[test]
fn reads_arguments_as_small_models_send_them() {
    let (mut p, f) = setup(Policy::default());
    let last = |f: &Fake| f.borrow().sent.last().unwrap().clone();
    let args = json!({"action":"click","x":"100","y":20.0,"coordSpace":"screen","button":null,"screenshotAfter":"False","modifiers":"ctrl"});
    data(&mut p, "mouse", args);
    let (_, sent) = last(&f);
    assert_eq!((&sent["x"], &sent["y"]), (&json!(100), &json!(20)));
    let steps = r#"[{"action":"wait","ms":"10"},{"action":"focus_window","windowId":5}]"#;
    data(
        &mut p,
        "batch",
        json!({"steps":steps,"screenshotAfter":false}),
    );
    assert_eq!(last(&f).0, "focusWindow");
    assert_eq!(
        data(&mut p, "windows", json!({"action":"list","windowId":5}))["count"],
        1
    );
    let shot = call(
        &mut p,
        "screenshot",
        json!({"display":"1","maxWidth":"640"}),
    );
    assert_ne!(shot["isError"], true, "{shot}");
    assert_eq!(
        (&last(&f).1["display"], &last(&f).1["maxWidth"]),
        (&json!(1), &json!(640))
    );

    for (tool, args, expected) in [
        ("wait", json!({"ms":"1e2"}), "must be of type integer"),
        ("wait", json!({"ms":60.5}), "must be of type integer"),
        ("wait", json!({"ms":null}), "missing ms"),
        (
            "mouse",
            json!({"action":"move","x":"NaN","y":1}),
            "must be of type number",
        ),
        (
            "screenshot",
            json!({"display":"main"}),
            "must be of type integer or \"all\"",
        ),
        (
            "background",
            json!({"windowId":"1","action":"toggle","ref":"a1","toggleState":"On"}),
            "toggleState belongs inside verify, allowed here: action",
        ),
    ] {
        let result = call(&mut p, tool, args);
        assert!(text(&result).contains(expected), "{result}");
    }
}

#[test]
fn offers_only_the_chosen_tools() {
    let policy = Policy {
        tools: ["computer_windows", "computer_wait"]
            .map(String::from)
            .to_vec(),
        ..Policy::default()
    };
    let (mut p, _) = setup(policy);
    let mut ask = |method: &str| {
        let request = json!({"jsonrpc":"2.0","id":1,"method":method,"params":{}});
        p.handle(request).unwrap()["result"].take()
    };
    let hello = ask("initialize");
    assert!(
        !hello["instructions"]
            .as_str()
            .unwrap()
            .contains("computer_")
    );
    let tools = ask("tools/list")["tools"].take();
    let tools = tools.as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert!(
        tools
            .iter()
            .all(|t| !t.to_string().contains("screenshotAfter"))
    );
    denied(&mut p, "clipboard", json!({"action":"get"}));
    // A model that cannot see gets no picture either.
    assert_eq!(data(&mut p, "wait", json!({"ms":50}))["waitedMs"], 50);

    let policy = Policy {
        tools: vec!["computer_window".into()],
        ..Policy::default()
    };
    let error = Protocol::new(setup(Policy::default()).1, policy)
        .err()
        .unwrap();
    assert!(error.to_string().contains("computer_windows"), "{error}");
}

#[test]
fn errors_state_the_limit_and_recovery_without_echoing_input() {
    let (mut p, _) = setup(Policy::default());
    for (tool, args, expected) in [
        ("wait", json!({"ms":5}), "/ms: must be from 50 to 10000"),
        ("wait", json!({}), "/arguments: missing ms"),
        (
            "mouse",
            json!({"action":"secret"}),
            "/action: must be one of",
        ),
        ("wait", json!({"ms":60,"secret":1}), "allowed: "),
        (
            "wait",
            json!({"ms":"secret"}),
            "/ms: must be of type integer",
        ),
        (
            "background",
            json!({"windowId":"","action":"inspect"}),
            "/windowId: length must be at least 1",
        ),
        (
            "batch",
            json!({"steps":[{"action":"wait","ms":1}]}),
            "/steps/0/ms: must be from 10 to 5000",
        ),
        (
            "batch",
            json!({"steps":[{"action":"type","secret":"a"}]}),
            "/steps/0: ",
        ),
        (
            "batch",
            json!({"steps":[{"action":"secret"}]}),
            "/steps/0/action: must be one of move, click",
        ),
    ] {
        let result = call(&mut p, tool, args);
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(expected), "{text}");
        assert!(text.contains("Recovery (invalid_arguments)"), "{text}");
        assert!(!text.contains("secret"), "{text}");
    }
}

#[test]
fn tree_explains_empty_and_shallow_results() {
    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().tree = Some(json!({"elements":[]}));
    let mut text = |args: V| {
        call(&mut p, "ui_tree", args)["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(text(json!({"roles":["textbox"]})).contains("Nothing matched down to maxDepth 6"));
    f.borrow_mut().tree = Some(json!({"elements":[{"role":"Pane","name":"Web","depth":6}]}));
    assert!(text(json!({})).contains("Stopped at maxDepth 6"));
    assert!(!text(json!({"maxDepth":15})).contains("Stopped"));
}

#[test]
fn tells_the_user_what_really_happens() {
    let (mut p, f) = setup(Policy::default());
    let hello = json!({"clientInfo":{"name":"claude-code","version":"1"}});
    p.handle(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":hello}));
    let id = inspect(&mut p, json!({"windowId":"5"}))["controls"][0]["ref"].take();
    data(
        &mut p,
        "background",
        json!({"windowId":"5","action":"invoke","ref":id}),
    );
    data(
        &mut p,
        "batch",
        json!({"screenshotAfter":false,"steps":[
            {"action":"click","x":5,"y":5,"coordSpace":"screen"},
            {"action":"type","text":"private words"}
        ]}),
    );
    // The fixture window turned into a password manager.
    denied(&mut p, "keyboard", json!({"action":"press","key":"a"}));
    assert_eq!(
        f.borrow().steps,
        [
            "Claude Code/Example: Read the window",
            "ok",
            "Claude Code/Example: Press “Apply”",
            "ok",
            "Claude Code/: Click",
            "ok",
            "Claude Code/Example: Type 13 characters",
            "ok",
            "ok",
            "failed",
        ]
    );
}

#[test]
fn activity_stays_silent_when_nothing_happens_or_it_is_off() {
    for policy in [
        Policy {
            dry: true,
            ..Policy::default()
        },
        Policy {
            activity_widget: false,
            ..Policy::default()
        },
    ] {
        let (mut p, f) = setup(policy);
        data(&mut p, "keyboard", json!({"action":"press","key":"a"}));
        data(&mut p, "clipboard", json!({"action":"set","text":"x"}));
        data(&mut p, "windows", json!({"action":"close","windowId":"5"}));
        let wait = json!([{"action":"wait","ms":10}]);
        data(
            &mut p,
            "batch",
            json!({"steps":wait,"screenshotAfter":false}),
        );
        assert!(f.borrow().steps.iter().all(|s| s == "ok"));
    }
}

#[test]
fn marks_only_the_step_that_failed() {
    let (mut p, f) = setup(Policy::default());
    // Typing turns the fixture into a password manager, so the click is refused.
    denied(
        &mut p,
        "batch",
        json!({"steps":[
            {"action":"type","text":"x"},
            {"action":"click","x":5,"y":5,"coordSpace":"screen"}
        ]}),
    );
    assert_eq!(
        f.borrow().steps,
        ["Agent/Example: Type 1 character", "ok", "failed", "failed"]
    );

    let (mut p, f) = setup(Policy::default());
    data(
        &mut p,
        "wait",
        json!({"windowId":"5","ms":50,"untilText":"Missing","screenshotAfter":false}),
    );
    assert_eq!(
        f.borrow().steps,
        ["Agent/Example: Wait for “Missing”", "failed", "ok"]
    );

    let (mut p, f) = setup(Policy::default());
    f.borrow_mut().hosted = vec![json!({"pid":9,"processName":"KeePass"})];
    denied(
        &mut p,
        "wait",
        json!({"windowId":"5","ms":50,"untilText":"Private","screenshotAfter":false}),
    );
    assert_eq!(f.borrow().steps, ["failed"]);
}

#[test]
fn a_wait_on_a_captured_window_that_became_blocked_is_not_shown() {
    for wait in [json!({"ms":50}), json!({"ms":50,"untilText":"Private"})] {
        let (mut p, f) = setup(Policy::default());
        call(&mut p, "screenshot", json!({"windowId":"5"}));
        f.borrow_mut().window["title"] = "KeePass".into();
        f.borrow_mut().steps.clear();
        denied(&mut p, "wait", wait);
        assert_eq!(f.borrow().steps, ["failed"]);
    }
}
