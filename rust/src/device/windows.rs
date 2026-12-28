//! Both Windows devices use the same keyboard layout, safety checks and HID reports.
#[path = "aiinput.rs"]
mod aiinput;
#[path = "fakerinput.rs"]
mod fakerinput;

use super::{Button, Device, Event, Stroke, Target, keys};
use anyhow::{Context, Result, bail, ensure};
pub use fakerinput::{RELEASE, release_when_orphaned};
use std::ffi::OsString;
use std::os::windows::{
    ffi::OsStringExt,
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::*,
    Foundation::*,
    Graphics::Gdi::{
        GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint,
    },
    Security::*,
    System::{RemoteDesktop::*, StationsAndDesktops::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows_sys::core::{GUID, PCWSTR};

fn interfaces(class: &GUID, device: PCWSTR) -> Result<Vec<OsString>> {
    let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    let mut size = 0;
    let result = unsafe { CM_Get_Device_Interface_List_SizeW(&mut size, class, device, present) };
    ensure!(
        result == CR_SUCCESS,
        "Could not count device interfaces ({result})"
    );
    let mut list = vec![0u16; size as usize];
    let result =
        unsafe { CM_Get_Device_Interface_ListW(class, device, list.as_mut_ptr(), size, present) };
    ensure!(
        result == CR_SUCCESS,
        "Could not list device interfaces ({result})"
    );
    Ok(list
        .split(|c| *c == 0)
        .take_while(|path| !path.is_empty())
        .map(OsString::from_wide)
        .collect())
}

enum Report {
    Keyboard([u8; 9]),
    Mouse([u8; 8]),
}

impl Report {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Keyboard(bytes) => bytes,
            Self::Mouse(bytes) => bytes,
        }
    }
}

/// What the virtual keyboard and mouse currently report. Each report carries the
/// whole state, so releasing one key keeps the others down.
#[derive(Default)]
struct State {
    modifiers: u8,
    keys: [u8; 6],
    buttons: u8,
}

impl State {
    fn held(&self) -> bool {
        self.modifiers != 0 || self.buttons != 0 || self.keys != [0; 6]
    }

    fn keyboard(&self) -> Report {
        let mut report = [1, self.modifiers, 0, 0, 0, 0, 0, 0, 0];
        report[3..].copy_from_slice(&self.keys);
        Report::Keyboard(report)
    }

    fn mouse(&self, x: i16, y: i16, wheel: i8, pan: i8) -> Report {
        let ([x0, x1], [y0, y1]) = (x.to_le_bytes(), y.to_le_bytes());
        Report::Mouse([3, self.buttons, x0, x1, y0, y1, wheel as u8, pan as u8])
    }

    fn apply(&mut self, event: Event) -> Result<Vec<Report>> {
        let small = |n: i32| n.clamp(-127, 127);
        Ok(match event {
            Event::Key(key @ 0xe0..=0xe7, down) => {
                let bit = 1 << (key - 0xe0);
                self.modifiers = self.modifiers & !bit | if down { bit } else { 0 };
                vec![self.keyboard()]
            }
            Event::Key(key, down) => {
                let place = self.keys.iter().position(|k| *k == key);
                match (place, down) {
                    (Some(i), false) => self.keys[i] = 0,
                    (None, true) => {
                        let free = self.keys.iter().position(|k| *k == 0);
                        self.keys[free.context("Too many keys held at once")?] = key;
                    }
                    _ => {}
                }
                vec![self.keyboard()]
            }
            Event::Button(button, down) => {
                let bit = match button {
                    Button::Left => 1,
                    Button::Right => 2,
                    Button::Middle => 4,
                };
                self.buttons = self.buttons & !bit | if down { bit } else { 0 };
                vec![self.mouse(0, 0, 0, 0)]
            }
            Event::Move(x, y) => vec![self.mouse(x as i16, y as i16, 0, 0)],
            Event::Scroll(mut x, mut y) => {
                let mut reports = vec![];
                while (x, y) != (0, 0) {
                    // On a wheel, positive means away from the user.
                    reports.push(self.mouse(0, 0, -small(y) as i8, small(x) as i8));
                    (x, y) = (x - small(x), y - small(y));
                }
                reports
            }
        })
    }
}

/// The absolute mouse covers the primary display with 0 to 32767. Aim for the
/// middle of the pixel. The caller corrects the pointer if it lands elsewhere.
fn absolute((x, y): (i32, i32), (width, height): (i32, i32)) -> Option<Report> {
    let axis = |n: i32, size: i32| {
        (0..size).contains(&n).then(|| {
            let position = (2 * i64::from(n) + 1) * 32768 / (2 * i64::from(size));
            position as u16
        })
    };
    let (x, y) = (
        axis(x, width)?.to_le_bytes(),
        axis(y, height)?.to_le_bytes(),
    );
    Some(Report::Mouse([4, 0, x[0], x[1], y[0], y[1], 0, 0]))
}

