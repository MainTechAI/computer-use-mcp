//! Real MCP requests against a pretend virtual mouse and keyboard. No driver is
//! opened and nothing reaches the desktop.
use super::keymap::{KeySyms, KeyType, Keymap};
use super::*;
use crate::{policy::Policy, protocol::Protocol};
use std::cell::RefCell;

struct World {
    missing: bool,
    exclusive: bool,
    detached: bool,
    /// The user holds Shift on another keyboard.
    shift: bool,
    window: V,
    at: (f64, f64),
    /// Pixels per count, as set by the user's pointer speed.
    speed: f64,
    displays: Vec<(i32, i32, i32, i32)>,
    jumps: bool,
    crossing: bool,
    caps: bool,
    cyrillic: bool,
    refused: Option<Target>,
    /// Fail when this many more events have been sent.
    fails_after: Option<usize>,
    sent: Vec<Event>,
    /// What the activity widget was told, with `None` until a step ends.
    steps: Vec<(String, Option<bool>)>,
    opened: usize,
}

thread_local! {
    static WORLD: RefCell<World> = RefCell::new(World {
        missing: false,
        exclusive: false,
        detached: false,
        shift: false,
        window: json!({"id":"5","pid":14,"processName":"Example","title":"Test"}),
        at: (100.0, 100.0),
        speed: 1.0,
        displays: vec![(0, 0, 1920, 1080), (-1600, 200, 0, 1100)],
        jumps: false,
        crossing: false,
        caps: false,
        cyrillic: false,
        refused: None,
        fails_after: None,
        sent: vec![],
        steps: vec![],
        opened: 0,
    });
}
fn world<T>(f: impl FnOnce(&mut World) -> T) -> T {
    WORLD.with(|w| f(&mut w.borrow_mut()))
}

impl World {
    fn cursor(&self) -> (i32, i32) {
        (self.at.0.floor() as i32, self.at.1.floor() as i32)
    }
    /// Like a real desktop, a pointer that would leave every display stops at the
    /// edge of the one it is on.
    fn go(&mut self, x: f64, y: f64) {
        let on = |x: f64, y: f64| {
            let edges = |d: &&(i32, i32, i32, i32)| {
                (f64::from(d.0)..f64::from(d.2)).contains(&x)
                    && (f64::from(d.1)..f64::from(d.3)).contains(&y)
            };
            self.displays.iter().find(edges).copied()
        };
        self.at = if on(x, y).is_some() {
            (x, y)
        } else {
            let (left, top, right, bottom) = on(self.at.0, self.at.1).unwrap();
            (
                x.clamp(left.into(), f64::from(right) - 0.01),
                y.clamp(top.into(), f64::from(bottom) - 0.01),
            )
        };
    }
    fn held(&self) -> Vec<Event> {
        let mut held = vec![];
        for event in &self.sent {
            match *event {
                Event::Key(k, true) => held.push(Event::Key(k, true)),
                Event::Button(b, true) => held.push(Event::Button(b, true)),
                Event::Key(k, false) => held.retain(|h| *h != Event::Key(k, true)),
                Event::Button(b, false) => held.retain(|h| *h != Event::Button(b, true)),
                _ => {}
            }
        }
        held
    }
    fn presses(&self) -> Vec<Event> {
        let moves = |e: &Event| matches!(e, Event::Move(..));
        self.sent.iter().filter(|e| !moves(e)).copied().collect()
    }
}

