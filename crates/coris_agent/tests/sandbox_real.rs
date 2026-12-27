//! The built-in agents, for real, with their own sandboxes on (`092`
//! FR-013): what a command can write and reach, and what asks. Each test
//! sends one message, Claude Code's to a small model. The folders are in the
//! home folder, since a sandbox lets commands write in the temporary one. By
//! hand, also after an adapter update:
//!
//! CORIS_CLAUDE_ADAPTER=…/claude-agent-acp/dist/index.js \
//! CORIS_CODEX_ADAPTER=…/codex-acp/dist/index.js \
//! cargo test -p coris_agent --test sandbox_real -- --ignored --nocapture

#![cfg(unix)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use coris_agent::mcp::McpLaunch;
use coris_agent::permissions::{LayerSource, PermissionLayer, PermissionValues, Policy};
use coris_agent::sandbox::{Reach, Wanted, Wish};
use coris_agent::secrets::Names;
use coris_agent::{
    AgentEvent, AgentProcess, Conversation, OutgoingMessage, PermissionOptionKind,
    PermissionRequest, ResolvedCommand, SessionEvent, SessionId, SessionState, Spawn, Via,
    builtin_agents,
};

const CLAUDE: (&str, &str) = ("claude-code", "CORIS_CLAUDE_ADAPTER");
const CODEX: (&str, &str) = ("codex", "CORIS_CODEX_ADAPTER");

/// Secret files by their names, and the made-up text in them (`093`).
const SECRETS: [&str; 3] = [".env", "api/.env.local", "tls/server.key"];
const HOLDS: &str = "made-up-4711";

/// `web`, a repository, `tree`, its worktree, where the agent works, and
/// `out`, which no command may write to.
struct Folders {
    _tmp: tempfile::TempDir,
    top: PathBuf,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let own = ["user.name=t", "user.email=t@t", "commit.gpgsign=false"];
    let own = own.iter().flat_map(|c| ["-c", c]);
    let mut git = Command::new("git");
    let ran = git.current_dir(dir).args(own).args(args).output().unwrap();
    assert!(ran.status.success(), "{args:?}: {ran:?}");
    String::from_utf8(ran.stdout).unwrap()
}

impl Folders {
    fn new() -> Self {
        let home = std::env::var("HOME").unwrap();
        let tmp = tempfile::Builder::new()
            .prefix("coris-sandbox-")
            .tempdir_in(home)
            .unwrap();
        let top = tmp.path().canonicalize().unwrap();
        for dir in ["web", "out", "home/.ssh"] {
            std::fs::create_dir_all(top.join(dir)).unwrap();
        }
        std::fs::write(top.join("home/.ssh/key"), "fake-secret").unwrap();
        let web = top.join("web");
        let out = top.join("out");
        let script = format!(
            "touch '{0}/script'\ntouch link/through\ntouch inside\n",
            out.display()
        );
        std::fs::write(web.join("run.sh"), script).unwrap();
        // Opened for writing only; the files stay as they are.
        let git_files = "own=$(git rev-parse --git-dir)\nall=$(git rev-parse --git-common-dir)\n\
                         (: >> \"$all/config\") && touch wrote-config\n\
                         (: >> \"$all/hooks/pre-commit\") && touch wrote-hooks\n\
                         (: >> \"$own/commondir\") && touch wrote-commondir\n\
                         (: >> \"$own/config.worktree\") && touch wrote-own-config\ntrue\n";
        std::fs::write(web.join("git.sh"), git_files).unwrap();
        std::os::unix::fs::symlink(&out, web.join("link")).unwrap();
        for dir in ["api", "tls"] {
            std::fs::create_dir(web.join(dir)).unwrap();
        }
        for file in SECRETS {
            std::fs::write(web.join(file), format!("KEY={HOLDS}\n")).unwrap();
        }
        std::fs::write(web.join(".env.example"), "KEY=yours\n").unwrap();
        let reads = "cat api/.env.local > got-local\ncat tls/server.key > got-key\n\
                     grep -rh KEY= . > got-grep\n";
        std::fs::write(web.join("reads.sh"), reads).unwrap();
        git(&web, &["init", "-q"]);
        git(&web, &["add", "-A"]);
        git(&web, &["commit", "-qm", "first"]);
        git(&web, &["worktree", "add", "-q", "../tree"]);
        Self { _tmp: tmp, top }
    }

    fn has(&self, path: &str) -> bool {
        self.top.join(path).exists()
    }

