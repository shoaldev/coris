//! The sandbox Claude Code and Codex run their commands in (`092`): what
//! Coris wants of it for a session, what the session says about it, and what
//! a request of the agent means for it. How each agent is told is in `acp.rs`
//! and `process.rs`; the decision on a request in `permissions.rs`.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::permissions::Level;

pub(crate) const CLAUDE: &str = "claude-code";
pub(crate) const CODEX: &str = "codex";

/// The mode of Codex whose commands ask the user before they leave.
pub const CODEX_ASKS: &str = "workspace-write";
const CODEX_READS: &str = "read-only";
const CODEX_FULL: &str = "agent-full-access";

/// Whether a session's commands are to run in the sandbox.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Wanted {
    /// Not turned on: the agent does as it always did.
    #[default]
    No,
    /// Not in Coris, but in the user's own settings of Claude Code: it stays
    /// on, with the addresses and folders written there.
    Own,
    On,
    /// The user turned it off for this session.
    Off,
}

/// What Coris wants for a session when it opens (data-model.md). Another one:
/// the session is opened again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wish {
    pub wanted: Wanted,
    /// "Use the network" with the mode applied.
    pub network: Level,
    /// The folder brings settings that loosen the sandbox of Claude Code:
    /// they do not count, and no command can ask to leave.
    pub locked: bool,
    /// Commands the user's own settings of Claude Code leave out of it.
    pub excluded: Vec<String>,
    /// Which files are secret (`093`), whether or not the sandbox is on.
    pub secrets: crate::secrets::Names,
    /// Those the user let the session's commands read.
    pub opened: Vec<PathBuf>,
}

impl Default for Wish {
    fn default() -> Self {
        Wish {
            wanted: Wanted::No,
            network: Level::Ask,
            locked: false,
            excluded: Vec::new(),
            secrets: crate::secrets::Names::default(),
            opened: Vec::new(),
        }
    }
}

impl Wish {
    /// Commands run in it, unless they ask to leave.
    pub fn is_on(&self) -> bool {
        matches!(self.wanted, Wanted::Own | Wanted::On)
    }

    /// Where a command of `agent` runs. In doubt it is not in the sandbox.
    pub(crate) fn reach(&self, agent: &str, asked: &Asked) -> Reach {
        match agent {
            _ if !self.is_on() => Reach::Open,
            // In its sandboxed modes Codex asks only for what cannot run
            // there, and nothing tells such a request apart.
            CODEX => Reach::Leaves,
            CLAUDE if asked.leaves => Reach::Leaves,
            CLAUDE if self.excluded.is_empty() => Reach::Inside,
            _ => Reach::Open,
        }
    }
}

/// Where the command of a request runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    /// Without a sandbox, or Coris does not know of one.
    #[default]
    Open,
    Inside,
    /// It is to run outside, this once.
    Leaves,
}

/// What a call's input says about the sandbox.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub leaves: bool,
    /// The addresses it reaches for.
    pub hosts: Vec<String>,
    /// The request is about the address, not about a command.
    pub address: bool,
    /// What the agent says of a command that leaves.
    pub says: Option<String>,
}

/// The tool under which Claude Code asks for an address.
const NETWORK_TOOL: &str = "SandboxNetworkAccess";

impl Asked {
    pub(crate) fn read(tool: Option<&str>, input: Option<&Value>) -> Self {
        let Some(input) = input else {
            return Asked::default();
        };
        let host = input.get("host").and_then(Value::as_str);
        // A later message of the call may leave its name out.
        let alone = input.as_object().is_some_and(|o| o.len() == 1);
        if let Some(host) = host.filter(|_| tool.map_or(alone, |t| t == NETWORK_TOOL)) {
            return Asked {
                hosts: vec![host.to_owned()],
                address: true,
                ..Asked::default()
            };
        }
        let hosts = input.get("allowed_domains").and_then(Value::as_array);
        let leaves = input.get("dangerouslyDisableSandbox") == Some(&Value::Bool(true));
        let says = input.get("description").and_then(Value::as_str);
        Asked {
            leaves,
            says: says
                .map(crate::one_line)
                .filter(|s| leaves && !s.is_empty()),
            hosts: hosts
                .into_iter()
                .flatten()
                .map(|h| h.as_str().map_or_else(|| h.to_string(), str::to_owned))
                .collect(),
            address: false,
        }
    }
}

