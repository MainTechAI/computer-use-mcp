//! A minimal MCP client for the built executable.
pub mod inspect;
use serde_json::{Value as V, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub const BIN: &str = env!("CARGO_BIN_EXE_desktop-control");

pub struct Client {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    id: u64,
}

impl Client {
    pub fn start(dry_run: bool) -> Self {
        let mut child = Command::new(BIN)
            .env("COMPUTER_USE_DRY_RUN", dry_run.to_string())
            .env("COMPUTER_USE_MAX_BATCH_STEPS", "20")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut client = Self {
            child,
            input,
            output,
            id: 0,
        };
        let hello = client.request(
            "initialize",
            json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}),
        );
        assert_eq!(hello["protocolVersion"], "2025-06-18");
        assert_eq!(hello["serverInfo"]["name"], "desktop-control");
        assert!(
            hello["instructions"]
                .as_str()
                .unwrap()
                .contains("computer_background")
        );
        client.send(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        client
    }

    #[allow(dead_code)] // Not every test binary uses it.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    fn send(&mut self, message: &V) {
        writeln!(self.input.as_mut().unwrap(), "{message}").unwrap();
    }

    pub fn request(&mut self, method: &str, params: V) -> V {
        self.id += 1;
        let id = self.id;
        self.send(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let mut reply: V = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id, "{reply}");
        reply["result"].take()
    }

    /// The raw tool result, which may be an error.
    pub fn tool(&mut self, name: &str, args: V) -> V {
        self.request(
            "tools/call",
            json!({"name":format!("computer_{name}"),"arguments":args}),
        )
    }

    pub fn text(&mut self, name: &str, args: V) -> String {
        let result = self.tool(name, args);
        let text = result["content"][0]["text"].as_str().unwrap();
        assert_ne!(result["isError"], true, "{name}: {text}");
        text.into()
    }

    /// Inspect a window and parse the listing.
    #[allow(dead_code)] // Not every test binary uses it.
    pub fn inspect(&mut self, mut args: V) -> V {
        args["action"] = "inspect".into();
        inspect::parse(&self.text("background", args))
    }

    pub fn data(&mut self, name: &str, args: V) -> V {
        serde_json::from_str(&self.text(name, args)).unwrap()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // End of input is the normal way for a client to stop the server.
        self.input.take();
        let _ = self.child.wait();
    }
}