struct Mock;
impl Device for Mock {
    const NAME: &'static str = "Mock";
    fn exclusive(&self) -> bool {
        world(|w| w.exclusive)
    }
    fn name(&self) -> &'static str {
        if self.exclusive() {
            "Exclusive"
        } else {
            Self::NAME
        }
    }
    fn open() -> Result<Self> {
        world(|w| {
            ensure!(!w.missing, "It is not installed");
            w.opened += 1;
            Ok(Self)
        })
    }
    fn check(&mut self, target: Target) -> Result<()> {
        let refused = world(|w| w.refused == Some(target));
        ensure!(!refused, "Blocked by app policy: permission prompt");
        Ok(())
    }
    fn attached(&mut self) -> Result<()> {
        ensure!(!world(|w| w.detached), "Another session is in front");
        Ok(())
    }
    fn modifiers_down(&mut self) -> Result<bool> {
        let modifier = |e: &Event| matches!(e, Event::Key(0xe0..=0xe7, _));
        Ok(world(|w| w.shift || w.held().iter().any(modifier)))
    }
    fn cursor(&mut self) -> Result<(i32, i32)> {
        Ok(world(|w| w.cursor()))
    }
    fn crossing(&self, from: (i32, i32), to: (i32, i32)) -> Option<[(i32, i32); 2]> {
        (world(|w| w.crossing) && from.0 >= 0 && to.0 < 0).then_some([(0, 500), (to.0, 500)])
    }
    fn same_display(&self, at: (i32, i32), to: (i32, i32)) -> bool {
        !world(|w| w.crossing) || (at.0 < 0) == (to.0 < 0)
    }
    fn jump(&mut self, to: (i32, i32)) -> Result<()> {
        world(|w| {
            if w.jumps {
                w.at = (to.0.into(), to.1.into());
            }
        });
        Ok(())
    }
    fn caps_lock(&mut self) -> Result<bool> {
        Ok(world(|w| w.caps))
    }
    fn strokes(&mut self, text: &[char]) -> Result<Vec<Option<Stroke>>> {
        let latin = world(|w| !w.cyrillic);
        let key = |c: &char| {
            (latin && c.is_ascii_alphabetic()).then(|| Stroke {
                key: c.to_ascii_lowercase() as u8 - b'a' + 4,
                shift: c.is_ascii_uppercase(),
                alt_gr: false,
            })
        };
        Ok(text.iter().map(key).collect())
    }
    fn send(&mut self, event: Event) -> Result<()> {
        world(|w| {
            if let Some(left) = &mut w.fails_after {
                if *left == 0 {
                    w.fails_after = None;
                    bail!("unplugged");
                }
                *left -= 1;
            }
            w.sent.push(event);
            if let Event::Move(x, y) = event {
                w.go(
                    w.at.0 + f64::from(x) * w.speed,
                    w.at.1 + f64::from(y) * w.speed,
                );
            }
            Ok(())
        })
    }
}

/// The normal desktop. It must never be asked for input in this mode.
struct Screen;
impl Driver for Screen {
    fn show_step(&mut self, _agent: &str, _app: &str, text: &str) {
        world(|w| w.steps.push((text.into(), None)));
    }
    fn finish_step(&mut self, ok: bool) {
        world(|w| {
            if let Some((_, end @ None)) = w.steps.last_mut() {
                *end = Some(ok);
            }
        });
    }
    fn call(&mut self, method: &str, _: &V) -> Result<V> {
        let (x, y) = world(|w| w.cursor());
        Ok(match method {
            "getStatus" => {
                json!({"virtualBounds":{"x":-1600,"y":0,"width":3520,"height":1100}})
            }
            "getCursorPosition" => json!({"x":x,"y":y}),
            "getActiveWindow" => world(|w| w.window.clone()),
            "focusWindow" => V::Null,
            "listWindows" => json!({"windows":[world(|w| w.window.clone())]}),
            _ => panic!("fell back to normal input: {method}"),
        })
    }
}

type Mcp = Protocol<DeviceInput<Screen, Mock>>;
fn start(policy: Policy) -> Mcp {
    Protocol::new(DeviceInput::new(Screen), policy).unwrap()
}
fn call(p: &mut Mcp, name: &str, args: V) -> (bool, String) {
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":format!("computer_{name}"),"arguments":args}});
    let result = p.handle(request).unwrap()["result"].take();
    let text = result["content"][0]["text"].as_str().unwrap().into();
    (result["isError"] != true, text)
}
fn ok(p: &mut Mcp, name: &str, args: V) -> V {
    let (ok, text) = call(p, name, args);
    assert!(ok, "{text}");
    serde_json::from_str(&text).unwrap()
}
fn fails(p: &mut Mcp, name: &str, args: V) -> String {
    let (ok, text) = call(p, name, args);
    assert!(!ok, "{text}");
    text
}
const LEFT_CLICK: [Event; 2] = [
    Event::Button(Button::Left, true),
    Event::Button(Button::Left, false),
];

