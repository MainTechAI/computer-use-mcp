//! The activity widget: a small card in the corner of the main display that
//! lists the agent's latest steps. It ignores clicks, never takes focus and is
//! missing from the agent's own screenshots.
use super::*;
use capture::MemoryBitmap;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// Agents often think for a few seconds between two steps.
const LINGER: Duration = Duration::from_secs(10);
const ROWS: usize = 4;

// Logical pixels.
const WIDTH: f64 = 360.0;
const PADDING: f64 = 14.0;
const LINE: f64 = 22.0;
const MARK: f64 = 20.0;
const APP: f64 = 96.0;
const MARGIN: f64 = 16.0;
const GAP: f64 = 8.0;
const RADIUS: f64 = 12.0;
const FONT: f64 = 13.0;

type Color = [u8; 3];
const CARD: Color = [0x1c, 0x1f, 0x22];
const BORDER: Color = [0x41, 0x46, 0x4c];
const BRIGHT: Color = [0xf4, 0xf5, 0xf6];
const DIM: Color = [0xa4, 0xab, 0xb3];
/// The yellow of the agent's cursor.
const RUNNING: Color = [0xff, 0xc9, 0x40];
const DONE: Color = [0x5f, 0xd0, 0x8a];
const FAILED: Color = [0xff, 0x7b, 0x72];

enum Command {
    Show {
        agent: String,
        app: String,
        text: String,
    },
    Finish(bool),
    Conceal(Sender<()>),
    Reveal,
}

/// Owned by one session. Dropping it removes the widget and ends its thread.
pub struct ActivityWidget(Sender<Command>);

impl ActivityWidget {
    pub fn start() -> Self {
        use_physical_pixels();
        let (commands, receiver) = channel();
        // Without a thread there is no widget, but the server has to go on.
        let _ = std::thread::Builder::new().spawn(move || run(&receiver));
        Self(commands)
    }

    pub fn show(&self, agent: &str, app: &str, text: &str) {
        let _ = self.0.send(Command::Show {
            agent: agent.into(),
            app: app.into(),
            text: text.into(),
        });
    }

    pub fn finish(&self, ok: bool) {
        let _ = self.0.send(Command::Finish(ok));
    }

    /// Captures of the desktop miss the widget until the result is dropped.
    /// The user keeps seeing it.
    pub fn keep_out_of_captures(&self) -> impl Drop + use<> {
        struct Concealed(Sender<Command>);
        impl Drop for Concealed {
            fn drop(&mut self) {
                let _ = self.0.send(Command::Reveal);
            }
        }
        let (done, wait) = channel();
        if self.0.send(Command::Conceal(done)).is_ok() {
            // Returns at once if the thread is gone. A stuck decoration must not
            // block the agent for good, and it only shows the agent's own steps.
            let _ = wait.recv_timeout(Duration::from_secs(3));
        }
        Concealed(self.0.clone())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Running,
    Done,
    Failed,
}

struct Step {
    app: String,
    text: String,
    count: u32,
    state: State,
}

#[derive(Default)]
struct Log {
    agent: String,
    steps: VecDeque<Step>,
}

impl Log {
    fn start(&mut self, agent: String, app: String, text: String) {
        self.finish(true);
        self.agent = agent;
        match self.steps.back_mut() {
            Some(s) if s.state == State::Done && s.app == app && s.text == text => {
                s.count += 1;
                s.state = State::Running;
            }
            _ => self.steps.push_back(Step {
                app,
                text,
                count: 1,
                state: State::Running,
            }),
        }
        if self.steps.len() > ROWS {
            self.steps.pop_front();
        }
    }

    fn running(&self) -> bool {
        self.steps.back().is_some_and(|s| s.state == State::Running)
    }

