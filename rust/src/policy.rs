use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::env;

pub struct Policy {
    pub dry: bool,
    pub max_steps: u64,
    pub width: u64,
    pub failsafe: bool,
    pub agent_cursor: bool,
    pub activity_widget: bool,
    /// Send input through a driver the user installed instead of the normal API.
    pub driver_input: bool,
    /// The tools to offer, or empty for all of them.
    pub tools: Vec<String>,
    pub allowed: Vec<String>,
    pub blocked: Vec<String>,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            dry: false,
            max_steps: 20,
            width: 1280,
            failsafe: false,
            agent_cursor: true,
            activity_widget: true,
            driver_input: false,
            tools: vec![],
            allowed: vec![],
            blocked: [
                "1password",
                "bitwarden",
                "keepass",
                "dashlane",
                "lastpass",
                "credentialuibroker",
            ]
            .map(String::from)
            .to_vec(),
        }
    }
}
/// A typo must not quietly leave the user with the other kind of input.
fn driver_input(value: Result<String, env::VarError>) -> Result<bool> {
    let value = match value {
        Err(env::VarError::NotPresent) => String::new(),
        value => value.context("COMPUTER_USE_INPUT is not valid text")?,
    };
    Ok(match value.trim().to_ascii_lowercase().as_str() {
        "" | "system" => false,
        "driver" => true,
        _ => bail!("COMPUTER_USE_INPUT must be \"system\" or \"driver\", not {value:?}"),
    })
}

impl Policy {
    pub fn load() -> Result<Self> {
        let mut p = Self::default();
        let flag = |name| {
            env::var(name).is_ok_and(|s| {
                matches!(
                    s.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
        };
        let off = |name| {
            env::var(name).is_ok_and(|s| {
                matches!(
                    s.trim().to_ascii_lowercase().as_str(),
                    "0" | "false" | "no" | "off"
                )
            })
        };
        let csv = |name| {
            env::var(name).ok().map(|s| {
                s.split(',')
                    .map(|x| x.trim().to_lowercase())
                    .filter(|x| !x.is_empty())
                    .collect()
            })
        };
        let num = |name| {
            env::var(name)
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
        };
        p.failsafe = flag("COMPUTER_USE_FAILSAFE_CORNER");
        p.agent_cursor = !off("COMPUTER_USE_AGENT_CURSOR");
        p.activity_widget = !off("COMPUTER_USE_ACTIVITY_WIDGET");
        p.dry = flag("COMPUTER_USE_DRY_RUN");
        p.max_steps = num("COMPUTER_USE_MAX_BATCH_STEPS")
            .unwrap_or(20)
            .clamp(1, 50);
        p.width = num("COMPUTER_USE_MAX_WIDTH")
            .unwrap_or(1280)
            .clamp(320, 3840);
        let tools: Vec<String> = csv("COMPUTER_USE_TOOLS").unwrap_or_default();
        let full = |t: &String| format!("computer_{}", t.trim_start_matches("computer_"));
        p.tools = tools.iter().map(full).collect();
        p.allowed = csv("COMPUTER_USE_ALLOWED_APPS").unwrap_or_default();
        p.blocked = csv("COMPUTER_USE_BLOCKED_APPS").unwrap_or(p.blocked);
        p.driver_input = driver_input(env::var("COMPUTER_USE_INPUT"))?;
        Ok(p)
    }
    pub fn offers(&self, tool: &str) -> bool {
        self.tools.is_empty() || self.tools.iter().any(|t| t == tool)
    }
    pub fn describe(&self) -> V {
        json!({"dryRun":self.dry,"failsafeCorner":self.failsafe,"maxBatchSteps":self.max_steps,
            "allowedApps":self.allowed,"blockedApps":self.blocked,"defaultMaxWidth":self.width})
    }
    pub fn cursor(&self, cursor: &V) -> Result<()> {
        if self.failsafe {
            ensure!(
                cursor["x"].as_i64().is_some_and(|x| x > 2)
                    || cursor["y"].as_i64().is_some_and(|y| y > 2),
                "Emergency failsafe: move the pointer away from the top left"
            );
        }
        Ok(())
    }
    pub fn target(&self, w: &V) -> Result<()> {
        ensure!(w["id"].is_string(), "No target window");
        self.check_names(
            w["processName"].as_str().unwrap_or(""),
            w["title"].as_str().unwrap_or(""),
        )
    }
    /// Content drawn by another process inside an allowed window needs no
    /// allowlist entry of its own, but a blocked app stays blocked there.
    pub fn hosted(&self, process: &str) -> Result<()> {
        let name = process.to_lowercase();
        ensure!(
            !self.blocked.iter().any(|p| name.contains(p)),
            "Blocked by app policy"
        );
        Ok(())
    }
    pub fn check_names(&self, process: &str, title: &str) -> Result<()> {
        let (name, title) = (process.to_lowercase(), title.to_lowercase());
        let matches = |p: &String| name.contains(p) || title.contains(p);
        ensure!(!self.blocked.iter().any(matches), "Blocked by app policy");
        ensure!(
            self.allowed.is_empty() || self.allowed.iter().any(matches),
            "App not in COMPUTER_USE_ALLOWED_APPS"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_input_is_off_unless_named_exactly() {
        assert!(!Policy::default().driver_input);
        for (value, expected) in [("", false), ("system", false), (" Driver ", true)] {
            assert_eq!(driver_input(Ok(value.into())).unwrap(), expected);
        }
        assert!(!driver_input(Err(env::VarError::NotPresent)).unwrap());
        for value in ["true", "1", "drivers"] {
            assert!(driver_input(Ok(value.into())).is_err());
        }
        assert!(driver_input(Err(env::VarError::NotUnicode("driver".into()))).is_err());
    }
}
