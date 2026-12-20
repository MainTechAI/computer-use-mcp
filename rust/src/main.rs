mod driver;
mod geometry;
mod policy;
mod protocol;
mod server;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;

use anyhow::{Result, bail};
use driver::{Desktop, Driver};
use serde_json::json;

fn main() -> Result<()> {
    let mut desktop = Desktop::default();
    match std::env::args().nth(1).as_deref() {
        None => protocol::serve(desktop)?,
        Some("--version") => println!("{}", env!("CARGO_PKG_VERSION")),
        Some("--print-t3-config") => {
            let config = json!({"mcpServers":{"desktop-control":{
                "command":std::env::current_exe()?,"args":[],
                "env":{"COMPUTER_USE_FAILSAFE_CORNER":"true","COMPUTER_USE_MAX_WIDTH":"1280"}
            }}});
            println!("{config:#}");
        }
        Some(mode @ ("--probe" | "--check")) => {
            let status = desktop.call("getStatus", &json!({}))?;
            let mut summary = json!({"platform":status["platform"],"driverName":status["driverName"],
                "displays":status["displays"].as_array().map(Vec::len),"dpiAware":status["dpiAware"]});
            if mode == "--check" {
                let shot = desktop.call("screenshot", &json!({"maxWidth":640}))?;
                summary["capture"] = shot["mapping"].clone();
                #[cfg(windows)]
                desktop.check_worker()?;
            }
            println!("{summary:#}");
        }
        Some("--help" | "-h") => println!(
            "desktop-control [--version | --probe | --check | --print-t3-config]\nWith no arguments, serve MCP over stdio."
        ),
        _ => bail!("Unknown argument. Use --help"),
    }
    Ok(())
}