fn primary() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn monitor_at((x, y): (i32, i32)) -> HMONITOR {
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }
}

// Windows can trap diagonal movement in a corner. Cross perpendicular to
// the shared edge and leave a little room at either end for corner snapping.
fn crossing((w, h): (i32, i32), other: RECT, (x, y): (i32, i32)) -> Option<[(i32, i32); 2]> {
    let along = |target: i32, start: i32, end: i32, size| {
        let (lo, hi) = (start.max(0), end.min(size) - 1);
        let margin = 32.min((hi - lo) / 2);
        (lo <= hi).then(|| target.clamp(lo + margin, hi - margin))
    };
    if other.left == w || other.right == 0 {
        let y = along(y, other.top, other.bottom, h)?;
        let edge = if other.left == w { w - 1 } else { 0 };
        Some([(edge, y), (x, y)])
    } else if other.top == h || other.bottom == 0 {
        let x = along(x, other.left, other.right, w)?;
        let edge = if other.top == h { h - 1 } else { 0 };
        Some([(x, edge), (x, y)])
    } else {
        None
    }
}

enum Driver {
    AiInput(aiinput::AiInput),
    FakerInput(fakerinput::FakerInput),
}

pub struct Virtual {
    driver: Driver,
    state: State,
}

impl Virtual {
    fn write(&mut self, report: &Report) -> Result<()> {
        match &mut self.driver {
            Driver::AiInput(d) => d.write(report.bytes()),
            Driver::FakerInput(d) => d.write(report.bytes(), self.state.held()),
        }
    }
}

impl Device for Virtual {
    const NAME: &'static str = "AI Input";

    fn open() -> Result<Self> {
        let driver = match aiinput::AiInput::open().context("AI Input")? {
            Some(d) => Driver::AiInput(d),
            None => Driver::FakerInput(
                fakerinput::FakerInput::open()
                    .context("AI Input is not installed. Tried FakerInput")?,
            ),
        };
        Ok(Self {
            driver,
            state: State::default(),
        })
    }

    fn name(&self) -> &'static str {
        match self.driver {
            Driver::AiInput(_) => Self::NAME,
            Driver::FakerInput(_) => "FakerInput",
        }
    }

    fn exclusive(&self) -> bool {
        matches!(self.driver, Driver::AiInput(_))
    }

    fn check(&mut self, target: Target) -> Result<()> {
        check(target)
    }

    fn modifiers_down(&mut self) -> Result<bool> {
        let keys = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];
        let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.into()) } < 0;
        Ok(keys.into_iter().any(down))
    }

    fn cursor(&mut self) -> Result<(i32, i32)> {
        let mut at = POINT::default();
        ensure!(unsafe { GetCursorPos(&mut at) } != 0, "Cannot read cursor");
        Ok((at.x, at.y))
    }

    fn crossing(&self, (x, y): (i32, i32), to: (i32, i32)) -> Option<[(i32, i32); 2]> {
        let size = primary();
        let on_primary = |x, y| (0..size.0).contains(&x) && (0..size.1).contains(&y);
        if !on_primary(x, y) || on_primary(to.0, to.1) {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = monitor_at(to);
        if monitor.is_null() || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return None;
        }
        crossing(size, info.rcMonitor, to)
    }

    fn same_display(&self, at: (i32, i32), to: (i32, i32)) -> bool {
        let target = monitor_at(to);
        !target.is_null() && monitor_at(at) == target
    }

    fn jump(&mut self, to: (i32, i32)) -> Result<()> {
        if let Some(report) = absolute(to, primary()) {
            self.write(&report)?;
        }
        Ok(())
    }

    fn caps_lock(&mut self) -> Result<bool> {
        Ok(unsafe { GetKeyState(VK_CAPITAL.into()) } & 1 != 0)
    }

    fn strokes(&mut self, text: &[char]) -> Result<Vec<Option<Stroke>>> {
        let layout = unsafe {
            GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), null_mut()))
        };
        Ok(text.iter().map(|c| stroke(*c, layout)).collect())
    }

    fn send(&mut self, event: Event) -> Result<()> {
        for report in self.state.apply(event)? {
            self.write(&report)?;
        }
        Ok(())
    }
}

