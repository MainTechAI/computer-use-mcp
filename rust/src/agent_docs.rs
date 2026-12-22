//! Install or remove the managed instructions and skill for each agent CLI.
//! This repository's own AGENTS.md and SKILL.md are the source for both.
use anyhow::{Context, Result, bail};
use serde_json::{Value as V, json};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const START: &str = "<!-- computer-use-mcp:start -->";
const END: &str = "<!-- computer-use-mcp:end -->";
const SKILL_DIR: &str = "skills/computer-use/SKILL.md";
const TARGETS: [&str; 4] = ["claude", "codex", "antigravity", "project"];

#[derive(Default)]
pub struct Options {
    pub home: PathBuf,
    pub targets: Vec<&'static str>,
    pub project: PathBuf,
    /// Also cover every project folder in this directory.
    pub all_projects: Option<PathBuf>,
    pub exclude: Vec<String>,
    pub dry_run: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self> {
        let home = std::env::home_dir().context("No home folder")?;
        let mut o = Self {
            targets: TARGETS[..3].to_vec(),
            project: std::env::current_dir()?,
            home,
            ..Self::default()
        };
        let (mut all, mut projects) = (false, o.home.join(".t3").join("projects"));
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (arg.as_str(), None),
            };
            let flag = matches!(name, "--dry-run" | "--all-t3-projects");
            if flag && inline.is_some() {
                bail!("{name} takes no value");
            }
            let mut value = || {
                inline
                    .clone()
                    .or_else(|| args.next().cloned())
                    .filter(|v| !v.starts_with("--"))
                    .with_context(|| format!("{name} needs a value"))
            };
            match name {
                "--dry-run" => o.dry_run = true,
                "--all-t3-projects" => all = true,
                "--targets" => o.targets = parse_targets(&value()?)?,
                "--project-dir" => o.project = std::path::absolute(value()?)?,
                "--t3-projects-dir" => projects = std::path::absolute(value()?)?,
                "--exclude" => o.exclude = csv(&value()?),
                _ => bail!("Unknown option {name}. Use --help"),
            }
        }
        o.all_projects = all.then_some(projects);
        Ok(o)
    }
}

fn csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_targets(raw: &str) -> Result<Vec<&'static str>> {
    let names = csv(raw);
    if names.iter().any(|n| n == "all") {
        return Ok(TARGETS.to_vec());
    }
    let mut out = Vec::new();
    for name in names {
        let target = TARGETS.into_iter().find(|t| *t == name).with_context(|| {
            format!(
                "Unknown target \"{name}\". Use {} or all",
                TARGETS.join(", ")
            )
        })?;
        if !out.contains(&target) {
            out.push(target);
        }
    }
    Ok(if out.is_empty() {
        TARGETS[..3].to_vec()
    } else {
        out
    })
}

// A Windows checkout may use CRLF. Always install LF.
fn skill() -> String {
    include_str!("../../.agents/skills/computer-use/SKILL.md").replace("\r\n", "\n")
}
fn block() -> String {
    let source = include_str!("../../AGENTS.md").replace("\r\n", "\n");
    let (start, end) = managed(&source).expect("AGENTS.md has a managed block");
    source[start..end].to_string()
}

/// Byte range of the managed block, including both markers.
fn managed(text: &str) -> Option<(usize, usize)> {
    let (start, end) = (text.find(START)?, text.find(END)?);
    (end > start).then_some((start, end + END.len()))
}

fn newline(mut text: String) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn upsert(existing: &str, block: &str) -> String {
    newline(match managed(existing) {
        Some((start, end)) => format!("{}{block}{}", &existing[..start], &existing[end..]),
        None if existing.trim().is_empty() => block.into(),
        None => format!("{}\n\n{block}", existing.trim_end()),
    })
}

/// The text without the managed block, or None if there is no block to remove.
/// An empty result means the file held nothing else.
fn remove(existing: &str) -> Option<String> {
    let (start, end) = managed(existing)?;
    let blank = [' ', '\t'];
    let before = &existing[..start];
    let before = before.strip_suffix('\n').unwrap_or(before);
    let before = before.strip_suffix('\r').unwrap_or(before);
    let before = before.trim_end_matches(blank);
    let after = &existing[end..];
    let after = after.strip_prefix('\r').unwrap_or(after);
    let after = after.strip_prefix('\n').unwrap_or(after);
    let after = after.trim_start_matches(blank);
    Some(match (before.trim(), after.trim()) {
        ("", "") => String::new(),
        ("", _) => newline(after.into()),
        (_, "") => newline(before.into()),
        _ => newline(format!("{before}\n\n{after}")),
    })
}