    /// False if no step was running.
    fn finish(&mut self, ok: bool) -> bool {
        let running = self.running();
        if running && let Some(s) = self.steps.back_mut() {
            s.state = if ok { State::Done } else { State::Failed };
        }
        running
    }
}

fn run(commands: &Receiver<Command>) {
    let mut log = Log::default();
    let mut ended = Instant::now();
    // The window exists only while it is visible, like the agent's cursor.
    let mut card: Option<Card> = None;
    loop {
        let next = match &card {
            Some(_) => commands.recv_timeout(Duration::from_millis(60)),
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match next {
            Ok(Command::Show { agent, app, text }) => {
                log.start(agent, app, text);
                card = card.or_else(Card::new);
                if card.as_ref().is_some_and(|c| c.draw(&log).is_err()) {
                    card = None;
                }
            }
            Ok(Command::Finish(ok)) => {
                if log.finish(ok) {
                    ended = Instant::now();
                    if card.as_ref().is_some_and(|c| c.draw(&log).is_err()) {
                        card = None;
                    }
                }
            }
            Ok(Command::Conceal(done)) => {
                if let Some(c) = &card {
                    c.conceal();
                }
                let _ = done.send(());
            }
            Ok(Command::Reveal) => {
                if let Some(c) = &card {
                    c.reveal();
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        overlay::pump();
        if card.is_some() && !log.running() && ended.elapsed() > LINGER {
            card = None;
            log.steps.clear();
        }
    }
}

struct Card {
    overlay: HWND,
    slot: Slot,
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.overlay) };
    }
}

/// The usable part of the main display and its scale.
fn main_display() -> Option<(RECT, f64)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut x, mut y) = (96, 96);
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (GetMonitorInfoW(monitor, &mut info) != 0).then_some((info.rcWork, f64::from(x) / 96.0))
    }
}

fn height(rows: usize) -> f64 {
    PADDING * 2.0 + LINE * (rows + 1) as f64
}

/// The bottom edge of a slot. Each has room for a full card.
fn slot_bottom(slot: i32, work: &RECT, scale: f64) -> i32 {
    let above = MARGIN + f64::from(slot) * (height(ROWS) + GAP);
    work.bottom - (above * scale).round() as i32
}

/// A place in the stack that several sessions build from the bottom up. The
/// named mutex exists in one process at a time and goes away with it.
struct Slot {
    index: i32,
    mutex: HANDLE,
}

impl Drop for Slot {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.mutex) };
    }
}

impl Slot {
    fn claim(index: i32) -> Option<Self> {
        let name = format!("Local\\desktop-control-activity-{index}\0");
        let name: Vec<u16> = name.encode_utf16().collect();
        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            let slot = (!mutex.is_null()).then_some(Self { index, mutex });
            slot.filter(|_| !taken)
        }
    }

    /// The lowest free slot. None if the display is full.
    fn free(work: &RECT, scale: f64) -> Option<Self> {
        let full = (height(ROWS) * scale).ceil() as i32;
        (0..)
            .take_while(|i| slot_bottom(*i, work, scale) - full >= work.top)
            .find_map(Self::claim)
    }
}

impl Card {
    fn new() -> Option<Self> {
        let (work, scale) = main_display()?;
        let slot = Slot::free(&work, scale)?;
        let overlay = overlay::create(POINT::default());
        (!overlay.is_null()).then_some(Self { overlay, slot })
    }

    fn draw(&self, log: &Log) -> Result<()> {
        let (work, scale) = main_display().context("No main display")?;
        let picture = render(log, scale)?;
        overlay::paint(self.overlay, picture.width, picture.height, &picture.pixels)?;
        let right = work.right - (MARGIN * scale).round() as i32;
        let bottom = slot_bottom(self.slot.index, &work, scale);
        unsafe {
            SetWindowPos(
                self.overlay,
                HWND_TOPMOST,
                right - picture.width as i32,
                bottom - picture.height as i32,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            )
        };
        Ok(())
    }