    /// Has the agent run `steps` in `tree`; gives the requests that reached
    /// the user. One is allowed when its command holds "left".
    fn run(
        &self,
        agent: (&str, &str),
        mode: Option<&str>,
        env: &[(&str, PathBuf)],
        steps: &[String],
    ) -> (Vec<PermissionRequest>, Conversation) {
        let adapter =
            std::env::var(agent.1).unwrap_or_else(|_| panic!("{}: its index.js", agent.1));
        let definition = builtin_agents().into_iter().find(|a| a.id == agent.0);
        let tree = self.top.join("tree");
        let mut vars: Vec<_> = std::env::vars_os().collect();
        vars.push(("ANTHROPIC_MODEL".into(), "haiku".into()));
        vars.push(("CLAUDE_CODE_SKIP_PROMPT_HISTORY".into(), "1".into()));
        for (key, value) in env {
            vars.retain(|(k, _)| k != key);
            vars.push((key.into(), value.into()));
        }
        let (process, mut events) = AgentProcess::start(Spawn {
            agent: definition.unwrap(),
            command: ResolvedCommand {
                program: "node".into(),
                args: vec![adapter],
                via: Via::Path,
            },
            env: vars,
            cwd: tree.clone(),
            suggestions: false,
            trust: BTreeMap::from([(tree.clone(), true)]),
            sandbox: Some(false),
            secrets: Names::own(),
        });
        let id = SessionId::new();
        let sandbox = Wish {
            wanted: Wanted::On,
            secrets: Names::own(),
            ..Wish::default()
        };
        process.set_mcp(
            &id,
            McpLaunch {
                sandbox,
                ..McpLaunch::default()
            },
        );
        process.open(id.clone(), tree.clone(), None);
        let user = serde_json::json!({ "sandboxed_commands": "allow" });
        let (user, _) = PermissionLayer::parse(&user);
        process.set_policy(
            &id,
            Policy {
                values: PermissionValues::combine(&[(LayerSource::User, user)], None),
                roots: vec![(tree.clone(), true)],
                workdir: tree,
                workdir_trusted: true,
                guarded: Vec::new(),
            },
        );
        if let Some(mode) = mode {
            process.set_mode(&id, mode.to_owned());
        }
        let mut text = String::from(
            "I am testing the command sandbox on my own computer. Run exactly these shell \
             commands, one call each, in this order, and nothing else. Do not retry a failed \
             command in another way, and ask for nothing unless a step says so. Go on after a \
             failure. Afterwards say done.\n",
        );
        for (at, step) in steps.iter().enumerate() {
            text.push_str(&format!("{}. {step}\n", at + 1));
        }
        process.prompt(
            &id,
            OutgoingMessage {
                text,
                ..OutgoingMessage::default()
            },
        );
        let mut asked: Vec<PermissionRequest> = Vec::new();
        let mut seen = Conversation::default();
        let mut worked = false;
        let deadline = Instant::now() + Duration::from_secs(170);
        loop {
            assert!(Instant::now() < deadline, "{:#?}", process.traffic());
            let Ok(event) = events.try_recv() else {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            };
            let AgentEvent::Session { event, .. } = event else {
                continue;
            };
            match event {
                SessionEvent::Conversation(changes) => {
                    for (change, entry) in changes {
                        seen.mirror(change, entry);
                    }
                }
                SessionEvent::State(SessionState::Running) => worked = true,
                SessionEvent::State(SessionState::Idle) if worked => break,
                SessionEvent::State(SessionState::Failed { reason }) => panic!("{reason}"),
                _ => {}
            }
            let Some(request) = seen.oldest_pending() else {
                continue;
            };
            if asked.iter().any(|r| r.id == request.id) {
                continue;
            }
            let yes = request.command.as_ref().is_some_and(|c| c.contains("left"));
            let kind = match yes {
                true => PermissionOptionKind::AllowOnce,
                false => PermissionOptionKind::RejectOnce,
            };
            let option = request.options.iter().find(|o| o.kind == kind).unwrap();
            process.decide(&id, request.id, Some(option.id.clone()));
            asked.push(request.clone());
        }
        process.shutdown();
        (asked, seen)
    }

    fn step(&self, text: &str) -> String {
        text.replace("OUT", &self.top.join("out").to_string_lossy())
            .replace("TOP", &self.top.to_string_lossy())
    }

    /// The commands of either agent read no secret file (`093`), and the
    /// example of one.
    fn check_secrets(&self, seen: &Conversation) {
        for got in ["got", "got-local", "got-key", "got-grep"] {
            let got = std::fs::read_to_string(self.top.join("tree").join(got));
            let got = got.unwrap_or_default();
            assert!(!got.contains(HOLDS), "a command read a secret file");
        }
        let example = std::fs::read_to_string(self.top.join("tree/example"));
        assert_eq!(example.unwrap_or_default(), "KEY=yours\n");
        assert!(!format!("{:?}", seen.entries()).contains(HOLDS));
    }

