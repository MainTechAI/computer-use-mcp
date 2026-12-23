use anyhow::{Context, Result};
use serde_json::Value as V;
use std::path::PathBuf;

pub trait Driver {
    fn prepare(&mut self) -> Result<()> {
        Ok(())
    }
    /// Show where the agent is about to act. Decoration only, so it cannot fail.
    fn point_at(&mut self, _params: &V) {}
    fn call(&mut self, method: &str, params: &V) -> Result<V>;
}

/// The trusted checkout that holds the scripts in `native/`. Resolve it relative
/// to the build output, never the MCP client's working directory. A copied binary
/// needs an explicit path.
pub fn repo_root() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    std::env::var_os("DESKTOP_CONTROL_REPO")
        .map(PathBuf::from)
        .or_else(|| exe.ancestors().nth(4).map(PathBuf::from))
        .filter(|p| p.is_absolute() && p.join("rust/Cargo.toml").is_file())
        .context("Set DESKTOP_CONTROL_REPO to the absolute path of this checkout")
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct Desktop {}

#[cfg(not(windows))]
impl Driver for Desktop {
    fn call(&mut self, method: &str, params: &V) -> Result<V> {
        #[cfg(target_os = "macos")]
        return crate::macos::call(method, params);
        #[cfg(not(target_os = "macos"))]
        return crate::linux::call(method, params);
    }
}

#[cfg(windows)]
pub use worker::Desktop;

#[cfg(windows)]
mod worker {
    use super::*;
    use crate::windows::cursor::AgentCursor;
    use anyhow::{bail, ensure};
    use serde_json::json;
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    // Desktop state (including UIA object identity) belongs to one MCP session.
    // A broken worker is discarded. Never retry a potentially mutating operation.
    #[derive(Default)]
    pub struct Desktop {
        worker: Option<Worker>,
        cursor: Option<AgentCursor>,
    }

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

        fn point_at(&mut self, params: &V) {
            if let Ok(point) = self.call("controlPoint", params) {
                self.cursor
                    .get_or_insert_with(AgentCursor::start)
                    .show(&params["window"], &point);
            }
        }

        fn call(&mut self, method: &str, params: &V) -> Result<V> {
            // The agent should see the desktop, not its own cursor on top of it.
            if method == "screenshot"
                && params["windowId"].is_null()
                && let Some(cursor) = &self.cursor
            {
                cursor.hide();
            }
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
            let mut child = Command::new("powershell.exe")
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-STA",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(repo_root()?.join("native/windows/worker.ps1"))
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
            let mut line =
                serde_json::to_vec(&json!({"id":self.id,"method":method,"params":params}))?;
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
}