#[test]
fn an_exclusive_device_is_free_between_actions_but_kept_while_holding() {
    world(|w| w.exclusive = true);
    let mut driver = DeviceInput::<Screen, Mock>::new(Screen);
    assert_eq!(driver.input_status().unwrap()["driver"], "Exclusive");
    assert!(driver.input.is_none());
    driver.prepare_input().unwrap();
    driver.call("keyDown", &json!({"key":"ctrl"})).unwrap();
    driver.call("mouseDown", &json!({})).unwrap();
    driver.call("keyUp", &json!({"key":"ctrl"})).unwrap();
    driver.input_status().unwrap();
    assert!(driver.input.is_some());
    driver.call("mouseUp", &json!({})).unwrap();
    assert!(driver.input.is_none());
    assert_eq!(world(|w| w.opened), 2);
    driver.prepare_input().unwrap();
    driver.release_input();
    assert!(driver.input.is_none());
    driver.call("keyDown", &json!({"key":"ctrl"})).unwrap();
    driver
        .call("keyPress", &json!({"key":"invalid"}))
        .unwrap_err();
    assert!(driver.input.is_none());
    assert!(world(|w| w.held().is_empty()));
}

#[test]
fn a_missing_driver_is_reported_and_never_replaced_by_normal_input() {
    world(|w| w.missing = true);
    let mut p = start(Policy::default());
    let status = ok(&mut p, "status", json!({}))["input"].take();
    assert_eq!(
        (&status["mode"], &status["ready"]),
        (&json!("driver"), &json!(false))
    );
    assert!(status["error"].as_str().unwrap().contains("not installed"));
    for (name, args) in [
        ("mouse", json!({"action":"click"})),
        ("keyboard", json!({"action":"type","text":"secret"})),
        (
            "batch",
            json!({"steps":[{"action":"press","key":"a"}],"screenshotAfter":false}),
        ),
    ] {
        let text = fails(&mut p, name, args);
        assert!(text.contains("AI input is not ready"), "{text}");
        assert!(text.contains("input_driver_failed") && !text.contains("secret"));
    }
    // Only input needs the driver.
    ok(&mut p, "windows", json!({"action":"focus","windowId":"5"}));
    // It works as soon as the user has fixed the driver.
    world(|w| w.missing = false);
    ok(&mut p, "mouse", json!({"action":"click"}));
    let status = ok(&mut p, "status", json!({}))["input"].take();
    assert_eq!(
        status,
        json!({"mode":"driver","driver":"Mock","ready":true})
    );
    assert_eq!(world(|w| (w.opened, w.presses())), (1, LEFT_CLICK.to_vec()));
}

#[test]
fn the_activity_widget_still_shows_each_step() {
    let mut p = start(Policy::default());
    ok(&mut p, "mouse", json!({"action":"click"}));
    world(|w| w.fails_after = Some(0));
    fails(&mut p, "keyboard", json!({"action":"press","key":"enter"}));
    let steps = world(|w| w.steps.clone());
    let steps: Vec<_> = steps
        .iter()
        .map(|(text, ok)| (text.as_str(), *ok))
        .collect();
    assert_eq!(steps, [("Click", Some(true)), ("Press Enter", Some(false))]);
}

#[test]
fn reaches_the_target_on_every_display_at_any_pointer_speed() {
    for speed in [0.3, 1.0, 1.7, 3.5] {
        for jumps in [false, true] {
            world(|w| (w.speed, w.jumps, w.at) = (speed, jumps, (1900.0, 20.0)));
            let mut p = start(Policy::default());
            // The first point needs a way around the corner between the displays.
            for (x, y) in [(-1500, 1050), (1919, 1079), (0, 0), (-1, 200)] {
                let args = json!({"action":"click","x":x,"y":y,"coordSpace":"screen"});
                let at = ok(&mut p, "mouse", args)["cursor"].take();
                let off = |k: &str, n: i64| (at[k].as_i64().unwrap() - n).abs();
                let limit = if speed > 1.0 { 2 } else { 0 };
                assert!(
                    off("x", x) <= limit && off("y", y) <= limit,
                    "{speed}: {at}"
                );
            }
        }
    }
}