    fn conceal(&self) {
        unsafe {
            let mut affinity = WDA_NONE;
            SetWindowDisplayAffinity(self.overlay, WDA_EXCLUDEFROMCAPTURE);
            GetWindowDisplayAffinity(self.overlay, &mut affinity);
            if affinity != WDA_EXCLUDEFROMCAPTURE {
                // Before Windows 10 2004 it has to disappear for the user too.
                SetWindowDisplayAffinity(self.overlay, WDA_NONE);
                ShowWindow(self.overlay, SW_HIDE);
            }
            DwmFlush();
        }
    }

    fn reveal(&self) {
        unsafe {
            SetWindowDisplayAffinity(self.overlay, WDA_NONE);
            ShowWindow(self.overlay, SW_SHOWNOACTIVATE);
        }
    }
}

struct Picture {
    width: usize,
    height: usize,
    scale: f64,
    /// Premultiplied BGRA, as layered windows expect.
    pixels: Vec<u8>,
    /// GDI ignores alpha, so it writes white on black here first.
    ink: MemoryBitmap,
    ink_bits: *mut u8,
}

/// Logical pixels from the left, top, right and bottom of the card's corner.
struct Area(f64, f64, f64, f64);

impl Picture {
    fn new(width: f64, height: f64, scale: f64) -> Result<Self> {
        let size = |n: f64| (n * scale).round() as usize;
        let (width, height) = (size(width), size(height));
        let (ink, ink_bits) =
            unsafe { MemoryBitmap::alloc(null_mut(), width as i32, height as i32)? };
        unsafe { ink_bits.write_bytes(0, width * height * 4) };
        Ok(Self {
            width,
            height,
            scale,
            pixels: vec![0; width * height * 4],
            ink,
            ink_bits,
        })
    }

    fn blend(&mut self, at: usize, [r, g, b]: Color, cover: f64) {
        for (channel, value) in [b, g, r, 255].into_iter().enumerate() {
            let p = &mut self.pixels[at + channel];
            *p = (f64::from(value) * cover + f64::from(*p) * (1.0 - cover)).round() as u8;
        }
    }

    /// A rounded rectangle over the whole picture, inset by some pixels.
    fn card(&mut self, inset: f64, color: Color) {
        let radius = RADIUS * self.scale - inset;
        let half = |n: usize| n as f64 / 2.0;
        let (w, h) = (half(self.width), half(self.height));
        for y in 0..self.height {
            for x in 0..self.width {
                let edge =
                    |n: usize, half: f64| (n as f64 + 0.5 - half).abs() - (half - inset - radius);
                let (dx, dy) = (edge(x, w), edge(y, h));
                let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
                let cover = (0.5 - outside).clamp(0.0, 1.0);
                self.blend((y * self.width + x) * 4, color, cover);
            }
        }
    }

    fn text(&mut self, text: &str, area: Area, bold: bool, right: bool, color: Color) {
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let mut rect = RECT {
            left: px(area.0),
            top: px(area.1),
            right: px(area.2).min(self.width as i32),
            bottom: px(area.3).min(self.height as i32),
        };
        let text: Vec<u16> = text.encode_utf16().collect();
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let align = if right { DT_RIGHT } else { DT_LEFT };
        let ink = unsafe {
            let font = CreateFontW(
                -px(FONT),
                0,
                0,
                0,
                if bold { FW_SEMIBOLD } else { FW_NORMAL } as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                ANTIALIASED_QUALITY.into(),
                0,
                face.as_ptr(),
            );
            let dc = self.ink.dc;
            let old = SelectObject(dc, font);
            SetTextColor(dc, 0x00ff_ffff);
            SetBkMode(dc, TRANSPARENT as i32);
            DrawTextW(
                dc,
                text.as_ptr(),
                text.len() as i32,
                &mut rect,
                align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, old);
            DeleteObject(font);
            GdiFlush();
            // GDI is done with the bitmap, which is as large as the picture.
            std::slice::from_raw_parts_mut(self.ink_bits, self.pixels.len())
        };
        for y in rect.top as usize..rect.bottom as usize {
            for x in rect.left as usize..rect.right as usize {
                let at = (y * self.width + x) * 4;
                if ink[at + 1] > 0 {
                    self.blend(at, color, f64::from(ink[at + 1]) / 255.0);
                }
            }
        }
        ink.fill(0);
    }
}

