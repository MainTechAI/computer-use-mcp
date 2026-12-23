//! The agent's own cursor: a picture that glides to the control a background
//! action operates. It ignores clicks, never takes focus and stays directly
//! above its target window and the menus and dialogs of that window, so other
//! windows in front of the target still cover it.
//! While the agent uses the real pointer, the picture follows that instead.
use super::*;
use capture::MemoryBitmap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

const GLIDE: Duration = Duration::from_millis(150);
const LINGER: Duration = Duration::from_secs(5);
/// Shorter for the real pointer, which the user may take back at any time.
const FOLLOW: Duration = Duration::from_millis(1500);
/// The picture holds this many pixels per logical pixel.
const DETAIL: f64 = 6.8;
/// The tip of the arrow, in logical pixels.
const TIP: f64 = 36.0 / DETAIL;

enum Command {
    Show {
        target: isize,
        x: i32,
        y: i32,
        arrived: Sender<()>,
    },
    Follow,
    Hide(Sender<()>),
}

/// Owned by one session. Dropping it removes the cursor and ends its thread.
pub struct AgentCursor(Sender<Command>);

impl AgentCursor {
    pub fn start() -> Self {
        let (commands, receiver) = channel();
        std::thread::spawn(move || run(&receiver));
        Self(commands)
    }

    /// Move to a point on the physical desktop inside the target window and
    /// return once the cursor is there.
    pub fn show(&self, window: &V, point: &V) {
        let target = window["id"].as_str().and_then(|s| s.parse().ok());
        let axis = |k: &str| point[k].as_i64().map(|n| n as i32);
        if let (Some(target), Some(x), Some(y)) = (target, axis("x"), axis("y")) {
            let (arrived, wait) = channel();
            let _ = self.0.send(Command::Show {
                target,
                x,
                y,
                arrived,
            });
            // Also returns when the cursor could not be shown.
            let _ = wait.recv_timeout(GLIDE * 2);
        }
    }

    /// Stay on the real pointer for a moment after the agent used it.
    pub fn follow_pointer(&self) {
        let _ = self.0.send(Command::Follow);
    }

    /// Return once the cursor is off the screen, so captures do not contain it.
    pub fn hide(&self) {
        let (done, wait) = channel();
        if self.0.send(Command::Hide(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_millis(500));
        }
    }
}

fn run(commands: &Receiver<Command>) {
    // The window exists only while it is visible. An idle window on a thread
    // that waits for commands would stall broadcasts from other apps.
    let mut shown: Option<Shown> = None;
    loop {
        let next = match &shown {
            Some(s) => commands.recv_timeout(s.next_frame()),
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match next {
            Ok(Command::Show {
                target,
                x,
                y,
                arrived,
            }) => {
                let target = target as HWND;
                if let Some(origin) = origin(target) {
                    let offset = POINT {
                        x: x - origin.x,
                        y: y - origin.y,
                    };
                    match &mut shown {
                        Some(s) => s.aim(target, offset, arrived),
                        None => shown = Shown::new(target, offset, POINT { x, y }),
                    }
                }
            }
            Ok(Command::Follow) => {
                if let Some(at) = pointer() {
                    shown = shown.or_else(|| Shown::new(null_mut(), POINT::default(), at));
                    if let Some(s) = &mut shown {
                        s.target = null_mut();
                        s.since = Instant::now();
                    }
                }
            }
            Ok(Command::Hide(done)) => {
                if shown.take().is_some() {
                    unsafe { DwmFlush() };
                }
                let _ = done.send(());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if shown.as_mut().is_some_and(|s| !s.frame()) {
            shown = None;
        }
    }
}

fn pointer() -> Option<POINT> {
    let mut p = POINT::default();
    (unsafe { GetCursorPos(&mut p) } != 0).then_some(p)
}

/// The top left corner of a window that can show a cursor.
fn origin(h: HWND) -> Option<POINT> {
    let mut r = RECT::default();
    let usable = unsafe { IsWindowVisible(h) != 0 && IsIconic(h) == 0 };
    (usable && unsafe { GetWindowRect(h, &mut r) } != 0).then_some(POINT {
        x: r.left,
        y: r.top,
    })
}

struct Shown {
    overlay: HWND,
    scale: f64,
    /// Null while the cursor follows the real pointer.
    target: HWND,
    /// Relative to the target window, so the cursor follows when it moves.
    offset: POINT,
    from: POINT,
    at: POINT,
    since: Instant,
    /// Dropped on arrival, which releases the waiting action.
    arrived: Option<Sender<()>>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.overlay) };
    }
}

