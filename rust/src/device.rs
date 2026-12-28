//! Optional input through a virtual keyboard and mouse at driver level, for
//! software that ignores the normal input API of the operating system.
//! Only the user can turn it on, with `COMPUTER_USE_INPUT=driver`. If the driver
//! is missing or fails, input fails too. It never falls back to the normal API.
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod keymap;
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
mod keys;
#[cfg(test)]
mod tests;
#[cfg(not(any(windows, target_os = "linux")))]
mod unsupported;

#[cfg(windows)]
#[path = "device/windows.rs"]
pub mod native;
#[cfg(target_os = "linux")]
#[path = "device/uinput.rs"]
pub mod native;
#[cfg(not(any(windows, target_os = "linux")))]
use unsupported as native;

use crate::driver::Driver;
use anyhow::{Context, Result, bail, ensure};
use keys::{ALT_GR, ENTER, Key, SHIFT, TAB};
pub use native::Virtual;
use serde_json::{Value as V, json};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// One change on the virtual keyboard or mouse. Positive is right and down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Key(Key, bool),
    Button(Button, bool),
    Move(i32, i32),
    Scroll(i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The window under the pointer.
    Pointer,
    /// The window at a point the pointer is about to reach.
    Point(i32, i32),
    Keyboard,
}

/// The key and modifiers that produce a character in the active layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub key: Key,
    pub shift: bool,
    pub alt_gr: bool,
}
impl From<Key> for Stroke {
    fn from(key: Key) -> Self {
        Self {
            key,
            shift: false,
            alt_gr: false,
        }
    }
}

pub trait Device: Sized {
    const NAME: &'static str;
    fn open() -> Result<Self>;
    fn name(&self) -> &'static str {
        Self::NAME
    }
    /// Leave an exclusive device available to other clients between actions.
    fn exclusive(&self) -> bool {
        false
    }
    /// A driver reaches places the normal input API is kept out of, such as a
    /// permission prompt. Refuse those before anything is pressed.
    fn check(&mut self, target: Target) -> Result<()>;
    /// Whether the user's desktop still receives what the device sends.
    fn attached(&mut self) -> Result<()> {
        Ok(())
    }
    /// Whether anyone holds Shift, Ctrl, Alt or Meta, the user included.
    fn modifiers_down(&mut self) -> Result<bool>;
    fn cursor(&mut self) -> Result<(i32, i32)>;
    /// Two points on either side of a display boundary, when needed.
    fn crossing(&self, _from: (i32, i32), _to: (i32, i32)) -> Option<[(i32, i32); 2]> {
        None
    }
    /// Never accept a near miss on another display.
    fn same_display(&self, _at: (i32, i32), _to: (i32, i32)) -> bool {
        true
    }
    /// Move straight to a point if the device can. The caller checks the result.
    fn jump(&mut self, _to: (i32, i32)) -> Result<()> {
        Ok(())
    }
    fn caps_lock(&mut self) -> Result<bool>;
    /// How to type each character, ignoring Caps Lock.
    fn strokes(&mut self, text: &[char]) -> Result<Vec<Option<Stroke>>>;
    fn send(&mut self, event: Event) -> Result<()>;
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Sends input methods to the virtual device and everything else to the desktop.
pub struct DeviceInput<D, U: Device> {
    desktop: D,
    input: Option<Input<U>>,
}

impl<D, U: Device> DeviceInput<D, U> {
    pub fn new(desktop: D) -> Self {
        Self {
            desktop,
            input: None,
        }
    }

    fn input(&mut self) -> Result<&mut Input<U>> {
        // Tool errors show only the outer message, so put the reason there.
        let not_ready =
            |e: anyhow::Error| anyhow::anyhow!("AI input is not ready: {e:#}. No input was sent");
        if let Some(input) = &mut self.input {
            input.device.attached().map_err(not_ready)?;
        } else {
            let device = U::open().map_err(not_ready)?;
            self.input = Some(Input {
                device,
                held: vec![],
                broken: false,
            });
        }
        Ok(self.input.as_mut().unwrap())
    }

