mod agent_docs;
mod device;
mod driver;
mod geometry;
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod linux;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod macos;
mod policy;
#[cfg(any(not(windows), test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod process;
mod protocol;
mod server;
#[cfg(test)]
mod tests;
mod validate;
#[cfg(windows)]
mod windows;

use anyhow::{Result, bail, ensure};
use device::{DeviceInput, Virtual};
use driver::{Desktop, Driver};
use policy::Policy;
use serde_json::json;

const HELP: &str = "\
desktop-control: native desktop control for any MCP client

Usage:
  desktop-control                         Serve MCP over stdin and stdout
  desktop-control --probe                 Print a desktop summary
  desktop-control --check                 Also take a small screenshot and check the native worker
  desktop-control --print-config          Print a registration for JSON based MCP clients
  desktop-control --install-agent-docs    Install instructions and the skill for Claude, Codex and Antigravity
  desktop-control --uninstall-agent-docs  Remove only the managed instructions and skill
  desktop-control --version

Options for the agent docs commands:
  --targets=<list>          claude, codex, antigravity, project or all (default: the first three)
  --project-dir=<path>      Folder for the project target (default: current folder)
  --all-t3-projects         Also cover every folder under ~/.t3/projects
  --t3-projects-dir=<path>  Use another folder with --all-t3-projects
  --exclude=<list>          Project folder names to skip with --all-t3-projects
  --dry-run                 Report changes without writing files";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, options)) = args.split_first() else {
        let policy = Policy::load()?;
        return if policy.driver_input {
            let desktop = DeviceInput::<_, Virtual>::new(Desktop::default());
            protocol::serve(desktop, policy)
        } else {
            protocol::serve(Desktop::default(), policy)
        };
    };
    if let mode @ ("--install-agent-docs" | "--uninstall-agent-docs") = command.as_str() {
        let options = agent_docs::Options::parse(options)?;
        let report = agent_docs::apply(mode == "--install-agent-docs", &options)?;
        println!("{report:#}");
        return Ok(());
    }
    ensure!(options.is_empty(), "Too many arguments. Use --help");
    match command.as_str() {
        #[cfg(windows)]
        device::native::RELEASE => device::native::release_when_orphaned()?,
        "--version" => println!("{}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" => println!("{HELP}"),
        "--print-config" | "--print-t3-config" => {
            let config = json!({"mcpServers":{"desktop-control":{
                "command":std::env::current_exe()?,"args":[],
                "env":{"COMPUTER_USE_FAILSAFE_CORNER":"true","COMPUTER_USE_MAX_WIDTH":"1280"}
            }}});
            println!("{config:#}");
        }
        mode @ ("--probe" | "--check") => {
            let mut desktop = Desktop::default();
            let status = desktop.call("getStatus", &json!({}))?;
            let mut summary = json!({"platform":status["platform"],"driverName":status["driverName"],
                "displays":status["displays"].as_array().map(Vec::len),"dpiAware":status["dpiAware"]});
            if mode == "--check" {
                let shot = desktop.call("screenshot", &json!({"maxWidth":640}))?;
                summary["capture"] = shot["mapping"].clone();
                #[cfg(windows)]
                desktop.check_worker()?;
            }
            if Policy::load()?.driver_input {
                let mut desktop = DeviceInput::<_, Virtual>::new(desktop);
                summary["input"] = json!(desktop.input_status());
            }
            println!("{summary:#}");
            ensure!(
                mode == "--probe" || summary["input"]["ready"] != false,
                "The input driver is not ready"
            );
        }
        _ => bail!("Unknown argument. Use --help"),
    }
    Ok(())
}