#[test]
fn one_pixel_off_is_too_far_on_the_wrong_display() {
    for (from, x) in [(0.0, -1), (-1.0, 0)] {
        world(|w| {
            w.at = (from, 500.0);
            w.crossing = true;
            w.speed = 0.0;
        });
        let mut p = start(Policy::default());
        let args = json!({"action":"click","x":x,"y":500,"coordSpace":"screen"});
        let text = fails(&mut p, "mouse", args);
        assert!(text.contains("could not cross"));
        assert!(world(|w| w.presses().is_empty()));
    }
}

#[test]
fn a_drag_checks_the_display_crossing_before_moving() {
    world(|w| {
        w.crossing = true;
        w.refused = Some(Target::Point(0, 500));
    });
    let mut p = start(Policy::default());
    ok(&mut p, "mouse", json!({"action":"down"}));
    let args = json!({"action":"move","x":-300,"y":400,"coordSpace":"screen"});
    assert!(fails(&mut p, "mouse", args).contains("permission prompt"));
    assert_eq!(world(|w| w.cursor()), (100, 100));
    assert_eq!(world(|w| w.presses()), LEFT_CLICK);
}

#[test]
fn clicks_nothing_when_the_pointer_does_not_arrive() {
    world(|w| w.speed = 0.0);
    let mut p = start(Policy::default());
    let args = json!({"action":"click","x":500,"y":500,"coordSpace":"screen"});
    let text = fails(&mut p, "mouse", args);
    assert!(text.contains("could not move the pointer") && text.contains("(100, 100)"));
    assert_eq!(world(|w| w.presses()), []);
}

#[test]
fn drags_with_the_button_held_and_clicks_with_modifiers() {
    let mut p = start(Policy::default());
    ok(
        &mut p,
        "mouse",
        json!({"action":"drag","fromX":10,"fromY":10,"toX":300,"toY":40,"durationMs":10,"steps":4,"coordSpace":"screen"}),
    );
    world(|w| {
        let [down, up] = LEFT_CLICK.map(|e| w.sent.iter().position(|s| *s == e).unwrap());
        assert!(down > 0 && up - down > 3);
        assert_eq!((w.cursor(), up), ((300, 40), w.sent.len() - 1));
        w.sent.clear();
    });
    ok(
        &mut p,
        "mouse",
        json!({"action":"double_click","modifiers":["ctrl","shift"]}),
    );
    let mut expected = vec![Event::Key(0xe0, true), Event::Key(0xe1, true)];
    expected.extend(LEFT_CLICK.repeat(2));
    expected.extend([Event::Key(0xe1, false), Event::Key(0xe0, false)]);
    assert_eq!(world(|w| std::mem::take(&mut w.sent)), expected);
    ok(&mut p, "mouse", json!({"action":"scroll","amount":2}));
    ok(&mut p, "mouse", json!({"action":"scroll","deltaX":-30}));
    assert_eq!(
        world(|w| w.presses()),
        [Event::Scroll(0, 2), Event::Scroll(-1, 0)]
    );
}