    fn close_if_idle(&mut self) {
        if self.input.as_ref().is_some_and(|input| {
            input.broken || (input.held.is_empty() && input.device.exclusive())
        }) {
            self.input = None;
        }
    }
}

impl<D: Driver, U: Device> Driver for DeviceInput<D, U> {
    fn prepare(&mut self) -> Result<()> {
        self.desktop.prepare()
    }
    fn prepare_input(&mut self) -> Result<()> {
        self.desktop.prepare_input()?;
        self.input().map(|_| ())
    }
    fn input_status(&mut self) -> Option<V> {
        let mut state = json!({"mode":"driver","driver":U::NAME,"ready":true});
        match self.input() {
            Ok(input) => state["driver"] = input.device.name().into(),
            Err(error) => {
                state["ready"] = false.into();
                state["error"] = error.to_string().into();
            }
        }
        self.close_if_idle();
        Some(state)
    }
    fn release_input(&mut self) {
        if let Some(input) = &mut self.input {
            input.release_all();
            self.close_if_idle();
        }
    }
    fn point_at(&mut self, params: &V) {
        self.desktop.point_at(params);
    }
    fn mark_pointer(&mut self) {
        self.desktop.mark_pointer();
    }
    fn show_step(&mut self, agent: &str, app: &str, text: &str) {
        self.desktop.show_step(agent, app, text);
    }
    fn finish_step(&mut self, ok: bool) {
        self.desktop.finish_step(ok);
    }
    fn call(&mut self, method: &str, params: &V) -> Result<V> {
        match method {
            "mouseMove" | "mouseClick" | "mouseDown" | "mouseUp" | "mouseDrag" | "mouseScroll"
            | "typeText" | "keyPress" | "keyDown" | "keyUp" | "keyHold" => {
                let result = self.input()?.call(method, params);
                self.close_if_idle();
                result
            }
            _ => self.desktop.call(method, params),
        }
    }
}

struct Input<U: Device> {
    device: U,
    /// Presses in order, so they can be released if anything goes wrong.
    held: Vec<Event>,
    broken: bool,
}

impl<U: Device> Drop for Input<U> {
    fn drop(&mut self) {
        self.release_all();
    }
}

impl<U: Device> Input<U> {
    fn call(&mut self, method: &str, p: &V) -> Result<V> {
        let result = self.run(method, p);
        if result.is_err() {
            self.release_all();
        }
        result
    }

    fn release_all(&mut self) {
        while let Some(event) = self.held.pop() {
            self.broken |= self.device.send(event).is_err();
        }
    }

    fn send(&mut self, event: Event) -> Result<()> {
        let sent = self.device.send(event);
        self.broken |= sent.is_err();
        sent.context("AI input failed")
            .map_err(|e| anyhow::anyhow!("{e:#}. Check what happened before trying again"))
    }

    fn press(&mut self, event: Event) -> Result<()> {
        let (target, release) = match event {
            Event::Key(key, _) => (Target::Keyboard, Event::Key(key, false)),
            Event::Button(button, _) => (Target::Pointer, Event::Button(button, false)),
            Event::Move(..) | Event::Scroll(..) => unreachable!("not something to hold"),
        };
        self.device.check(target)?;
        // Before sending: a report that fails halfway may still have arrived.
        self.held.push(release);
        self.send(event)
    }

    fn release(&mut self, event: Event) -> Result<()> {
        self.send(event)?;
        self.held.retain(|held| *held != event);
        Ok(())
    }

