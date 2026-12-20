use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

pub trait Driver {
    fn prepare(&mut self) -> Result<()> {
        Ok(())
    }
    fn call(&mut self, method: &str, params: &V) -> Result<V>;
}

// Desktop state (including UIA object identity) belongs to one MCP session.
// A broken worker is discarded. Never retry a potentially mutating operation.
#[derive(Default)]
pub struct Desktop {
    worker: Option<Worker>,
}

#[cfg(windows)]
impl Desktop {
    pub fn check_worker(&mut self) -> Result<()> {
        self.call("ping", &serde_json::json!({})).map(|_| ())
    }
}

impl Driver for Desktop {
    fn prepare(&mut self) -> Result<()> {
        if self.worker.is_none() {
            self.worker = Some(Worker::spawn()?);
        }
        Ok(())
    }

    fn call(&mut self, method: &str, params: &V) -> Result<V> {
        #[cfg(windows)]
        if let Some(result) = crate::windows::call(method, params) {
            return result;
        }
        self.prepare()?;
        let mut reply = match self.worker.as_mut().unwrap().request(method, params) {
            Ok(reply) => reply,
            Err(error) => {
                self.worker.take();
                return Err(error);
            }
        };
        ensure!(
            reply["ok"] == true,
            "{}",
            reply["error"].as_str().unwrap_or("Native driver failed")
        );
        Ok(reply["result"].take())
    }
}

struct Worker {
    child: Child,
    input: ChildStdin,
    output: Receiver<std::io::Result<String>>,
    id: u64,
}

impl Worker {
    fn spawn() -> Result<Self> {
        // Resolve relative to the build output, never the MCP client's working
        // directory. A copied binary needs an explicit path to a trusted checkout.
        let exe = std::env::current_exe()?;
        let root = std::env::var_os("DESKTOP_CONTROL_REPO")
            .map(std::path::PathBuf::from)
            .or_else(|| exe.ancestors().nth(4).map(std::path::Path::to_path_buf))
            .filter(|p| p.is_absolute() && p.join("rust/Cargo.toml").is_file())
            .context("Set DESKTOP_CONTROL_REPO to the absolute path of this checkout")?;
        #[cfg(windows)]
        let mut cmd = {
            use std::os::windows::process::CommandExt;
            let mut c = Command::new("powershell.exe");
            c.creation_flags(0x08000000) // CREATE_NO_WINDOW
                .args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-STA",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(root.join("native/windows/worker.ps1"));
            c
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut c = Command::new("node");
            c.arg(root.join("rust/scripts/driver.mjs"));
            c
        };
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("Could not start desktop worker")?;
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, output) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut worker = Self {
            child,
            input,
            output,
            id: 0,
        };
        ensure!(worker.read()?["ready"] == true, "Desktop worker not ready");
        Ok(worker)
    }
    fn read(&mut self) -> Result<V> {
        let line = self.output.recv_timeout(Duration::from_secs(30)).context(
            "Desktop worker stopped or timed out. Check the build and platform prerequisites",
        )??;
        Ok(serde_json::from_str(&line)?)
    }
    fn request(&mut self, method: &str, params: &V) -> Result<V> {
        self.id += 1;
        let mut line = serde_json::to_vec(&json!({"id":self.id,"method":method,"params":params}))?;
        line.push(b'\n');
        self.input.write_all(&line)?;
        let reply = self.read()?;
        if reply["id"] != self.id {
            bail!("Desktop worker response ID mismatch");
        }
        Ok(reply)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
