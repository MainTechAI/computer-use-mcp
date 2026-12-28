//! FakerInput, a virtual keyboard and mouse driver for Windows that the user
//! installs: https://github.com/Ryochan7/FakerInput
use super::{Report, State, interfaces};
use anyhow::{Context, Result, ensure};
use std::ffi::{OsStr, c_void};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, Write};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

pub const RELEASE: &str = "--release-driver-input";

const REPORT: usize = 65;

/// The driver passes the report inside this one on to Windows.
fn wrap(report: &[u8]) -> [u8; REPORT] {
    let mut out = [0; REPORT];
    out[0] = 0x40;
    out[1] = report.len() as u8;
    out[2..2 + report.len()].copy_from_slice(report);
    out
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
            let mut tries = (0..20).map(|_| write(&mut control, report.bytes()));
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
fn write(control: &mut File, report: &[u8]) -> Result<()> {
    let report = wrap(report);
    let deadline = Instant::now() + Duration::from_millis(100);
    loop {
        match control.write_all(&report) {
            Err(e) if Instant::now() >= deadline => return Err(e.into()),
            Err(_) => std::thread::sleep(Duration::from_millis(1)),
            Ok(()) => return Ok(()),
        }
    }
}

/// The usage number if this is one of FakerInput's two control interfaces.
fn control_usage(path: &OsStr) -> Option<u16> {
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
    let mut hid = unsafe { std::mem::zeroed() };
    unsafe { HidD_GetHidGuid(&mut hid) };
    for path in interfaces(&hid, std::ptr::null())? {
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

pub(super) struct FakerInput {
    control: File,
    guard: Guard,
    held: bool,
    /// A report failed, so something may be down that the report says is up.
    unsure: bool,
}

impl FakerInput {
    pub(super) fn open() -> Result<Self> {
        Ok(Self {
            control: connect()?,
            guard: Guard::start()?,
            held: false,
            unsure: false,
        })
    }

    pub(super) fn write(&mut self, report: &[u8], held: bool) -> Result<()> {
        // Tell the other process first, in case this one stops right after.
        if held {
            self.note(true)?;
        }
        let sent = write(&mut self.control, report);
        self.unsure |= sent.is_err();
        sent?;
        self.note(self.unsure || held)
    }

    fn note(&mut self, held: bool) -> Result<()> {
        if held != self.held {
            self.guard.note(held)?;
            self.held = held;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{Button, Event};

    #[test]
    fn wraps_the_hid_report_and_pads_with_zeros() {
        let report = wrap(&[1, 2, 0, 4, 0, 0, 0, 0, 0]);
        assert_eq!(&report[..6], &[0x40, 9, 1, 2, 0, 4]);
        assert!(report[6..].iter().all(|b| *b == 0));
    }

    #[test]
    fn a_failed_release_keeps_the_other_process_ready() {
        // Any program that waits for its input to end can stand in for it.
        let guard = Command::new("sort")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn();
        let works = || OpenOptions::new().write(true).open("NUL").unwrap();
        let mut device = FakerInput {
            control: works(),
            guard: Guard(guard.unwrap()),
            held: false,
            unsure: false,
        };
        let mut state = State::default();
        let mut send = |device: &mut FakerInput, event| {
            let reports = state.apply(event)?;
            device.write(reports[0].bytes(), state.held())
        };
        send(&mut device, Event::Key(0xe0, true)).unwrap();
        send(&mut device, Event::Button(Button::Left, true)).unwrap();
        device.control = File::open("NUL").unwrap(); // Cannot be written to.
        send(&mut device, Event::Key(0xe0, false)).unwrap_err();
        device.control = works();
        send(&mut device, Event::Button(Button::Left, false)).unwrap();
        assert!(!state.held());
        assert!(device.held, "Ctrl may still be down");
    }

    #[test]
    fn the_second_process_releases_only_what_was_held() {
        assert!(holding_at_end(&[1, 0, 1][..]));
        assert!(!holding_at_end(&[1, 0][..]));
        assert!(!holding_at_end(&[][..]));
    }
}