#[test]
fn types_through_the_layout_or_not_at_all() {
    let mut p = start(Policy::default());
    ok(
        &mut p,
        "keyboard",
        json!({"action":"type","text":"aB\r\n","pressEnter":true}),
    );
    let tap = |key| [Event::Key(key, true), Event::Key(key, false)];
    let mut expected = tap(4).to_vec();
    expected.extend([Event::Key(SHIFT, true), Event::Key(5, true)]);
    expected.extend([Event::Key(5, false), Event::Key(SHIFT, false)]);
    expected.extend(tap(ENTER).repeat(2));
    assert_eq!(world(|w| std::mem::take(&mut w.sent)), expected);

    let text = fails(
        &mut p,
        "keyboard",
        json!({"action":"type","text":"ab\u{e9}"}),
    );
    assert!(
        text.contains("character 3") && !text.contains('\u{e9}'),
        "{text}"
    );
    world(|w| w.caps = true);
    let text = fails(&mut p, "keyboard", json!({"action":"type","text":"ab"}));
    assert!(text.contains("Caps Lock"));
    fails(&mut p, "keyboard", json!({"action":"press","key":"F13"}));
    assert_eq!(world(|w| w.sent.clone()), []);
    // Shortcuts name keys, so Caps Lock and capitals do not matter.
    ok(&mut p, "keyboard", json!({"action":"press","key":"ctrl+C"}));
    let ctrl = |down| Event::Key(0xe0, down);
    assert_eq!(
        world(|w| w.sent.clone()),
        [
            ctrl(true),
            Event::Key(6, true),
            Event::Key(6, false),
            ctrl(false)
        ]
    );
}

/// Programs find shortcuts by the key's place when the layout has no such letter.
#[test]
fn shortcuts_work_on_layouts_without_latin_letters() {
    let mut p = start(Policy::default());
    world(|w| w.cyrillic = true);
    let ctrl = |down| Event::Key(0xe0, down);
    let v = |down| Event::Key(0x19, down);
    let expected = [ctrl(true), v(true), v(false), ctrl(false)];
    ok(&mut p, "keyboard", json!({"action":"press","key":"ctrl+v"}));
    assert_eq!(world(|w| std::mem::take(&mut w.sent)), expected);
    for step in [
        json!({"action":"down","key":"ctrl"}),
        json!({"action":"press","key":"V"}),
        json!({"action":"up","key":"ctrl"}),
    ] {
        ok(&mut p, "keyboard", step);
    }
    assert_eq!(world(|w| std::mem::take(&mut w.sent)), expected);
    // Without such a modifier these would type another letter.
    for key in ["v", "shift+v"] {
        fails(&mut p, "keyboard", json!({"action":"press","key":key}));
    }
    assert_eq!(world(|w| w.sent.clone()), []);
}

#[test]
fn releases_held_keys_and_buttons_on_errors_and_exit() {
    let mut p = start(Policy::default());
    ok(&mut p, "keyboard", json!({"action":"down","key":"shift"}));
    ok(&mut p, "mouse", json!({"action":"down"}));
    assert_eq!(world(|w| w.held().len()), 2);
    drop(p);
    assert_eq!(world(|w| w.held()), []);

    // Whichever event fails, everything that was pressed is let go again.
    for left in 0..7 {
        world(|w| (w.sent.clear(), w.fails_after = Some(left)));
        let mut p = start(Policy::default());
        ok_or_failed(&mut p, json!({"action":"down","key":"alt"}));
        ok_or_failed(&mut p, json!({"action":"press","key":"ctrl+shift+a"}));
        world(|w| {
            assert_eq!(w.fails_after, None, "event {left} was never sent");
            assert_eq!(w.held().len(), 0, "{left}: {:?}", w.sent);
        });
    }
}
fn ok_or_failed(p: &mut Mcp, args: V) {
    let (ok, text) = call(p, "keyboard", args);
    assert!(ok || text.contains("AI input failed: unplugged"), "{text}");
}

#[test]
fn lets_go_when_the_next_input_is_refused() {
    let mut p = start(Policy::default());
    let down = json!({"action":"down","key":"ctrl"});
    ok(&mut p, "keyboard", down.clone());
    ok(&mut p, "mouse", json!({"action":"down"}));
    // Only failed input counts. The agent may look around while it holds keys.
    fails(
        &mut p,
        "windows",
        json!({"action":"focus","windowId":"none"}),
    );
    assert_eq!(world(|w| w.held().len()), 2);
    world(|w| w.window["processName"] = "KeePassXC".into());
    fails(&mut p, "keyboard", json!({"action":"up","key":"ctrl"}));
    assert_eq!(world(|w| w.held()), []);

    world(|w| w.window["processName"] = "Example".into());
    ok(&mut p, "keyboard", down);
    world(|w| w.detached = true);
    fails(&mut p, "keyboard", json!({"action":"up","key":"ctrl"}));
    assert_eq!(world(|w| w.held()), []);
}