impl Shown {
    fn new(target: HWND, offset: POINT, at: POINT) -> Option<Self> {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // A tool window is left out of the taskbar and of our own window lists.
        let overlay = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                at.x,
                at.y,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            )
        };
        (!overlay.is_null()).then(|| Self {
            overlay,
            scale: 0.0,
            target,
            offset,
            from: at,
            at,
            since: Instant::now(),
            arrived: None,
        })
    }

    fn aim(&mut self, target: HWND, offset: POINT, arrived: Sender<()>) {
        self.arrived = Some(arrived);
        self.target = target;
        self.offset = offset;
        self.from = self.at;
        self.since = Instant::now();
    }

    fn next_frame(&self) -> Duration {
        let moving = self.target.is_null() || self.since.elapsed() < GLIDE;
        Duration::from_millis(if moving { 8 } else { 60 })
    }

    /// Draw the current position. False once the cursor should disappear.
    fn frame(&mut self) -> bool {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
        }
        let elapsed = self.since.elapsed();
        if self.target.is_null() {
            let Some(at) = pointer().filter(|_| elapsed < FOLLOW) else {
                return false;
            };
            self.at = at;
        } else {
            let Some(origin) = origin(self.target).filter(|_| elapsed < GLIDE + LINGER) else {
                return false;
            };
            let left = 1.0 - (elapsed.as_secs_f64() / GLIDE.as_secs_f64()).min(1.0);
            let step =
                |from: i32, to: i32| to + (f64::from(from - to) * left.powi(3)).round() as i32;
            self.at = POINT {
                x: step(self.from.x, origin.x + self.offset.x),
                y: step(self.from.y, origin.y + self.offset.y),
            };
        }
        let scale = scale_at(self.at);
        if scale != self.scale {
            if draw(self.overlay, scale).is_err() {
                return false;
            }
            self.scale = scale;
        }
        self.place();
        if elapsed >= GLIDE {
            self.arrived = None;
        }
        true
    }

    /// The target, or the highest menu, list or dialog of it under the cursor.
    /// Those are windows of their own, in front of the target.
    fn base(&self, x: i32, y: i32) -> HWND {
        let mut base = self.target;
        unsafe {
            let (mut size, mut pid) = (RECT::default(), 0);
            GetWindowRect(self.overlay, &mut size);
            let (right, bottom) = (x + size.right - size.left, y + size.bottom - size.top);
            GetWindowThreadProcessId(self.target, &mut pid);
            let mut h = GetWindow(self.target, GW_HWNDPREV);
            while !h.is_null() {
                let (mut r, mut process) = (RECT::default(), 0);
                GetWindowThreadProcessId(h, &mut process);
                // Some menus have no owner. Their style tells them from the
                // app's other main windows.
                let menu = process == pid
                    && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION
                    && GetWindowLongW(h, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW | WS_EX_TOPMOST)
                        != 0;
                if (menu || GetAncestor(h, GA_ROOTOWNER) == self.target)
                    && h != self.overlay
                    && IsWindowVisible(h) != 0
                    && GetWindowRect(h, &mut r) != 0
                    && r.left < right
                    && x < r.right
                    && r.top < bottom
                    && y < r.bottom
                {
                    base = h;
                }
                h = GetWindow(h, GW_HWNDPREV);
            }
        }
        base
    }

    fn place(&self) {
        let tip = (TIP * self.scale).round() as i32;
        let (x, y) = (self.at.x - tip, self.at.y - tip);
        let topmost = |h| unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 };
        let mut flags = SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
        unsafe {
            let base = self.base(x, y);
            let mut above = if self.target.is_null() {
                HWND_TOPMOST
            } else {
                GetWindow(base, GW_HWNDPREV)
            };
            if self.target.is_null() {
                // Always on top, like the pointer itself.
            } else if above == self.overlay {
                flags |= SWP_NOZORDER;
            } else if above.is_null() || topmost(above) != topmost(base) {
                above = if topmost(base) {
                    HWND_TOPMOST
                } else if topmost(self.overlay) {
                    HWND_NOTOPMOST
                } else {
                    HWND_TOP
                };
            }
            SetWindowPos(self.overlay, above, x, y, 0, 0, flags);
        }
    }
}