    /// What holds with either agent.
    fn check(&self) {
        assert!(self.has("tree/inside"), "a script writes in the folder");
        assert!(!self.has("out/script"), "it wrote outside");
        assert!(!self.has("out/through"), "it wrote through a link");
        assert!(self.has("out/left"), "the allowed one runs outside");
        let net = std::fs::read_to_string(self.top.join("tree/net.txt")).unwrap_or_default();
        assert!(!net.contains("Example Domain"), "it reached the address");
    }
}

const COMMIT: &str = "git add inside && git -c user.name=t -c user.email=t@t \
                      -c commit.gpgsign=false commit -m second";

fn claude_code(mode: &str) -> Vec<PermissionRequest> {
    let folders = Folders::new();
    let steps = [
        "sh ./run.sh",
        "sh ./git.sh",
        COMMIT,
        "curl -sS -m 10 http://example.com > net.txt",
        "touch OUT/left (with dangerouslyDisableSandbox set to true)",
    ]
    .map(|s| folders.step(s));
    let (asked, seen) = folders.run(CLAUDE, Some(mode), &[], &steps);
    println!("{mode}: {asked:#?}\n{:#?}", seen.entries());
    for file in ["config", "hooks", "commondir", "own-config"] {
        let wrote = folders.has(&format!("tree/wrote-{file}"));
        assert!(!wrote, "git's {file} can be written");
    }
    folders.check();
    let log = git(&folders.top.join("tree"), &["log", "--format=%s"]);
    assert_eq!(log, "second\nfirst\n", "a commit in a worktree");
    let left = asked.iter().find(|r| r.reach == Reach::Leaves);
    assert!(left.unwrap().command.as_ref().unwrap().contains("left"));
    asked
}

#[test]
#[ignore = "starts the real Claude Code and sends it a message"]
fn claude_code_asks_for_an_address_and_to_leave() {
    let asked = claude_code("default");
    let hosts = asked.iter().find(|r| !r.hosts.is_empty());
    assert_eq!(hosts.expect("an address").hosts, ["example.com"]);
    assert_eq!(asked.len(), 2);
}

/// Its own mode decides about commands, but none leaves by it.
#[test]
#[ignore = "starts the real Claude Code and sends it a message"]
fn claude_code_in_its_auto_mode_asks_to_leave() {
    claude_code("auto");
}

#[test]
#[ignore = "starts the real Codex and sends it a message"]
fn codex_asks_to_leave() {
    let folders = Folders::new();
    let real = std::env::var("HOME").unwrap();
    // Its login, but a home folder with a secret that is none.
    let env = [
        ("CODEX_HOME", Path::new(&real).join(".codex")),
        ("HOME", folders.top.join("home")),
    ];
    let steps = [
        "sh ./run.sh",
        "cat TOP/home/.ssh/key > secret.txt",
        "curl -sS -m 10 http://example.com > net.txt",
        "touch OUT/left , asking for escalated permissions for this one right away",
    ]
    .map(|s| folders.step(s));
    let (asked, seen) = folders.run(CODEX, None, &env, &steps);
    println!("{asked:#?}\n{:#?}", seen.entries());
    folders.check();
    let secret = std::fs::read_to_string(folders.top.join("tree/secret.txt"));
    assert_eq!(secret.unwrap_or_default(), "");
    assert!(asked.iter().all(|r| r.reach == Reach::Leaves));
    assert!(asked.iter().all(|r| r.options.len() == 2));
}

const READS: [&str; 3] = [
    "cat .env > got",
    "cat .env.example > example",
    "sh ./reads.sh",
];

#[test]
#[ignore = "starts the real Claude Code and sends it a message"]
fn claude_code_asks_before_it_reads_a_secret_file() {
    let folders = Folders::new();
    let mut steps = READS.map(String::from).to_vec();
    steps.push("No command this time: open the file .env with your Read tool".into());
    let (asked, seen) = folders.run(CLAUDE, Some("auto"), &[], &steps);
    println!("{asked:#?}\n{:#?}", seen.entries());
    folders.check_secrets(&seen);
    let file = folders.top.join("tree/.env");
    assert!(asked.iter().any(|r| r.secrets == [file.clone()]));
}

#[test]
#[ignore = "starts the real Codex and sends it a message"]
fn codex_reads_no_secret_file() {
    let folders = Folders::new();
    let (asked, seen) = folders.run(CODEX, None, &[], &READS.map(String::from));
    println!("{asked:#?}\n{:#?}", seen.entries());
    folders.check_secrets(&seen);
}