#[test]
fn never_drops_something_on_a_protected_window() {
    let mut p = start(Policy::default());
    world(|w| w.refused = Some(Target::Point(300, 40)));
    let args = json!({"action":"drag","fromX":10,"fromY":10,"toX":300,"toY":40,"durationMs":10,"steps":4,"coordSpace":"screen"});
    assert!(fails(&mut p, "mouse", args).contains("policy_denied"));
    let (at, held) = world(|w| (w.cursor(), w.held()));
    assert!(at.0 > 200 && at.0 < 300, "{at:?}");
    assert_eq!(held, []);
    // Without a button held, the pointer may still pass.
    let args = json!({"action":"move","x":300,"y":40,"coordSpace":"screen"});
    ok(&mut p, "mouse", args);
}

#[test]
fn sends_nothing_while_the_desktop_does_not_listen() {
    let mut p = start(Policy::default());
    ok(&mut p, "mouse", json!({"action":"click"}));
    world(|w| (w.detached = true, w.sent.clear()));
    let status = ok(&mut p, "status", json!({}))["input"].take();
    assert_eq!(status["ready"], false);
    assert!(status["error"].as_str().unwrap().contains("in front"));
    let args = json!({"action":"move","x":500,"y":500,"coordSpace":"screen"});
    let text = fails(&mut p, "mouse", args);
    assert!(text.contains("input_driver_failed"), "{text}");
    assert_eq!(world(|w| w.sent.clone()), []);
    // It is the same device when the user comes back.
    world(|w| w.detached = false);
    ok(&mut p, "mouse", json!({"action":"click"}));
    assert_eq!(world(|w| w.opened), 1);
}

#[test]
fn a_wrong_key_name_is_not_a_driver_problem() {
    let mut p = start(Policy::default());
    let text = fails(&mut p, "keyboard", json!({"action":"press","key":"nokey"}));
    assert!(!text.contains("input_driver_failed"), "{text}");
}

#[test]
fn types_nothing_while_a_modifier_is_down() {
    let mut p = start(Policy::default());
    let args = json!({"action":"type","text":"a"});
    ok(&mut p, "keyboard", json!({"action":"down","key":"shift"}));
    assert!(fails(&mut p, "keyboard", args.clone()).contains("nothing was typed"));
    ok(&mut p, "keyboard", args.clone());
    world(|w| (w.sent.clear(), w.shift = true));
    fails(&mut p, "keyboard", args);
    assert_eq!(world(|w| w.sent.clone()), []);
}

#[test]
fn reconnects_after_a_failure_without_repeating_the_action() {
    let mut p = start(Policy::default());
    world(|w| w.fails_after = Some(0));
    fails(&mut p, "mouse", json!({"action":"click"}));
    assert_eq!(world(|w| w.presses()), [LEFT_CLICK[1]]);
    ok(&mut p, "mouse", json!({"action":"click"}));
    assert_eq!(world(|w| w.opened), 2);
}

#[test]
fn keeps_every_safety_check() {
    let mut p = start(Policy {
        failsafe: true,
        ..Policy::default()
    });
    let actions = [
        ("mouse", json!({"action":"click"})),
        ("mouse", json!({"action":"scroll"})),
        ("keyboard", json!({"action":"type","text":"a"})),
    ];
    world(|w| w.window["processName"] = "KeePassXC".into());
    for (name, args) in actions.clone() {
        assert!(fails(&mut p, name, args).contains("policy_denied"));
    }
    world(|w| {
        w.window["processName"] = "Example".into();
        w.at = (0.0, 0.0);
    });
    for (name, args) in actions.clone() {
        assert!(fails(&mut p, name, args).contains("failsafe"));
    }
    world(|w| w.at = (100.0, 100.0));
    for ((name, args), target) in
        actions
            .into_iter()
            .zip([Target::Pointer, Target::Pointer, Target::Keyboard])
    {
        world(|w| w.refused = Some(target));
        assert!(fails(&mut p, name, args).contains("policy_denied"));
    }
    assert_eq!(world(|w| w.presses()), []);

    let mut p = start(Policy {
        dry: true,
        ..Policy::default()
    });
    world(|w| (w.refused = None, w.opened = 0));
    ok(
        &mut p,
        "mouse",
        json!({"action":"click","x":5,"y":5,"coordSpace":"screen"}),
    );
    ok(&mut p, "keyboard", json!({"action":"type","text":"a"}));
    assert_eq!(world(|w| (w.opened, w.sent.len())), (0, 0));
}