struct Item {
    target: &'static str,
    skill: bool,
    path: PathBuf,
}

fn plan(o: &Options) -> Result<Vec<Item>> {
    let mut items: Vec<Item> = Vec::new();
    let mut add = |target, skill, path: PathBuf| {
        if !items.iter().any(|i| i.path == path) {
            items.push(Item {
                target,
                skill,
                path,
            });
        }
    };
    let mut roots = Vec::new();
    for target in &o.targets {
        let (dir, files): (_, &[&str]) = match *target {
            "claude" => (".claude", &["CLAUDE.md"]),
            "codex" => (".codex", &["AGENTS.md"]),
            "antigravity" => (".gemini", &["GEMINI.md", "config/GEMINI.md"]),
            _ => {
                roots.push(o.project.clone());
                continue;
            }
        };
        let dir = o.home.join(dir);
        for file in files {
            add(target, false, dir.join(file));
        }
        let skills = if *target == "antigravity" {
            dir.join("config")
        } else {
            dir
        };
        add(target, true, skills.join(SKILL_DIR));
    }
    if let Some(dir) = &o.all_projects {
        roots.extend(project_dirs(dir, &o.exclude)?);
    }
    for root in roots {
        add("project", false, root.join("AGENTS.md"));
        add("project", false, root.join("CLAUDE.md"));
        add("project", true, root.join(".agents").join(SKILL_DIR));
    }
    Ok(items)
}

fn project_dirs(dir: &Path, exclude: &[String]) -> Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        other => other.with_context(|| format!("Cannot read {}", dir.display()))?,
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if entry.file_type()?.is_dir() && !name.starts_with('.') && !exclude.contains(&name) {
            out.push(entry.path());
        }
    }
    out.sort();
    Ok(out)
}