fn stroke(c: char, layout: HKL) -> Option<Stroke> {
    let wide = u16::try_from(u32::from(c)).ok()?;
    let mut state = [0u8; 256];
    let mut typed = [0u16; 4];
    unsafe {
        let found = VkKeyScanExW(wide, layout);
        let (vk, mods) = ((found & 0xff) as u32, found >> 8);
        // One bit each for Shift, Ctrl and Alt. AltGr is Ctrl and Alt together.
        let (shift, alt_gr) = (mods & 1 != 0, mods & 6 == 6);
        if found == -1 || !(mods & !1 == 0 || mods & !1 == 6) {
            return None;
        }
        let scan = MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC_EX, layout);
        for (used, key) in [(shift, VK_SHIFT), (alt_gr, VK_CONTROL), (alt_gr, VK_MENU)] {
            state[usize::from(key)] = if used { 0x80 } else { 0 };
        }
        // Rule out dead keys, which wait for another key. Flag 4 keeps this
        // question from changing the user's own keyboard state.
        let count = ToUnicodeEx(vk, scan, state.as_ptr(), typed.as_mut_ptr(), 4, 4, layout);
        if count != 1 || typed[0] != wide {
            return None;
        }
        let key = keys::from_code(u16::try_from(scan).ok().filter(|s| *s <= 88)?)?;
        Some(Stroke { key, shift, alt_gr })
    }
}

/// Windows keeps normal injected input away from permission prompts, the lock
/// screen and programs with more rights than this one. A driver would get
/// through, so apply the same limits here.
fn check(target: Target) -> Result<()> {
    unsafe {
        let ours = desktop_name(GetThreadDesktop(GetCurrentThreadId()));
        let input = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        let active = desktop_name(input);
        if !input.is_null() {
            CloseDesktop(input);
        }
        ensure!(
            ours.is_some() && ours == active,
            "Blocked by app policy: a permission prompt or the lock screen is open"
        );
        // The lock screen starts as a normal window with the user's own rights.
        ensure!(
            session_lock() == Some(WTS_SESSIONSTATE_UNLOCK),
            "Blocked by app policy: the computer is locked"
        );
        let window = match target {
            Target::Keyboard => GetForegroundWindow(),
            Target::Pointer => {
                let mut at = POINT::default();
                ensure!(GetCursorPos(&mut at) != 0, "Cannot read cursor");
                GetAncestor(WindowFromPoint(at), GA_ROOT)
            }
            Target::Point(x, y) => {
                let window = WindowFromPoint(POINT { x, y });
                if window.is_null() {
                    return Ok(()); // Between displays, where the pointer cannot go.
                }
                GetAncestor(window, GA_ROOT)
            }
        };
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        ensure!(pid != 0, "No target window");
        match (integrity(pid), integrity(GetCurrentProcessId())) {
            (Some(target), Some(own)) if target <= own => Ok(()),
            _ => bail!(
                "Blocked by app policy: this window runs with higher privileges than the server"
            ),
        }
    }
}

/// One of the `WTS_SESSIONSTATE` values, or None if Windows does not answer.
fn session_lock() -> Option<u32> {
    let (mut info, mut size) = (null_mut(), 0);
    unsafe {
        let ok = WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut info,
            &mut size,
        );
        if ok == 0 || info.is_null() {
            return None;
        }
        let state = (size as usize >= size_of::<WTSINFOEXW>())
            .then(|| info.cast::<WTSINFOEXW>().read_unaligned())
            .filter(|info| info.Level == 1)
            .map(|info| info.Data.WTSInfoExLevel1.SessionFlags as u32);
        WTSFreeMemory(info.cast());
        state
    }
}

unsafe fn desktop_name(desktop: HDESK) -> Option<Vec<u16>> {
    let (mut name, mut size) = ([0u16; 256], 0);
    let ok = unsafe {
        GetUserObjectInformationW(
            desktop.cast(),
            UOI_NAME,
            name.as_mut_ptr().cast(),
            size_of_val(&name) as u32,
            &mut size,
        )
    };
    (ok != 0).then(|| name[..size as usize / 2].to_vec())
}