    fn run(&mut self, method: &str, p: &V) -> Result<V> {
        let number = |k: &str| p[k].as_u64();
        match method {
            "mouseMove" => {
                let to = point(p, "x", "y")?;
                if p["smooth"] == true {
                    let ms = number("durationMs").unwrap_or(150);
                    let from = self.device.cursor()?;
                    self.glide(from, to, (ms / 10).clamp(5, 60), ms)?;
                } else {
                    self.move_to(to)?;
                }
            }
            "mouseClick" => {
                self.position(p)?;
                let modifiers = modifiers(p)?;
                for key in &modifiers {
                    self.press(Event::Key(*key, true))?;
                    pause(15);
                }
                let count = number("clickCount").unwrap_or(1).clamp(1, 5);
                for i in 0..count {
                    self.press(Event::Button(button(p), true))?;
                    pause(number("holdMs").unwrap_or(0).max(15));
                    self.release(Event::Button(button(p), false))?;
                    if i + 1 < count {
                        pause(45);
                    }
                }
                for key in modifiers.iter().rev() {
                    pause(15);
                    self.release(Event::Key(*key, false))?;
                }
            }
            "mouseDown" => {
                self.position(p)?;
                self.press(Event::Button(button(p), true))?;
            }
            "mouseUp" => {
                self.position(p)?;
                self.release(Event::Button(button(p), false))?;
            }
            "mouseDrag" => {
                let (from, to) = (point(p, "fromX", "fromY")?, point(p, "toX", "toY")?);
                self.move_to(from)?;
                pause(25);
                self.press(Event::Button(button(p), true))?;
                pause(35);
                let steps = number("steps").unwrap_or(20).clamp(4, 100);
                self.glide(from, to, steps, number("durationMs").unwrap_or(250))?;
                pause(35);
                self.release(Event::Button(button(p), false))?;
            }
            "mouseScroll" => {
                self.position(p)?;
                let (dx, dy) = (notches(&p["deltaX"]), notches(&p["deltaY"]));
                self.device.check(Target::Pointer)?;
                self.send(Event::Scroll(dx, dy))?;
            }
            "typeText" => {
                self.type_text(
                    p["text"].as_str().context("Missing text")?,
                    number("delayMs").unwrap_or(0),
                )?;
                if p["pressEnter"] == true {
                    pause(15);
                    self.tap(ENTER.into())?;
                }
                return Ok(V::Null);
            }
            _ => {
                self.keyboard(method, p)?;
                return Ok(V::Null);
            }
        }
        let (x, y) = self.device.cursor()?;
        Ok(json!({"x":x,"y":y}))
    }

    fn keyboard(&mut self, method: &str, p: &V) -> Result<()> {
        let modifiers = modifiers(p)?;
        let stroke = self.key(p["key"].as_str().context("Missing key")?, &modifiers)?;
        let key = stroke.key;
        match method {
            "keyDown" => self.press(Event::Key(key, true)),
            "keyUp" => self.release(Event::Key(key, false)),
            "keyHold" => {
                self.press(Event::Key(key, true))?;
                pause(p["durationMs"].as_u64().unwrap_or(300).clamp(10, 10_000));
                self.release(Event::Key(key, false))
            }
            "keyPress" => {
                let mut held = modifiers;
                for (needed, modifier) in [(stroke.shift, SHIFT), (stroke.alt_gr, ALT_GR)] {
                    if needed && !held.contains(&modifier) {
                        held.push(modifier);
                    }
                }
                for modifier in &held {
                    self.press(Event::Key(*modifier, true))?;
                    pause(12);
                }
                let repeat = p["repeat"].as_u64().unwrap_or(1).clamp(1, 100);
                for i in 0..repeat {
                    self.press(Event::Key(key, true))?;
                    pause(12);
                    self.release(Event::Key(key, false))?;
                    if i + 1 < repeat {
                        pause(p["delayMs"].as_u64().unwrap_or(25).max(15));
                    }
                }
                for modifier in held.iter().rev() {
                    pause(12);
                    self.release(Event::Key(*modifier, false))?;
                }
                Ok(())
            }
            _ => bail!("Unsupported platform operation"),
        }
    }