pub fn apply(install: bool, o: &Options) -> Result<V> {
    let (block, skill) = (block(), skill());
    let mut operations = Vec::new();
    for item in plan(o)? {
        let path = &item.path;
        let context = || format!("Cannot update {}", path.display());
        let existing = match std::fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e).with_context(context),
        };
        // None leaves the file alone. An empty string deletes it.
        let next = match (install, item.skill, existing.as_deref()) {
            (true, true, _) => Some(skill.clone()),
            (true, false, old) => Some(upsert(old.unwrap_or(""), &block)),
            (false, _, None) => None,
            (false, true, _) => Some(String::new()),
            (false, false, Some(old)) => remove(old),
        };
        let action = match &next {
            None if existing.is_none() => "skipped",
            None => "unchanged",
            Some(text) if Some(text) == existing.as_ref() => "unchanged",
            Some(text) if text.is_empty() => "removed",
            Some(_) if existing.is_none() => "created",
            Some(_) => "updated",
        };
        if !o.dry_run {
            let folder = path.parent().context("Missing parent folder")?;
            match (action, next) {
                ("created" | "updated", Some(text)) => {
                    std::fs::create_dir_all(folder).with_context(context)?;
                    std::fs::write(path, text).with_context(context)?;
                }
                ("removed", _) => {
                    std::fs::remove_file(path).with_context(context)?;
                    if item.skill {
                        // Fails, as intended, if the user keeps other files here.
                        let _ = std::fs::remove_dir(folder);
                    }
                }
                _ => {}
            }
        }
        operations.push(json!({"target":item.target,"path":path,"action":action,
            "kind":if item.skill { "skill" } else { "instructions" }}));
    }
    Ok(json!({"mode":if install { "install" } else { "uninstall" },
        "dryRun":o.dry_run,"targets":o.targets,"operations":operations}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let name = format!("desktop-control-docs-{:016x}", getrandom::u64().unwrap());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn action<'a>(report: &'a V, path: &Path) -> &'a str {
        report["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["path"] == json!(path))
            .unwrap()["action"]
            .as_str()
            .unwrap()
    }
    fn all(report: &V, action: &str) -> bool {
        let list = report["operations"].as_array().unwrap();
        list.iter().all(|o| o["action"] == action)
    }

    #[test]
    fn replaces_and_removes_only_the_managed_block() {
        let mine = "# My rules\n\nAlways write tests.\n";
        let old = format!("{mine}\n{START}\n- **Server name:** `computer-use`\n{END}\n");
        let updated = upsert(&old, &block());
        assert_eq!(updated, upsert(mine, &block()));
        assert!(updated.contains("- **Server name:** `desktop-control`"));
        assert_eq!(updated.matches(START).count(), 1);
        assert_eq!(upsert(&updated, &block()), updated);
        assert_eq!(remove(&updated).as_deref(), Some(mine));
        assert_eq!(remove(mine), None);
        assert_eq!(remove(&upsert("", &block())).as_deref(), Some(""));
        let middle = format!("top\r\n{}\r\nbottom\r\n", block());
        assert_eq!(remove(&middle).as_deref(), Some("top\n\nbottom\r\n"));
    }

    #[test]
    fn installs_idempotently_and_uninstalls_cleanly() {
        let (home, project) = (Dir::new(), Dir::new());
        let claude = home.0.join(".claude").join("CLAUDE.md");
        fs::create_dir(claude.parent().unwrap()).unwrap();
        fs::write(&claude, "# Existing\n").unwrap();
        let mut o = Options {
            home: home.0.clone(),
            project: project.0.clone(),
            targets: parse_targets("all").unwrap(),
            dry_run: true,
            ..Options::default()
        };
        apply(true, &o).unwrap();
        assert_eq!(fs::read_to_string(&claude).unwrap(), "# Existing\n");
        o.dry_run = false;
        let first = apply(true, &o).unwrap();
        assert_eq!(first["operations"].as_array().unwrap().len(), 10);
        assert_eq!(action(&first, &claude), "updated");
        let codex = home.0.join(".codex").join("AGENTS.md");
        assert_eq!(action(&first, &codex), "created");
        let skill_file = home.0.join(".claude").join(SKILL_DIR);
        assert!(
            fs::read_to_string(&skill_file)
                .unwrap()
                .starts_with("---\nname: computer-use\n")
        );
        assert!(all(&apply(true, &o).unwrap(), "unchanged"));

        let removed = apply(false, &o).unwrap();
        assert_eq!(action(&removed, &claude), "updated");
        assert_eq!(fs::read_to_string(&claude).unwrap(), "# Existing\n");
        assert!(!codex.exists() && !skill_file.parent().unwrap().exists());
    }

    #[test]
    fn covers_t3_projects_except_hidden_and_excluded() {
        let home = Dir::new();
        let projects = home.0.join("projects");
        for name in ["alpha", "beta", "skip-me", ".hidden"] {
            fs::create_dir_all(projects.join(name)).unwrap();
        }
        let o = Options {
            home: home.0.clone(),
            all_projects: Some(projects.clone()),
            exclude: csv("Skip-Me"),
            ..Options::default()
        };
        let report = apply(true, &o).unwrap();
        assert_eq!(report["operations"].as_array().unwrap().len(), 6);
        assert!(projects.join("alpha").join("AGENTS.md").exists());
        assert!(!projects.join("skip-me").join("AGENTS.md").exists());
        assert!(!projects.join(".hidden").join("AGENTS.md").exists());
        assert!(all(&apply(false, &o).unwrap(), "removed"));
    }

    #[test]
    fn parses_options_strictly() {
        let parse =
            |args: &[&str]| Options::parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&[]).unwrap().targets, TARGETS[..3]);
        let o = parse(&["--targets", "codex,claude", "--dry-run", "--exclude=A, b"]).unwrap();
        assert_eq!(o.targets, ["codex", "claude"]);
        assert_eq!(o.exclude, ["a", "b"]);
        assert!(o.dry_run && o.all_projects.is_none());
        for bad in [
            &["--targets=claude,nope"][..],
            &["--targets"],
            &["--dryrun"],
            &["--dry-run=no"],
            &["--targets", "--dry-run"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}