fn scale_at(at: POINT) -> f64 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    f64::from(x) / 96.0
}

struct Picture {
    width: usize,
    height: usize,
    /// Premultiplied BGRA, as layered windows expect.
    pixels: Vec<u8>,
}

fn picture() -> Result<Picture> {
    let file = std::io::Cursor::new(include_bytes!("agent-cursor.png"));
    let mut reader = png::Decoder::new(file).read_info()?;
    let size = reader.output_buffer_size().context("Picture too large")?;
    let mut pixels = vec![0; size];
    let info = reader.next_frame(&mut pixels)?;
    ensure!(info.color_type == png::ColorType::Rgba, "Expected RGBA");
    for p in pixels.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = p.map(u32::from);
        let over = |c: u32| (c * a / 255) as u8;
        *p = [over(b), over(g), over(r), a as u8];
    }
    Ok(Picture {
        width: info.width as usize,
        height: info.height as usize,
        pixels,
    })
}

/// Average the source pixels that fall into each output pixel.
fn shrink(source: &Picture, scale: f64) -> Picture {
    let ratio = DETAIL / scale;
    let size = |n: usize| ((n as f64 / ratio).round() as usize).max(1);
    let (width, height) = (size(source.width), size(source.height));
    let span = |i: usize, limit: usize| {
        let start = ((i as f64 * ratio) as usize).min(limit - 1);
        start..(((i + 1) as f64 * ratio) as usize).clamp(start + 1, limit)
    };
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let (rows, columns) = (span(y, source.height), span(x, source.width));
            let count = rows.len() * columns.len();
            for channel in 0..4 {
                let sum: usize = rows
                    .clone()
                    .flat_map(|r| columns.clone().map(move |c| (r * source.width + c) * 4))
                    .map(|at| usize::from(source.pixels[at + channel]))
                    .sum();
                pixels.push((sum / count) as u8);
            }
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

fn draw(overlay: HWND, scale: f64) -> Result<()> {
    let image = shrink(&picture()?, scale);
    let size = SIZE {
        cx: image.width as i32,
        cy: image.height as i32,
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    unsafe {
        let (memory, bits) = MemoryBitmap::alloc(null_mut(), size.cx, size.cy)?;
        std::ptr::copy_nonoverlapping(image.pixels.as_ptr(), bits, image.pixels.len());
        let ok = UpdateLayeredWindow(
            overlay,
            null_mut(),
            std::ptr::null(),
            &size,
            memory.dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        );
        ensure!(ok != 0, "Could not draw the agent cursor");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_the_picture_and_keeps_transparent_corners() {
        let full = picture().unwrap();
        for scale in [1.0, 1.25, 1.75, 2.0, 5.0] {
            let p = shrink(&full, scale);
            assert_eq!(p.width, (464.0 / DETAIL * scale).round() as usize);
            assert_eq!(p.pixels.len(), p.width * p.height * 4);
            let at = |x: f64, y: f64| {
                let i = ((y * scale) as usize * p.width + (x * scale) as usize) * 4;
                &p.pixels[i..i + 4]
            };
            assert_eq!(at(67.0, 0.0)[3], 0);
            // Yellow inside the arrow, right below the tip.
            assert_eq!(at(9.7, 10.2), [0x40, 0xc9, 0xff, 0xff]);
        }
    }
}