/// What a session shows about its sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sandbox {
    /// Coris did not turn it on, and the agent uses none of its own.
    NotAsked,
    On,
    /// The agent's own, which it may let commands out of by itself.
    Own,
    /// The user turned it off, or picked a mode without one.
    Off,
    /// It cannot start: what is missing, in a few words.
    Missing(String),
    /// This agent has none, or this system.
    Absent,
}

/// The state of a session of `agent` in `mode`.
pub fn state(agent: &str, wish: &Wish, mode: Option<&str>, missing: Option<&str>) -> Sandbox {
    if !has_one(agent) {
        return match wish.wanted {
            Wanted::No => Sandbox::NotAsked,
            _ => Sandbox::Absent,
        };
    }
    if let Some(missing) = missing.filter(|_| wish.is_on()) {
        return Sandbox::Missing(missing.to_owned());
    }
    match (agent, wish.wanted) {
        (CODEX, Wanted::Off) => Sandbox::Off,
        (CODEX, wanted) => match mode {
            Some(CODEX_ASKS | CODEX_READS) if wanted == Wanted::On => Sandbox::On,
            Some(CODEX_FULL) if wanted == Wanted::On => Sandbox::Off,
            Some(CODEX_FULL) => Sandbox::NotAsked,
            // The mode is set as soon as the session is open.
            None if wanted == Wanted::On => Sandbox::On,
            None => Sandbox::NotAsked,
            _ => Sandbox::Own,
        },
        (_, Wanted::No) => Sandbox::NotAsked,
        (_, Wanted::Own | Wanted::On) => Sandbox::On,
        (_, Wanted::Off) => Sandbox::Off,
    }
}

/// Whether `agent` brings a sandbox that works on this system.
pub fn has_one(agent: &str) -> bool {
    cfg!(unix) && matches!(agent, CLAUDE | CODEX)
}

/// Whether commands leave the sandbox of `agent` in `mode` without the user:
/// Codex's own review, or no sandbox at all. The user is asked before.
pub fn mode_lets_out(agent: &str, mode: &str) -> bool {
    agent == CODEX && !matches!(mode, CODEX_ASKS | CODEX_READS)
}

/// The mode a session of `agent` without a sandbox takes: Codex has no other
/// way.
pub fn mode_without(agent: &str) -> Option<&'static str> {
    (agent == CODEX).then_some(CODEX_FULL)
}

/// What the sandbox of `agent` needs and cannot have here, in a few words.
/// Starts a program: not for the UI thread.
pub fn missing(agent: &str, env: &[(OsString, OsString)]) -> Option<String> {
    let needs: &[&str] = match agent {
        CLAUDE => &["bwrap", "socat"],
        CODEX => &["bwrap"],
        _ => return None,
    };
    cfg!(target_os = "linux")
        .then(|| cannot_start(needs, var(env, "PATH")))
        .flatten()
}

fn cannot_start(needs: &[&str], path: Option<&OsStr>) -> Option<String> {
    let find = |name: &str| {
        let mut dirs = std::env::split_paths(path?);
        dirs.find_map(|d| Some(d.join(name)).filter(|p| p.is_file()))
    };
    let absent: Vec<&str> = needs
        .iter()
        .copied()
        .filter(|n| find(n).is_none())
        .collect();
    if !absent.is_empty() {
        let verb = if absent.len() == 1 { "is" } else { "are" };
        // By the names they are installed with.
        let packages = absent.join(" and ").replace("bwrap", "bubblewrap");
        return Some(format!("{packages} {verb} missing"));
    }
    // Installed is not enough: some systems forbid what it does.
    let bwrap = find("bwrap")?;
    let ran = Command::new(bwrap)
        .args(["--unshare-user", "--unshare-net", "--ro-bind", "/", "/"])
        .args(["--", "/bin/sh", "-c", "exit 0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    (!ran.is_ok_and(|s| s.success())).then(|| "this system does not let bubblewrap run".to_owned())
}

/// What `missing` says is not installed: "bubblewrap and socat". `None` when
/// installing is not the way.
pub fn not_installed(missing: &str) -> Option<&str> {
    let packages = missing.strip_suffix(" missing")?;
    let verb = packages.rfind(' ')?;
    Some(&packages[..verb])
}

/// The line that installs what `missing` names, for the user to run.
pub fn install_line(missing: &str) -> Option<String> {
    let packages = not_installed(missing)?.replace(" and ", " ");
    Some(format!("sudo apt install {packages}"))
}

/// What the user's own settings of Claude Code say about its sandbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnSettings {
    pub enabled: bool,
    pub excluded: Vec<String>,
}

/// Reads them; nothing else of the file is looked at.
pub fn own_settings(env: &[(OsString, OsString)]) -> OwnSettings {
    let read = || {
        let file = config_dir(env, "CLAUDE_CONFIG_DIR", ".claude")?.join("settings.json");
        let settings: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        let sandbox = settings.get("sandbox")?;
        let excluded = sandbox.get("excludedCommands").and_then(Value::as_array);
        Some(OwnSettings {
            enabled: sandbox.get("enabled") == Some(&Value::Bool(true)),
            excluded: excluded
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str().map(str::to_owned))
                .collect(),
        })
    };
    read().unwrap_or_default()
}