    fn key(&mut self, name: &str, modifiers: &[Key]) -> Result<Stroke> {
        if let Some(key) = keys::named(name) {
            return Ok(key.into());
        }
        let mut chars = name.chars();
        let stroke = match (chars.next(), chars.next()) {
            // Like the normal mode, "ctrl+C" means the C key without Shift.
            (Some(c), None) => {
                let c = c.to_ascii_lowercase();
                let shortcut = |key: Key| keys::SHORTCUT.contains(&key);
                let shortcut = modifiers.iter().any(|key| shortcut(*key))
                    || self
                        .held
                        .iter()
                        .any(|event| matches!(event, Event::Key(key, _) if shortcut(*key)));
                // A Cyrillic or Greek layout has no C, but Ctrl and that key still copy.
                let by_place = || keys::us(c).filter(|_| shortcut).map(Stroke::from);
                self.device.strokes(&[c])?[0].or_else(by_place)
            }
            _ => None,
        };
        stroke.with_context(|| format!("The virtual keyboard has no key {name:?}"))
    }

    fn tap(&mut self, stroke: Stroke) -> Result<()> {
        let modifiers = [(stroke.shift, SHIFT), (stroke.alt_gr, ALT_GR)];
        let modifiers = modifiers
            .iter()
            .filter(|(used, _)| *used)
            .map(|(_, key)| *key);
        for key in modifiers.clone().chain([stroke.key]) {
            self.press(Event::Key(key, true))?;
            pause(1);
        }
        for key in [stroke.key].into_iter().chain(modifiers.rev()) {
            self.release(Event::Key(key, false))?;
            pause(1);
        }
        Ok(())
    }

    /// A keyboard has keys, not characters. Check all the text first, so that
    /// nothing is typed if part of it is impossible.
    fn type_text(&mut self, text: &str, delay: u64) -> Result<()> {
        // A shortcut from just before may take a moment to be over.
        let deadline = Instant::now() + Duration::from_millis(300);
        while self.device.modifiers_down()? {
            ensure!(
                Instant::now() < deadline,
                "Shift, Ctrl, Alt or Meta is held down, so nothing was typed. Keys the agent held are released now. If it still fails, the user is holding one or has Sticky Keys on"
            );
            pause(10);
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let chars: Vec<char> = text.chars().collect();
        let mut strokes = self.device.strokes(&chars)?;
        for (c, stroke) in chars.iter().zip(&mut strokes) {
            match c {
                '\n' => *stroke = Some(ENTER.into()),
                '\t' => *stroke = Some(TAB.into()),
                _ => {}
            }
        }
        if let Some(i) = strokes.iter().position(Option::is_none) {
            bail!(
                "The active keyboard layout cannot type character {} of this text, so nothing was typed. Set the text with computer_clipboard and paste it instead",
                i + 1
            );
        }
        ensure!(
            !chars.iter().any(|c| c.is_alphabetic()) || !self.device.caps_lock()?,
            "Caps Lock is on, so nothing was typed. Press CapsLock first"
        );
        for stroke in strokes.into_iter().flatten() {
            self.tap(stroke)?;
            pause(delay);
        }
        Ok(())
    }

    fn position(&mut self, p: &V) -> Result<()> {
        if p["x"].is_i64() && p["y"].is_i64() {
            self.move_to(point(p, "x", "y")?)?;
            pause(15);
        }
        Ok(())
    }

    fn glide(&mut self, from: (i32, i32), to: (i32, i32), steps: u64, ms: u64) -> Result<()> {
        for i in 1..=steps {
            let at =
                |a: i32, b: i32| a + (f64::from(b - a) * i as f64 / steps as f64).round() as i32;
            self.move_to((at(from.0, to.0), at(from.1, to.1)))?;
            pause(ms / steps);
        }
        Ok(())
    }

    fn move_to(&mut self, to: (i32, i32)) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut at = self.device.cursor()?;
        if at == to {
            return Ok(());
        }
        // Dropping something is input too, so stay out of protected windows.
        let dragging = self.held.iter().any(|e| matches!(e, Event::Button(..)));
        if dragging {
            self.device.check(Target::Point(to.0, to.1))?;
        }
        let mut crossing = self.device.crossing(at, to);
        // Acceleration can carry the pointer back over the boundary. Allow
        // one crossing, including when both points started on the same display.
        loop {
            if let Some(points) = crossing {
                for point in points {
                    if dragging {
                        self.device.check(Target::Point(point.0, point.1))?;
                    }
                    at = self.move_segment(at, point, deadline)?;
                }
                if dragging {
                    self.device.check(Target::Point(to.0, to.1))?;
                }
            }
            at = self.move_segment(at, to, deadline)?;
            if at == to || self.device.same_display(at, to) {
                return Ok(());
            }
            let retry = self.device.crossing(at, to);
            ensure!(
                crossing.is_none() && retry.is_some(),
                "AI input could not cross to the target display. Nothing was pressed there"
            );
            crossing = retry;
        }
    }

