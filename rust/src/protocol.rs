use crate::{
    driver::Driver,
    policy::Policy,
    server::{Session, background::REFS, message},
    validate::Arguments,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value as V, json};
use std::io::{self, BufRead, Read, Write};

/// Sent to every client on connection, so agents need no extra setup. It names
/// only the tools that are offered.
fn instructions(policy: &Policy) -> String {
    let offered = |tools: &[&'static str]| -> Vec<&'static str> {
        let tools = tools.iter().copied();
        tools.filter(|t| policy.offers(t)).collect()
    };
    let mut lines = vec![
        "See and operate native desktop apps on this computer. Prefer dedicated browser or mobile tools when the client has them.".to_owned(),
    ];
    if offered(&["computer_windows", "computer_background"]).len() == 2 {
        lines.push("To act in one window while the user keeps working: computer_windows list, computer_background inspect, then act by ref and read changes.".into());
    }
    let pointer = offered(&["computer_mouse", "computer_batch"]).join(" or ");
    let input = offered(&["computer_mouse", "computer_keyboard", "computer_batch"]).join(" or ");
    if policy.offers("computer_screenshot") && !pointer.is_empty() {
        lines.push(format!("Otherwise take a computer_screenshot and pass its (x, y) coordinates to {pointer}. This moves the user's own pointer, so ask before switching to it from background control."));
    } else if !input.is_empty() {
        lines.push(format!("Using {input} takes over the user's own pointer or keyboard, so ask before switching to it from background control."));
    }
    lines.push("Never enter credentials. Confirm with the user before purchases, sending messages, deleting data or changing security settings. Check the current state before repeating an action that failed.".into());
    lines.join("\n")
}

pub struct Protocol<D> {
    session: Session<D>,
    tools: V,
    instructions: String,
    validators: Vec<Arguments>,
}
fn error(id: &V, code: i32, message: &str) -> V {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

pub(crate) fn recovery(message: &str) -> V {
    // The names of an app's controls must not decide which error this is.
    let (message, refs) = match message.split_once(REFS) {
        Some((message, _)) => (message, true),
        None => (message, false),
    };
    let lower = message.to_lowercase();
    let (code, mut hint) = if lower.starts_with("invalid ")
        || lower.starts_with("only ")
        || lower.starts_with("missing ")
    {
        (
            "invalid_arguments",
            "Check the tool schema and required fields.",
        )
    } else if lower.contains("failsafe")
        || lower.contains("app policy")
        || lower.contains("allowed_apps")
    {
        ("policy_denied", "Stop and check the safety policy.")
    } else if lower.contains("ai input") {
        (
            "input_driver_failed",
            "Tell the user. Only they can install, fix or turn off AI input.",
        )
    } else if lower.contains("occluded") {
        (
            "window_occluded",
            "Inspect this window using computer_background.",
        )
    } else if lower.contains("captured window") || lower.contains("focus changed") {
        ("stale_capture", "Take a fresh computer_screenshot.")
    } else if lower.contains("minimized") {
        (
            "window_minimized",
            "Restore the window with permission before continuing.",
        )
    } else if lower.starts_with("no matching window") || lower.starts_with("window changed") {
        (
            "window_unavailable",
            "Use computer_windows list to choose a current window ID.",
        )
    } else if lower.contains("unsupported by this control") {
        (
            "unsupported_action",
            "Use an action listed in brackets for this ref.",
        )
    } else if lower.contains("ref expired")
        || lower.contains("unknown ref")
        || lower.contains("background inspection")
        || lower.contains("last inspection")
        || lower.contains("stale")
    {
        (
            "stale_ref",
            "Run computer_background inspect on this window again.",
        )
    } else {
        (
            "operation_failed",
            "Inspect the current state before retrying any action.",
        )
    };
    if refs {
        hint = "Repeat the action with a ref from the list.";
    }
    json!({"code":code,"hint":hint})
}

impl<D: Driver> Protocol<D> {
    pub fn new(driver: D, policy: Policy) -> Result<Self> {
        let mut tools: V = serde_json::from_str(include_str!("../tools.json"))?;
        let list = tools.as_array_mut().unwrap();
        let names: Vec<_> = list.iter().filter_map(|t| t["name"].as_str()).collect();
        for tool in &policy.tools {
            ensure!(
                names.contains(&tool.as_str()),
                "COMPUTER_USE_TOOLS names an unknown tool, {tool:?}. Choose from {}",
                names.join(", ")
            );
        }
        list.retain(|t| policy.offers(t["name"].as_str().unwrap()));
        let mut validators = vec![];
        for tool in list {
            if !policy.offers("computer_screenshot")
                && let Some(fields) = tool["inputSchema"]["properties"].as_object_mut()
            {
                fields.remove("screenshotAfter");
                fields.remove("afterDelayMs");
            }
            if tool["name"] == "computer_batch" {
                tool["inputSchema"]["properties"]["steps"]["maxItems"] = policy.max_steps.into();
                tool["description"] = tool["description"]
                    .as_str()
                    .unwrap()
                    .replace("up to 20", &format!("up to {}", policy.max_steps))
                    .into();
            }
            // Validate exactly the fields forwarded to native workers. Reject
            // unknown fields, including those nested inside a batch variant.
            let mut schema = tool["inputSchema"].clone();
            schema["additionalProperties"] = false.into();
            if let Some(variants) = schema
                .pointer_mut("/properties/steps/items/oneOf")
                .and_then(V::as_array_mut)
            {
                for v in variants {
                    v["additionalProperties"] = false.into();
                }
            }
            validators.push(Arguments::new(schema)?);
        }
        Ok(Self {
            tools,
            instructions: instructions(&policy),
            validators,
            session: Session::new(driver, policy),
        })
    }

    fn call(&mut self, params: &V) -> Result<V> {
        let name = params["name"].as_str().context("Expected tool name")?;
        let i = self
            .tools
            .as_array()
            .unwrap()
            .iter()
            .position(|t| t["name"] == name)
            .context("Unknown tool")?;
        let mut args = params["arguments"].clone();
        if args.is_null() {
            args = json!({});
        }
        self.validators[i].tidy(&mut args);
        // The natural guess for an action called setValue.
        if args["action"] == "setValue"
            && args["text"].is_null()
            && let Some(value) = args.as_object_mut().and_then(|a| a.remove("value"))
        {
            args["text"] = value;
            self.validators[i].tidy(&mut args);
        }
        if let Some(problem) = self.validators[i].problem(&args) {
            anyhow::bail!("Invalid {name} arguments at {problem}");
        }
        self.session.call(name, &args)
    }

    pub fn handle(&mut self, req: V) -> Option<V> {
        let id = &req["id"];
        if req["jsonrpc"] != "2.0" || !req["method"].is_string() {
            return Some(error(id, -32600, "Invalid request"));
        }
        req.get("id")?; // Notifications have no reply.
        let params = &req["params"];
        let result = match req["method"].as_str()? {
            "initialize" => {
                self.session.connected(&params["clientInfo"]);
                let version = params["protocolVersion"]
                    .as_str()
                    .filter(|v| matches!(*v, "2024-11-05" | "2025-03-26" | "2025-06-18"))
                    .unwrap_or("2025-11-25");
                json!({"protocolVersion":version,"capabilities":{"tools":{}},
                    "serverInfo":{"name":"desktop-control","version":env!("CARGO_PKG_VERSION")},
                    "instructions":self.instructions})
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools":self.tools}),
            "tools/call" => self.call(params).unwrap_or_else(|e| {
                // Some clients show the agent only the text, so repeat the hint there.
                let error = recovery(&e.to_string());
                let (code, hint) = (error["code"].as_str(), error["hint"].as_str());
                let mut m = message(format!(
                    "Error: {e}\nRecovery ({}): {}",
                    code.unwrap_or_default(),
                    hint.unwrap_or_default()
                ));
                m["isError"] = true.into();
                m["structuredContent"] = json!({"error":error});
                m
            }),
            _ => return Some(error(id, -32601, "Method not found")),
        };
        let mut response = json!({"jsonrpc":"2.0","id":id});
        response["result"] = result;
        Some(response)
    }
}

pub fn serve(driver: impl Driver, policy: Policy) -> Result<()> {
    let mut protocol = Protocol::new(driver, policy)?;
    let mut input = io::stdin().lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut line = Vec::new();
    const LIMIT: u64 = 8 * 1024 * 1024;
    loop {
        line.clear();
        let n = input
            .by_ref()
            .take(LIMIT + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        ensure!(n as u64 <= LIMIT, "MCP request exceeds 8 MiB");
        let reply = match serde_json::from_slice(&line) {
            Ok(req) => protocol.handle(req),
            Err(_) => Some(error(&V::Null, -32700, "Parse error")),
        };
        if let Some(value) = reply {
            serde_json::to_writer(&mut output, &value)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}
