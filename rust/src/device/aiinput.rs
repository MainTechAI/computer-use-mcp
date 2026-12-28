//! AI Input owns the keyboard and mouse until the last handle closes.
use super::interfaces;
use anyhow::{Context, Result, bail, ensure};
use std::fs::{File, OpenOptions};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::*, Foundation::ERROR_SHARING_VIOLATION,
    Storage::FileSystem::SECURITY_IDENTIFICATION, System::IO::DeviceIoControl,
};
use windows_sys::core::{GUID, PCWSTR, w};

// See native/windows/driver/driver.c. Each new wire format gets its own IOCTL.
const DEVICE: PCWSTR = w!(r"ROOT\MainTechAI_AIInput\0000");
const INTERFACE: GUID = GUID::from_u128(0x45f0c0f0_11e6_40fc_bdd7_d1136b44b1f9);
const VERSION: u32 = 0x22e000;
const SEND_V1: u32 = 0x22e004;

pub(super) struct AiInput(File);

fn installed(result: CONFIGRET) -> Result<bool> {
    match result {
        CR_SUCCESS => Ok(true),
        CR_NO_SUCH_DEVNODE => Ok(false),
        _ => bail!("Could not find out whether the driver is installed ({result})"),
    }
}

fn check_version(bytes: [u8; 4]) -> Result<()> {
    let version = u32::from_le_bytes(bytes);
    ensure!(
        version == 1,
        "Unsupported AI Input API {version}. Update the driver and server together"
    );
    Ok(())
}

impl AiInput {
    /// Include nonpresent devices. An installed device with no live interface
    /// must report an error even if FakerInput is working.
    pub(super) fn open() -> Result<Option<Self>> {
        let mut node = 0;
        if !installed(unsafe { CM_Locate_DevNodeW(&mut node, DEVICE, CM_LOCATE_DEVNODE_PHANTOM) })?
        {
            return Ok(None);
        }
        let paths = interfaces(&INTERFACE, DEVICE)?;
        let [path] = paths.as_slice() else {
            bail!("Installed but unavailable. Check AI Input in Device Manager");
        };
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(path);
        if let Err(e) = &file
            && e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32)
        {
            bail!("Another client is using AI Input");
        }
        let driver = Self(file.context("Could not open AI Input in this session")?);
        let mut version = [0; 4];
        driver
            .request(VERSION, &[], &mut version)
            .context("Could not read the API version")?;
        check_version(version)?;
        Ok(Some(driver))
    }

    pub(super) fn write(&self, report: &[u8]) -> Result<()> {
        self.request(SEND_V1, report, &mut [])
    }

    fn request(&self, code: u32, data: &[u8], reply: &mut [u8]) -> Result<()> {
        let mut count = 0;
        // Synchronous handle. The slices live until the driver completes the request.
        let ok = unsafe {
            DeviceIoControl(
                self.0.as_raw_handle(),
                code,
                data.as_ptr().cast(),
                data.len() as u32,
                reply.as_mut_ptr().cast(),
                reply.len() as u32,
                &mut count,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        ensure!(
            count as usize == reply.len(),
            "Unexpected AI Input reply length ({count})"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_device_permits_fakerinput() {
        assert!(!installed(CR_NO_SUCH_DEVNODE).unwrap());
        assert!(installed(CR_SUCCESS).unwrap());
        assert!(installed(CR_ACCESS_DENIED).is_err());
        assert!(installed(CR_FAILURE).is_err());
    }

    #[test]
    fn accepts_only_our_little_endian_version() {
        check_version([1, 0, 0, 0]).unwrap();
        for other in [0u32, 2, 256, u32::MAX] {
            assert!(check_version(other.to_le_bytes()).is_err());
        }
    }

    #[test]
    #[ignore = "opens the real AI Input driver, run only in a disposable Windows VM"]
    fn simultaneous_opens_admit_one_client() {
        use std::{sync::Barrier, thread};

        for _ in 0..100 {
            let start = Barrier::new(8);
            thread::scope(|scope| {
                let attempts: Vec<_> = (0..8)
                    .map(|_| {
                        scope.spawn(|| {
                            start.wait();
                            AiInput::open()
                        })
                    })
                    .collect();
                // Keep the winning handle until every other open finishes.
                let mut winner = None;
                for attempt in attempts {
                    match attempt.join().unwrap() {
                        Ok(Some(client)) => assert!(winner.replace(client).is_none()),
                        Ok(None) => panic!("Install AI Input in the VM first"),
                        Err(error) => {
                            assert!(error.to_string().contains("Another client"), "{error:#}")
                        }
                    }
                }
                let client = winner.expect("All opens were refused");
                assert!(client.write(&[0; 9]).is_err()); // Invalid report ID
                let mut version = [0; 4];
                client.request(VERSION, &[], &mut version).unwrap();
                check_version(version).unwrap();
            });
        }
    }
}