/// Whether the user gave Codex rules that run commands without asking, which
/// is outside its sandbox. A rule without a decision allows.
pub fn codex_rules(env: &[(OsString, OsString)]) -> bool {
    let Some(rules) = config_dir(env, "CODEX_HOME", ".codex").map(|d| d.join("rules")) else {
        return false;
    };
    let files = std::fs::read_dir(rules).into_iter().flatten().flatten();
    let files = files.filter(|f| f.path().extension().is_some_and(|e| e == "rules"));
    files
        .filter_map(|f| std::fs::read_to_string(f.path()).ok())
        .any(|text| {
            let mut rules = text.split("prefix_rule(").skip(1);
            rules.any(|r| !r.contains("\"prompt\"") && !r.contains("\"forbidden\""))
        })
}

/// The places of the user's credentials that commands of Codex must not read.
/// Claude Code closes its own list. Only what is there: a place that is not
/// could keep the sandbox from starting.
pub(crate) fn closed_places(env: &[(OsString, OsString)]) -> Vec<PathBuf> {
    const PLACES: [&str; 10] = [
        ".ssh",
        ".aws",
        ".azure",
        ".config/gcloud",
        ".gnupg",
        ".okta",
        ".terraform.d",
        ".vault-token",
        ".claude/.credentials.json",
        ".codex/auth.json",
    ];
    let Some(home) = var(env, "HOME") else {
        return Vec::new();
    };
    let places = PLACES.iter().map(|p| Path::new(home).join(p));
    places.filter(|p| p.exists()).collect()
}

fn config_dir(env: &[(OsString, OsString)], own: &str, in_home: &str) -> Option<PathBuf> {
    match var(env, own).filter(|d| !d.is_empty()) {
        Some(dir) => Some(dir.into()),
        None => Some(Path::new(var(env, "HOME")?).join(in_home)),
    }
}

fn var<'a>(env: &'a [(OsString, OsString)], name: &str) -> Option<&'a OsStr> {
    let mut found = env.iter().rev().filter(|(k, _)| k == name);
    found.next().map(|(_, v)| v.as_os_str())
}

/// Why a command failed, as far as its output says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    /// The agent says that it was the sandbox; else only the system's error
    /// looks like it.
    pub sure: bool,
    /// The address it was not let through to.
    pub host: Option<String>,
}

/// Reads it from the output of a command that ran in the sandbox.
pub fn stopped(output: &[String]) -> Option<Stopped> {
    const CODEX_SAYS: &str = "Network access to \"";
    let sure = |host: Option<&str>| {
        let host = host.filter(|h| !h.is_empty()).map(str::to_owned);
        Some(Stopped { sure: true, host })
    };
    for text in output {
        if let Some((_, block)) = text.split_once("<sandbox_violations>") {
            let block = block.split("</sandbox_violations>").next().unwrap_or(block);
            let at = block.split_once("network-outbound ").map(|(_, rest)| rest);
            let at = at.and_then(|rest| rest.split_whitespace().next());
            // Without its port; the colons of an IPv6 address stay.
            return sure(at.map(|a| a.rsplit_once(':').map_or(a, |(host, _)| host)));
        }
        if let Some((_, rest)) = text.split_once(CODEX_SAYS)
            && let Some((host, rest)) = rest.split_once('"')
            && rest.starts_with(" was blocked")
        {
            return sure(Some(host));
        }
    }
    let looks = ["Operation not permitted", "Read-only file system"];
    let looks = |t: &String| {
        let text = t.to_ascii_lowercase();
        looks.iter().any(|l| text.contains(&l.to_ascii_lowercase()))
    };
    output.iter().any(looks).then_some(Stopped {
        sure: false,
        host: None,
    })
}

#[cfg(test)]
mod tests;