#[test]
fn key_codes_match_the_kernel_table() {
    for (c, key) in [
        ('a', 4),
        ('z', 0x1d),
        ('1', 0x1e),
        ('0', 0x27),
        ('-', 0x2d),
        ('\\', 0x31),
        (';', 0x33),
        ('/', 0x38),
    ] {
        assert_eq!(keys::us(c), Some(key));
    }
    assert_eq!(keys::us('?'), None);
    // From hid_keyboard in the Linux kernel's drivers/hid/hid-input.c.
    for (usage, code) in [
        (0x04, 30),
        (0x1d, 44),
        (0x27, 11),
        (0x31, 43),
        (0x38, 53),
        (0x45, 88),
        (0x4f, 106),
        (0x52, 103),
        (0x58, 96),
        (0x62, 82),
        (0x64, 86),
        (0x65, 127),
        (0xe6, 100),
    ] {
        assert_eq!(keys::code(usage), Some(code), "{usage:#x}");
    }
    assert_eq!(keys::from_code(43), Some(0x31));
    assert_eq!((keys::code(0x66), keys::from_code(0)), (None, None));
    // udev only treats a device as a keyboard if it has all of these.
    let codes: Vec<u16> = keys::codes().collect();
    assert!((1..=31).all(|code| codes.contains(&code)));
    assert_eq!(
        (keys::named("F1"), keys::named("F12")),
        (Some(0x3a), Some(0x45))
    );
}

#[test]
fn reads_x11_layouts() {
    let key = |types, groups, width, syms: &[u32]| KeySyms {
        types: [types; 4],
        group_info: groups,
        width,
        syms: syms.to_vec(),
    };
    // A German keyboard with a Russian second layout, from key code 23 (Tab).
    let mut keys: Vec<KeySyms> = (0..=108 - 23).map(|_| key(0, 0, 0, &[])).collect();
    keys[1] = key(2, 2, 4, &[0x71, 0x51, 0x40, 0x7d9, 0x6ca, 0x6ea, 0, 0]); // q Q @
    keys[2] = key(1, 2, 2, &[0x77, 0x57, 0x6c3, 0x6e3]); // w W
    keys[26] = key(1, 1, 2, &[0xfe52, 0xb0]); // Dead circumflex, degree
    keys[108 - 23] = key(0, 1, 1, &[0xfe03]); // AltGr
    let mut map = Keymap {
        first: 23,
        keys,
        types: vec![
            KeyType(vec![]),
            KeyType(vec![(1, 1)]),
            KeyType(vec![(1, 1), (0x80, 2), (0x81, 3)]),
        ],
        group: 0,
    };
    let stroke = |key, shift, alt_gr| Some(Stroke { key, shift, alt_gr });
    assert_eq!(map.stroke('q'), stroke(0x14, false, false));
    assert_eq!(map.stroke('W'), stroke(0x1a, true, false));
    assert_eq!(map.stroke('@'), stroke(0x14, false, true));
    assert_eq!(map.stroke('\u{b0}'), stroke(0x35, true, false));
    for missing in ['^', 'z', '\u{439}'] {
        assert_eq!(map.stroke(missing), None);
    }
    map.group = 1;
    assert_eq!(map.stroke('\u{439}'), stroke(0x14, false, false));
    assert_eq!(map.stroke('q'), None);
    // Without an AltGr key its characters cannot be typed.
    (map.group, map.keys[108 - 23].syms[0]) = (0, 0xffea);
    assert_eq!(map.stroke('@'), None);
}