fn render(log: &Log, scale: f64) -> Result<Picture> {
    let mut picture = Picture::new(WIDTH, height(log.steps.len()), scale)?;
    picture.card(0.0, BORDER);
    picture.card(scale.round(), CARD);
    let (left, right) = (PADDING + MARK, WIDTH - PADDING);
    let line = |i: usize| {
        let top = PADDING + LINE * i as f64;
        (top, top + LINE)
    };
    let (top, bottom) = line(0);
    let title = Area(PADDING, top, right, bottom);
    picture.text(&log.agent, title, true, false, BRIGHT);
    for (i, step) in log.steps.iter().enumerate() {
        let (top, bottom) = line(i + 1);
        let (mark, color) = match step.state {
            State::Running => ("●", RUNNING),
            State::Done => ("✓", DONE),
            State::Failed => ("✕", FAILED),
        };
        picture.text(mark, Area(PADDING, top, left, bottom), false, false, color);
        let latest = i + 1 == log.steps.len();
        let text = match step.count {
            1 => step.text.clone(),
            n => format!("{} ×{n}", step.text),
        };
        let end = if step.app.is_empty() {
            right
        } else {
            let app = Area(right - APP, top, right, bottom);
            picture.text(&step.app, app, false, true, DIM);
            right - APP - GAP
        };
        let color = if latest { BRIGHT } else { DIM };
        picture.text(&text, Area(left, top, end, bottom), false, false, color);
    }
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(log: &mut Log, text: &str) {
        log.start("Agent".into(), "app".into(), text.into());
    }

    #[test]
    fn keeps_the_latest_steps_and_counts_repeats() {
        let mut log = Log::default();
        assert!(!log.finish(false));
        for text in ["a", "b", "b", "c", "d", "e"] {
            step(&mut log, text);
        }
        assert!(log.finish(false));
        // A request without a step of its own must not change an older one.
        assert!(!log.finish(true));
        let found: Vec<_> = log.steps.iter().map(|s| (&*s.text, s.count)).collect();
        assert_eq!(found, [("b", 2), ("c", 1), ("d", 1), ("e", 1)]);
        assert!(log.steps[3].state == State::Failed);
        assert!(log.steps[2].state == State::Done);
        // A retry of a failed step stays visible as a step of its own.
        step(&mut log, "e");
        assert_eq!(log.steps[3].count, 1);
    }

    #[test]
    fn a_slot_belongs_to_one_card() {
        // Far above any slot that a running server could use.
        let slot = Slot::claim(9000).unwrap();
        assert!(Slot::claim(9000).is_none());
        drop(slot);
        assert!(Slot::claim(9000).is_some());
    }

    #[test]
    fn draws_a_card_with_text_at_every_scale() {
        let mut log = Log::default();
        step(&mut log, "Press “Save”");
        for scale in [1.0, 1.25, 1.75, 3.0] {
            let p = render(&log, scale).unwrap();
            assert_eq!(p.width, (WIDTH * scale).round() as usize);
            let pixel = |x: usize, y: usize| &p.pixels[(y * p.width + x) * 4..][..4];
            assert_eq!(pixel(0, 0), [0; 4]);
            let [r, g, b] = CARD;
            assert_eq!(pixel(p.width / 2, p.height - 4), [b, g, r, 255]);
            let yellow = p.pixels.as_chunks::<4>().0;
            let [r, g, b] = RUNNING;
            assert!(yellow.contains(&[b, g, r, 255]));
        }
    }
}
