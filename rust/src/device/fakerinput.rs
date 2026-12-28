//! FakerInput, a virtual keyboard and mouse driver for Windows that the user
//! installs: https://github.com/Ryochan7/FakerInput
use super::{Button, Device, Event, Stroke, Target, keys};
use anyhow::{Context, Result, bail, ensure};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, Write};
use std::os::windows::{
    fs::OpenOptionsExt,
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::CommandExt,
};
use std::process::{Child, Command, Stdio};
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
    Foundation::*,
    Security::*,
    System::{RemoteDesktop::*, StationsAndDesktops::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const RELEASE: &str = "--release-driver-input";

const REPORT: usize = 65;
type Report = [u8; REPORT];

/// What the virtual keyboard and mouse currently report. Each report carries the
/// whole state, so releasing one key keeps the others down.
#[derive(Default)]
struct State {
    modifiers: u8,
    keys: [u8; 6],
    buttons: u8,
}

/// The driver passes the report inside this one on to Windows.
fn wrap(report: &[u8]) -> Report {
    let mut out = [0; REPORT];
    out[0] = 0x40;
    out[1] = report.len() as u8;
    out[2..2 + report.len()].copy_from_slice(report);
    out
}

impl State {
    fn held(&self) -> bool {
        self.modifiers != 0 || self.buttons != 0 || self.keys != [0; 6]
    }

    fn keyboard(&self) -> Report {
        let mut report = [1, self.modifiers, 0, 0, 0, 0, 0, 0, 0];
        report[3..].copy_from_slice(&self.keys);
        wrap(&report)
    }

    fn mouse(&self, x: i16, y: i16, wheel: i8, pan: i8) -> Report {
        let ([x0, x1], [y0, y1]) = (x.to_le_bytes(), y.to_le_bytes());
        wrap(&[3, self.buttons, x0, x1, y0, y1, wheel as u8, pan as u8])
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
        let position = (2 * i64::from(n) + 1) * 32768 / (2 * i64::from(size));
        (0..size).contains(&n).then_some(position as u16)
    };
    let (x, y) = (
        axis(x, width)?.to_le_bytes(),
        axis(y, height)?.to_le_bytes(),
    );
    Some(wrap(&[4, 0, x[0], x[1], y[0], y[1], 0, 0]))
}

/// Windows keeps a key down until the driver reports it up, even after this
/// process is gone. A second process outlives it and lets go.
struct Guard(Child);

impl Guard {
    fn start() -> Result<Self> {
        Command::new(std::env::current_exe()?)
            .arg(RELEASE)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(Self)
            .context("Could not start the process that releases held keys")
    }
    fn note(&mut self, held: bool) -> Result<()> {
        let mut pipe = self.0.stdin.as_ref().context("No pipe")?;
        pipe.write_all(&[held.into()])
            .context("The process that releases held keys has stopped")
    }
}

/// Runs in the second process. Each byte says whether something is held.
pub fn release_when_orphaned() -> Result<()> {
    if holding_at_end(std::io::stdin().lock()) {
        let (mut control, state) = (connect()?, State::default());
        // Nobody else will do it, so keep trying, and do both either way.
        let mut release = |report: Report| {
            let mut tries = (0..20).map(|_| write(&mut control, &report));
            tries.find(Result::is_ok).context("The driver took no more")
        };
        let keyboard = release(state.keyboard());
        release(state.mouse(0, 0, 0, 0))??;
        keyboard??;
    }
    Ok(())
}

fn holding_at_end(input: impl BufRead) -> bool {
    input.bytes().map_while(|b| b.ok()).last() == Some(1)
}

/// The driver refuses a report while Windows is still taking the previous one.
fn write(control: &mut File, report: &Report) -> Result<()> {
    let deadline = Instant::now() + Duration::from_millis(100);
    loop {
        match control.write_all(report) {
            Err(e) if Instant::now() >= deadline => return Err(e.into()),
            Err(_) => std::thread::sleep(Duration::from_millis(1)),
            Ok(()) => return Ok(()),
        }
    }
}

fn hid_paths() -> Vec<String> {
    unsafe {
        let mut hid = std::mem::zeroed();
        HidD_GetHidGuid(&mut hid);
        let (mut size, present) = (0, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
        let id = std::ptr::null();
        if CM_Get_Device_Interface_List_SizeW(&mut size, &hid, id, present) != CR_SUCCESS {
            return vec![];
        }
        let mut list = vec![0u16; size as usize];
        if CM_Get_Device_Interface_ListW(&hid, id, list.as_mut_ptr(), size, present) != CR_SUCCESS {
            return vec![];
        }
        list.split(|c| *c == 0)
            .filter(|path| !path.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

/// The usage number if this is one of FakerInput's two control interfaces.
fn control_usage(path: &str) -> Option<u16> {
    // Opening for neither read nor write leaves other devices alone.
    let file = OpenOptions::new().access_mode(0).open(path).ok()?;
    let handle = file.as_raw_handle();
    unsafe {
        let mut found: HIDD_ATTRIBUTES = std::mem::zeroed();
        found.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
        if !HidD_GetAttributes(handle, &mut found)
            || (found.VendorID, found.ProductID) != (0xfe0f, 0x00ff)
        {
            return None;
        }
        let mut data = Default::default();
        if !HidD_GetPreparsedData(handle, &mut data) {
            return None;
        }
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        let status = HidP_GetCaps(data, &mut caps);
        HidD_FreePreparsedData(data);
        (status == HIDP_STATUS_SUCCESS && caps.UsagePage == 0xff00).then_some(caps.Usage)
    }
}

fn connect() -> Result<File> {
    let (mut control, mut version) = (None, None);
    for path in hid_paths() {
        match control_usage(&path) {
            Some(1) => control = Some(path),
            Some(2) => version = Some(path),
            _ => {}
        }
    }
    let (control, version) = control
        .zip(version)
        .context("It is not installed or not running. See \"AI input\" in docs/REFERENCE.md")?;
    let mut feature = [0u8; REPORT];
    feature[0] = 0x42;
    let version = OpenOptions::new()
        .read(true)
        .write(true)
        .open(version)
        .context("Could not open it")?;
    let asked = unsafe {
        HidD_GetFeature(
            version.as_raw_handle(),
            feature.as_mut_ptr().cast::<c_void>(),
            REPORT as u32,
        )
    };
    // The number follows the report ID with C struct padding.
    let number = u32::from_le_bytes(feature[4..8].try_into().unwrap());
    ensure!(asked, "It did not report its version");
    ensure!(number == 1, "This version is not supported (API {number})");
    let control = OpenOptions::new().write(true).open(control);
    control.context("Could not open it")
}

pub struct Virtual {
    control: File,
    state: State,
    guard: Guard,
    held: bool,
    /// A report failed, so something may be down that `state` says is up.
    unsure: bool,
}

impl Virtual {
    fn note(&mut self, held: bool) -> Result<()> {
        if held != self.held {
            self.guard.note(held)?;
            self.held = held;
        }
        Ok(())
    }
}

impl Device for Virtual {
    const NAME: &'static str = "FakerInput";

    fn open() -> Result<Self> {
        Ok(Self {
            control: connect()?,
            state: State::default(),
            guard: Guard::start()?,
            held: false,
            unsure: false,
        })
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

    fn jump(&mut self, to: (i32, i32)) -> Result<()> {
        let size = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        match absolute(to, size) {
            Some(report) => write(&mut self.control, &report),
            None => Ok(()),
        }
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
        let reports = self.state.apply(event)?;
        // Tell the other process first, in case this one stops right after.
        if self.state.held() {
            self.note(true)?;
        }
        for report in reports {
            let sent = write(&mut self.control, &report);
            self.unsure |= sent.is_err();
            sent?;
        }
        self.note(self.unsure || self.state.held())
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

    fn body(report: &Report) -> &[u8] {
        assert_eq!(report[0], 0x40);
        let end = 2 + usize::from(report[1]);
        assert!(report[end..].iter().all(|b| *b == 0));
        &report[2..end]
    }

    #[test]
    fn reports_carry_everything_that_is_held() {
        let mut state = State::default();
        let mut send = |event| body(&state.apply(event).unwrap()[0]).to_vec();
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
    fn a_failed_release_keeps_the_other_process_ready() {
        // Any program that waits for its input to end can stand in for it.
        let guard = Command::new("sort")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn();
        let works = || OpenOptions::new().write(true).open("NUL").unwrap();
        let mut device = Virtual {
            control: works(),
            state: State::default(),
            guard: Guard(guard.unwrap()),
            held: false,
            unsure: false,
        };
        device.send(Event::Key(0xe0, true)).unwrap();
        device.send(Event::Button(Button::Left, true)).unwrap();
        device.control = File::open("NUL").unwrap(); // Cannot be written to.
        device.send(Event::Key(0xe0, false)).unwrap_err();
        device.control = works();
        device.send(Event::Button(Button::Left, false)).unwrap();
        assert!(!device.state.held());
        assert!(device.held, "Ctrl may still be down");
    }

    #[test]
    fn splits_long_scrolls_and_limits_held_keys() {
        let mut state = State::default();
        let turns = |reports: Vec<Report>| -> Vec<i8> {
            reports.iter().map(|r| body(r)[6] as i8).collect()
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
                let value = u16::from_le_bytes([body(&report)[2], body(&report)[3]]);
                assert!(value <= 32767);
                assert_eq!(i32::from(value) * size / 32768, x);
            }
        }
        assert!(absolute((-1, 0), (1920, 1080)).is_none());
        assert!(absolute((0, 1080), (1920, 1080)).is_none());
    }

    #[test]
    fn the_second_process_releases_only_what_was_held() {
        assert!(holding_at_end(&[1, 0, 1][..]));
        assert!(!holding_at_end(&[1, 0][..]));
        assert!(!holding_at_end(&[][..]));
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