    /// Windows and X11 scale relative reports by the user's pointer speed.
    /// Check the real cursor before sending a click.
    fn move_segment(
        &mut self,
        mut at: (i32, i32),
        to: (i32, i32),
        deadline: Instant,
    ) -> Result<(i32, i32)> {
        const CLOSE: i32 = 2; // A fast pointer speed can step over single pixels.
        const PATIENCE: u32 = 8;
        if at == to {
            return Ok(at);
        }
        let jumped = self.device.jump(to);
        self.broken |= jumped.is_err();
        jumped?;
        at = self.settled(at)?;
        let (mut speed, mut best, mut stuck) = (1.0f64, i32::MAX, 0);
        while at != to {
            let (dx, dy) = (to.0 - at.0, to.1 - at.1);
            let off = dx.abs().max(dy.abs());
            if off < best {
                (best, stuck) = (off, 0);
            } else {
                stuck += 1;
            }
            if stuck >= PATIENCE && (off <= CLOSE || self.device.crossing(at, to).is_some()) {
                break;
            }
            ensure!(
                stuck < 5 * PATIENCE && Instant::now() < deadline,
                "AI input could not move the pointer to the target. It stopped at ({}, {}) and nothing was pressed there. Another app may be holding the pointer, or the driver is not working",
                at.0,
                at.1
            );
            let step = |d: i32| match (f64::from(d) / speed).clamp(-100.0, 100.0) {
                s if s.abs() < 1.0 => d.signum(),
                s => s as i32,
            };
            let sent = (step(dx), step(dy));
            self.device.attached()?;
            self.send(Event::Move(sent.0, sent.1))?;
            let before = at;
            at = self.settled(before)?;
            let length = |x: i32, y: i32| f64::from(x).hypot(f64::from(y));
            let moved = length(at.0 - before.0, at.1 - before.1);
            if moved > 0.0 {
                speed = (moved / length(sent.0, sent.1)).clamp(0.25, 8.0);
            }
        }
        Ok(at)
    }

    /// Wait briefly for a report to reach the pointer.
    fn settled(&mut self, before: (i32, i32)) -> Result<(i32, i32)> {
        let deadline = Instant::now() + Duration::from_millis(12);
        loop {
            let at = self.device.cursor()?;
            if at != before || Instant::now() >= deadline {
                return Ok(at);
            }
            pause(1);
        }
    }
}

fn point(p: &V, x: &str, y: &str) -> Result<(i32, i32)> {
    let axis = |k: &str| -> Result<i32> {
        let n = p[k].as_i64().with_context(|| format!("Missing {k}"))?;
        Ok(i32::try_from(n)?)
    };
    Ok((axis(x)?, axis(y)?))
}

fn button(p: &V) -> Button {
    match p["button"].as_str() {
        Some("right") => Button::Right,
        Some("middle") => Button::Middle,
        _ => Button::Left,
    }
}

fn modifiers(p: &V) -> Result<Vec<Key>> {
    let names = p["modifiers"].as_array().into_iter().flatten();
    names
        .filter_map(V::as_str)
        .map(|name| keys::named(name).context("Unknown key modifier"))
        .collect()
}

/// A wheel turns in whole notches of 120.
fn notches(delta: &V) -> i32 {
    let delta = delta.as_i64().unwrap_or(0).clamp(-120_000, 120_000) as i32;
    delta.signum() * ((delta.abs() + 60) / 120).max(1)
}