/// How far Windows trusts a process, or None if it will not say, which is what
/// happens for programs with more rights.
fn integrity(pid: u32) -> Option<u32> {
    let owned = |handle: HANDLE| {
        (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
    };
    unsafe {
        let process = owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))?;
        let mut token = null_mut();
        OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &mut token);
        let token = owned(token)?;
        // Room for the label and its SID, aligned for the pointer inside.
        let (mut label, mut size) = ([0u64; 16], 0);
        let ok = GetTokenInformation(
            token.as_raw_handle(),
            TokenIntegrityLevel,
            label.as_mut_ptr().cast(),
            size_of_val(&label) as u32,
            &mut size,
        );
        if ok == 0 {
            return None;
        }
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = (*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, last.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_carry_everything_that_is_held() {
        let mut state = State::default();
        let mut send = |event| state.apply(event).unwrap()[0].bytes().to_vec();
        assert_eq!(send(Event::Key(0xe1, true)), [1, 2, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(send(Event::Key(0x04, true)), [1, 2, 0, 4, 0, 0, 0, 0, 0]);
        assert_eq!(send(Event::Key(0x05, true)), [1, 2, 0, 4, 5, 0, 0, 0, 0]);
        assert_eq!(send(Event::Key(0x04, false)), [1, 2, 0, 0, 5, 0, 0, 0, 0]);
        assert_eq!(
            send(Event::Button(Button::Right, true)),
            [3, 2, 0, 0, 0, 0, 0, 0]
        );
        // Dragging keeps the button down. Coordinates are little endian.
        assert_eq!(
            send(Event::Move(-2, 300)),
            [3, 2, 0xfe, 0xff, 0x2c, 1, 0, 0]
        );
        assert_eq!(send(Event::Scroll(1, 3)), [3, 2, 0, 0, 0, 0, 0xfd, 1]);
        assert_eq!(
            send(Event::Button(Button::Right, false)),
            [3, 0, 0, 0, 0, 0, 0, 0]
        );
        assert!(state.held());
        state.apply(Event::Key(0x05, false)).unwrap();
        state.apply(Event::Key(0xe1, false)).unwrap();
        assert!(!state.held());
    }

    #[test]
    fn splits_long_scrolls_and_limits_held_keys() {
        let mut state = State::default();
        let turns = |reports: Vec<Report>| -> Vec<i8> {
            reports.iter().map(|r| r.bytes()[6] as i8).collect()
        };
        let long = state.apply(Event::Scroll(0, -300)).unwrap();
        assert_eq!(turns(long), [127, 127, 46]);
        for key in 4..10 {
            state.apply(Event::Key(key, true)).unwrap();
        }
        assert!(state.apply(Event::Key(10, true)).is_err());
    }

    #[test]
    fn absolute_reports_hit_every_pixel_of_the_primary_display() {
        for size in [800, 1920, 3840] {
            for x in 0..size {
                let report = absolute((x, 0), (size, size)).unwrap();
                let value = u16::from_le_bytes([report.bytes()[2], report.bytes()[3]]);
                assert!(value <= 32767);
                assert_eq!(i32::from(value) * size / 32768, x);
            }
        }
        assert!(absolute((-1, 0), (1920, 1080)).is_none());
        assert!(absolute((0, 1080), (1920, 1080)).is_none());
        assert!(absolute((0, 0), (0, 0)).is_none());
    }

    #[test]
    fn crossing_uses_only_an_edge_shared_with_the_primary_display() {
        let edge = |left, top, target| {
            let other = RECT {
                left,
                top,
                right: left + 1024,
                bottom: top + 768,
            };
            crossing((1024, 768), other, target)
        };
        assert_eq!(edge(-1024, -320, (-512, -31)), Some([(0, 32), (-512, 32)]));
        assert_eq!(
            edge(1024, 320, (1350, 600)),
            Some([(1023, 600), (1350, 600)])
        );
        assert_eq!(edge(-256, -768, (-16, -100)), Some([(32, 0), (32, -100)]));
        assert_eq!(edge(256, 768, (1279, 768)), Some([(991, 767), (991, 768)]));
        assert_eq!(edge(-1024, -760, (-10, -5)), Some([(0, 3), (-10, 3)]));
        assert_eq!(edge(-1024, -768, (-1, -1)), None);
        assert_eq!(edge(2048, 0, (2100, 20)), None);
    }

    /// Reads layouts Windows already has loaded. It loads and types nothing.
    #[test]
    fn finds_keys_in_the_current_layout() {
        let layout = unsafe { GetKeyboardLayout(0) };
        if (layout as usize) & 0xffff != 0x0409 {
            return; // Only the US layout has a known answer.
        }
        let key = |c| stroke(c, layout);
        let plain = Stroke::from(0x04);
        assert_eq!(key('a'), Some(plain));
        assert_eq!(
            key('A'),
            Some(Stroke {
                shift: true,
                ..plain
            })
        );
        assert_eq!(key('/'), Some(0x38.into()));
        assert_eq!(key('\u{1f600}'), None);
        assert_eq!(key('\u{416}'), None);
    }

    #[test]
    fn reads_whether_the_session_is_locked() {
        assert!(session_lock().is_some());
    }

    #[test]
    fn reads_privilege_levels() {
        let own = integrity(std::process::id()).unwrap();
        assert!(own >= 0x1000, "{own:#x}");
        // The System process may answer an elevated user, but ranks above both.
        assert!(integrity(4).is_none_or(|system| system > own));
    }
}
