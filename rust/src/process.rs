//! Short-lived platform tools for macOS and Linux. Stdout belongs to MCP, so no
//! child may ever inherit it.
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value as V;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(20);

pub fn has(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|dirs| std::env::split_paths(&dirs).any(|dir| dir.join(name).is_file()))
}

fn spawn(cmd: &mut Command) -> Result<Child> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    cmd.spawn().map_err(|e| match e.kind() {
        ErrorKind::NotFound => anyhow::anyhow!("Required tool '{name}' is not installed"),
        _ => anyhow::anyhow!("Could not start '{name}': {e}"),
    })
}

fn wait(child: &mut Child, name: &str) -> Result<ExitStatus> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("'{name}' timed out. Inspect the current state before retrying");
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn feed(child: &mut Child, input: &str) {
    if let Some(mut pipe) = child.stdin.take() {
        let bytes = input.as_bytes().to_vec();
        // A tool that exits early closes the pipe. Its exit status says why.
        std::thread::spawn(move || pipe.write_all(&bytes));
    }
}

/// Run a tool to completion and return its stdout. Pass sensitive text through
/// `input`, never through arguments that other processes can read.
pub fn run<S: AsRef<str>>(name: &str, args: &[S], input: Option<&str>) -> Result<String> {
    let mut child = spawn(
        Command::new(name)
            .args(args.iter().map(AsRef::as_ref))
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )?;
    if let Some(text) = input {
        feed(&mut child, text);
    }
    // Drain both pipes while waiting so a chatty tool cannot fill one and stall.
    fn drain(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        })
    }
    let out = drain(child.stdout.take().unwrap());
    let err = drain(child.stderr.take().unwrap());
    let status = wait(&mut child, name)?;
    let text = |t: std::thread::JoinHandle<Vec<u8>>| {
        String::from_utf8_lossy(&t.join().unwrap_or_default()).into_owned()
    };
    if !status.success() {
        let detail: String = text(err).trim().chars().take(500).collect();
        bail!(
            "{}",
            if detail.is_empty() {
                format!("'{name}' failed ({status})")
            } else {
                detail
            }
        );
    }
    Ok(text(out))
}

/// For tools such as xclip that keep serving from a forked child. Waiting for
/// that child to close its pipes would block until the selection changes.
pub fn run_detached<S: AsRef<str>>(name: &str, args: &[S], input: &str) -> Result<()> {
    let mut child = spawn(
        Command::new(name)
            .args(args.iter().map(AsRef::as_ref))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )?;
    feed(&mut child, input);
    let status = wait(&mut child, name)?;
    ensure!(status.success(), "'{name}' failed ({status})");
    Ok(())
}

/// Start an application that outlives this session and return its process ID.
pub fn launch<S: AsRef<str>>(target: &str, args: &[S]) -> Result<u32> {
    let mut child = spawn(
        Command::new(target)
            .args(args.iter().map(AsRef::as_ref))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )?;
    let pid = child.id();
    // Reap it if it exits while the server is still running.
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

/// Send one JSON request to a helper script and parse its JSON reply.
pub fn helper(interpreter: &str, (name, source): (&str, &str), request: &V) -> Result<V> {
    let path = crate::driver::script(name, source)?;
    let out = run(
        interpreter,
        &[path.to_string_lossy()],
        Some(&request.to_string()),
    )?;
    serde_json::from_str(&out).context("Unreadable native helper reply. Inspect before retrying")
}

/// A private directory for screenshots, removed on success and on every error.
pub struct TempDir(PathBuf);
impl TempDir {
    pub fn new() -> Result<Self> {
        let id = getrandom::u64().map_err(|_| anyhow::anyhow!("No system randomness"))?;
        let path = std::env::temp_dir().join(format!("desktop-control-{id:016x}"));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
            .create(&path)
            .context("Could not create a temporary folder")?;
        Ok(Self(path))
    }
    pub fn file(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
    pub fn read_base64(&self, file: &str) -> Result<String> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        Ok(STANDARD.encode(std::fs::read(Path::new(file))?))
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn returns_output_and_reports_failures() {
        // Larger than a pipe buffer in both directions.
        let long = "T3 \u{2713}\n".repeat(50_000);
        assert_eq!(run::<&str>("cat", &[], Some(&long)).unwrap(), long);
        let failed = run("sh", &["-c", "echo why >&2; exit 3"], None).unwrap_err();
        assert_eq!(failed.to_string(), "why");
        let missing = run::<&str>("no-such-desktop-tool", &[], None).unwrap_err();
        assert!(missing.to_string().contains("not installed"));
        assert!(has("sh") && !has("no-such-desktop-tool"));
    }

    #[test]
    fn detached_tools_do_not_wait_for_a_forked_child() {
        let start = Instant::now();
        run_detached("sh", &["-c", "cat >/dev/null; sleep 5 &"], "text").unwrap();
        assert!(start.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn removes_temporary_files() {
        let dir = TempDir::new().unwrap();
        let file = dir.file("a");
        std::fs::write(&file, "abc").unwrap();
        assert_eq!(dir.read_base64(&file).unwrap(), "YWJj");
        drop(dir);
        assert!(!Path::new(&file).exists());
    }
}
