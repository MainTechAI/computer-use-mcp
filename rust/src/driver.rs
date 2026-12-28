use anyhow::{Context, Result};
use serde_json::Value as V;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

pub trait Driver {
    fn prepare(&mut self) -> Result<()> {
        Ok(())
    }
    /// Get ready for mouse or keyboard input.
    fn prepare_input(&mut self) -> Result<()> {
        self.prepare()
    }
    /// How input is sent, if the user chose something else than the normal way.
    fn input_status(&mut self) -> Option<V> {
        None
    }
    /// Let go of everything the agent still holds down.
    fn release_input(&mut self) {}
    /// Show where the agent is about to act. Decoration only, so it cannot fail.
    fn point_at(&mut self, _params: &V) {}
    /// Mark the real pointer while the agent moves it. Also only decoration.
    fn mark_pointer(&mut self) {}
    /// Tell the user what the agent does now. The previous step is over then.
    fn show_step(&mut self, _agent: &str, _app: &str, _text: &str) {}
    /// The request ended. Does nothing if it showed no step.
    fn finish_step(&mut self, _ok: bool) {}
    fn call(&mut self, method: &str, params: &V) -> Result<V>;
}

fn cache_dir() -> Result<PathBuf> {
    let env = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let home = || std::env::home_dir().context("No home folder");
    let base = if cfg!(windows) {
        env("LOCALAPPDATA").map_or_else(|| Ok(home()?.join("AppData/Local")), anyhow::Ok)?
    } else if cfg!(target_os = "macos") {
        home()?.join("Library/Caches")
    } else {
        env("XDG_CACHE_HOME").map_or_else(|| Ok(home()?.join(".cache")), anyhow::Ok)?
    };
    Ok(base.join("desktop-control"))
}

/// The helper scripts are part of the executable. Interpreters need a file, so
/// keep a copy in the user's own cache folder and check it before each use.
pub fn script(name: &str, source: &str) -> Result<PathBuf> {
    script_in(&cache_dir()?, name, source)
}

fn script_in(dir: &Path, name: &str, source: &str) -> Result<PathBuf> {
    // Versions that run side by side must not replace each other's scripts.
    let mut hash = DefaultHasher::new();
    source.hash(&mut hash);
    let path = dir.join(format!("{:016x}-{name}", hash.finish()));
    if std::fs::read(&path).is_ok_and(|found| found == source.as_bytes()) {
        return Ok(path);
    }
    let context = || format!("Could not write a helper script to {}", dir.display());
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir).with_context(context)?;
    let id = getrandom::u64().map_err(|_| anyhow::anyhow!("No system randomness"))?;
    let partial = dir.join(format!("{id:016x}.tmp"));
    let written = std::fs::write(&partial, source).and_then(|()| std::fs::rename(&partial, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written.with_context(context)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_scripts_once_and_repairs_changed_ones() {
        let id = getrandom::u64().unwrap();
        let dir = std::env::temp_dir().join(format!("desktop-control-scripts-{id:016x}"));
        let path = script_in(&dir, "a.py", "one").unwrap();
        assert_eq!(script_in(&dir, "a.py", "one").unwrap(), path);
        std::fs::write(&path, "tampered").unwrap();
        assert_eq!(script_in(&dir, "a.py", "one").unwrap(), path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
        assert_ne!(script_in(&dir, "a.py", "two").unwrap(), path);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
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
    use crate::windows::{activity::ActivityWidget, cursor::AgentCursor};
    use anyhow::{bail, ensure};
    use serde_json::json;
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    const WORKER: &str = include_str!("../../native/windows/worker.ps1");

    // Desktop state (including UIA object identity) belongs to one MCP session.
    // A broken worker is discarded. Never retry a potentially mutating operation.
    #[derive(Default)]
    pub struct Desktop {
        worker: Option<Worker>,
        cursor: Option<AgentCursor>,
        activity: Option<ActivityWidget>,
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

        fn mark_pointer(&mut self) {
            self.cursor
                .get_or_insert_with(AgentCursor::start)
                .follow_pointer();
        }

        fn show_step(&mut self, agent: &str, app: &str, text: &str) {
            self.activity
                .get_or_insert_with(ActivityWidget::start)
                .show(agent, app, text);
        }

        fn finish_step(&mut self, ok: bool) {
            if let Some(activity) = &self.activity {
                activity.finish(ok);
            }
        }

        fn call(&mut self, method: &str, params: &V) -> Result<V> {
            // The agent should see the desktop, not its own cursor or widget.
            let desktop = method == "screenshot" && params["windowId"].is_null();
            if desktop && let Some(cursor) = &self.cursor {
                cursor.hide();
            }
            let _uncaptured = self
                .activity
                .as_ref()
                .filter(|_| desktop)
                .map(ActivityWidget::keep_out_of_captures);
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
                .arg(script("worker.ps1", WORKER)?)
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
