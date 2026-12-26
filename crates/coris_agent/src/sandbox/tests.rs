use serde_json::json;

use super::*;

fn wish(wanted: Wanted) -> Wish {
    Wish {
        wanted,
        ..Wish::default()
    }
}

fn env(pairs: &[(&str, &Path)]) -> Vec<(OsString, OsString)> {
    let pairs = pairs.iter();
    pairs.map(|(k, v)| (k.into(), v.into())).collect()
}

#[test]
fn a_session_shows_what_holds() {
    use Sandbox::*;
    let of = |agent, wanted, mode| state(agent, &wish(wanted), mode, None);
    for (agent, wanted, mode, shown) in [
        (CLAUDE, Wanted::No, "auto", NotAsked),
        (CLAUDE, Wanted::Own, "auto", On),
        (CLAUDE, Wanted::On, "bypassPermissions", On),
        (CLAUDE, Wanted::Off, "default", Off),
        (CODEX, Wanted::On, "workspace-write", On),
        (CODEX, Wanted::On, "read-only", On),
        (CODEX, Wanted::On, "agent", Own),
        (CODEX, Wanted::On, "agent-full-access", Off),
        (CODEX, Wanted::Off, "agent-full-access", Off),
        (CODEX, Wanted::No, "agent", Own),
        (CODEX, Wanted::No, "workspace-write", Own),
        (CODEX, Wanted::No, "agent-full-access", NotAsked),
        // One of the user's own profiles.
        (CODEX, Wanted::On, "permission-profile:mine", Own),
        ("mine", Wanted::No, "x", NotAsked),
        ("mine", Wanted::On, "x", Absent),
    ] {
        assert_eq!(
            of(agent, wanted, Some(mode)),
            shown,
            "{agent} {wanted:?} {mode}"
        );
    }
    let missing = state(CLAUDE, &wish(Wanted::On), None, Some("socat is missing"));
    assert_eq!(missing, Missing("socat is missing".into()));
    // Turned off, nothing is needed.
    let off = state(CLAUDE, &wish(Wanted::Off), None, Some("x"));
    assert_eq!(off, Off);
}

#[test]
fn where_a_command_runs() {
    let leaves = Asked::read(None, Some(&json!({ "dangerouslyDisableSandbox": true })));
    let plain = Asked::read(None, Some(&json!({ "command": "ls" })));
    let on = wish(Wanted::On);
    assert_eq!(on.reach(CLAUDE, &leaves), Reach::Leaves);
    assert_eq!(on.reach(CLAUDE, &plain), Reach::Inside);
    assert_eq!(wish(Wanted::Own).reach(CLAUDE, &plain), Reach::Inside);
    assert_eq!(on.reach(CODEX, &plain), Reach::Leaves);
    assert_eq!(on.reach("mine", &plain), Reach::Open);
    for wanted in [Wanted::No, Wanted::Off] {
        assert_eq!(wish(wanted).reach(CLAUDE, &leaves), Reach::Open);
        assert_eq!(wish(wanted).reach(CODEX, &plain), Reach::Open);
    }
    let says = json!({ "dangerouslyDisableSandbox": true, "description": "It needs\nDocker" });
    let says = Asked::read(None, Some(&says)).says;
    assert_eq!(says.as_deref(), Some("It needs Docker"));
    let inside = json!({ "command": "ls", "description": "Lists" });
    assert_eq!(Asked::read(None, Some(&inside)).says, None);
    // Which command was left out is not told.
    let excluded = Wish {
        excluded: vec!["docker *".into()],
        ..on
    };
    assert_eq!(excluded.reach(CLAUDE, &plain), Reach::Open);
    assert_eq!(excluded.reach(CLAUDE, &leaves), Reach::Leaves);
}

#[test]
fn what_an_input_asks_for() {
    let read = |tool, input| Asked::read(tool, Some(&input));
    let address = Asked {
        hosts: vec!["example.com".into()],
        address: true,
        ..Asked::default()
    };
    let host = json!({ "host": "example.com" });
    assert_eq!(read(Some("SandboxNetworkAccess"), host.clone()), address);
    assert_eq!(read(None, host.clone()), address);
    // Another tool with a host of its own.
    assert_eq!(read(Some("mcp__db__open"), host), Asked::default());
    let named = json!({ "command": "curl", "allowed_domains": ["a.com", 3] });
    assert_eq!(read(Some("Bash"), named).hosts, ["a.com", "3"]);
    assert_eq!(read(None, json!("x")), Asked::default());
    assert_eq!(Asked::read(Some("Bash"), None), Asked::default());
}

#[test]
fn modes_that_let_commands_out() {
    assert!(mode_lets_out(CODEX, "agent"));
    assert!(mode_lets_out(CODEX, "agent-full-access"));
    assert!(!mode_lets_out(CODEX, "workspace-write"));
    assert!(!mode_lets_out(CODEX, "read-only"));
    assert!(!mode_lets_out(CLAUDE, "bypassPermissions"));
}

#[cfg(unix)]
#[test]
fn what_keeps_it_from_starting_is_named() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let path = |dir: &str| tmp.path().join(dir);
    let program = |dir: &str, name: &str, code: i32| {
        std::fs::create_dir_all(path(dir)).unwrap();
        let file = path(dir).join(name);
        std::fs::write(&file, format!("#!/bin/sh\nexit {code}\n")).unwrap();
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
    };
    let look = |dir: &str| cannot_start(&["bwrap", "socat"], Some(path(dir).as_os_str()));
    assert_eq!(look("none").unwrap(), "bubblewrap and socat are missing");
    let both = install_line(&look("none").unwrap()).unwrap();
    assert_eq!(both, "sudo apt install bubblewrap socat");
    program("one", "bwrap", 0);
    assert_eq!(look("one").unwrap(), "socat is missing");
    program("forbidden", "bwrap", 1);
    program("forbidden", "socat", 0);
    let forbidden = look("forbidden").unwrap();
    assert_eq!(forbidden, "this system does not let bubblewrap run");
    assert_eq!(install_line(&forbidden), None);
    program("fine", "socat", 0);
    // Any program that works: the test writes none it then runs at once.
    std::os::unix::fs::symlink("/usr/bin/true", path("fine").join("bwrap")).unwrap();
    assert_eq!(look("fine"), None);
    assert!(cannot_start(&["bwrap"], None).is_some());
}

#[test]
fn the_users_own_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let home = env(&[("HOME", tmp.path())]);
    assert_eq!(own_settings(&home), OwnSettings::default());
    std::fs::create_dir_all(tmp.path().join(".claude")).unwrap();
    let write = |text: &str| std::fs::write(tmp.path().join(".claude/settings.json"), text);
    write(r#"{ "sandbox": { "enabled": true, "excludedCommands": ["docker *", 1] } }"#).unwrap();
    let own = own_settings(&home);
    assert!(own.enabled);
    assert_eq!(own.excluded, ["docker *"]);
    write("{ broken").unwrap();
    assert_eq!(own_settings(&home), OwnSettings::default());

    std::fs::write(
        tmp.path().join("settings.json"),
        r#"{"sandbox":{"enabled":true}}"#,
    )
    .unwrap();
    let elsewhere = env(&[
        ("HOME", Path::new("/none")),
        ("CLAUDE_CONFIG_DIR", tmp.path()),
    ]);
    assert!(own_settings(&elsewhere).enabled);
}

#[test]
fn rules_of_codex_that_run_without_asking() {
    let tmp = tempfile::tempdir().unwrap();
    let env = env(&[("CODEX_HOME", tmp.path())]);
    assert!(!codex_rules(&env));
    std::fs::create_dir_all(tmp.path().join("rules")).unwrap();
    let write = |text: &str| std::fs::write(tmp.path().join("rules/default.rules"), text);
    write("prefix_rule(pattern=[\"rm\"], decision=\"forbidden\")\n").unwrap();
    assert!(!codex_rules(&env));
    write("prefix_rule(pattern=[\"gh\"], decision=\"prompt\")\nprefix_rule(pattern=[\"ls\"])\n")
        .unwrap();
    assert!(codex_rules(&env));
}

#[test]
fn only_places_that_exist_are_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let home = env(&[("HOME", tmp.path())]);
    assert!(closed_places(&home).is_empty());
    std::fs::create_dir_all(tmp.path().join(".ssh")).unwrap();
    std::fs::create_dir_all(tmp.path().join(".cargo")).unwrap();
    assert_eq!(closed_places(&home), [tmp.path().join(".ssh")]);
}

#[test]
fn what_stopped_a_command() {
    let of = |text: &str| stopped(&["first".to_owned(), text.to_owned()]);
    let sure = |host: Option<&str>| {
        let host = host.map(str::to_owned);
        Some(Stopped { sure: true, host })
    };
    let block =
        |inside: &str| format!("curl: (56)\n<sandbox_violations>\n{inside}\n</sandbox_violations>");
    let deny = "curl(1) deny network-outbound example.com:80 (not allowed)";
    assert_eq!(of(&block(deny)), sure(Some("example.com")));
    assert_eq!(of(&block("deny file-write-create /x")), sure(None));
    let codex =
        "403\nNetwork access to \"example.com\" was blocked: domain is not on the allowlist";
    assert_eq!(of(codex), sure(Some("example.com")));
    let looks = Some(Stopped {
        sure: false,
        host: None,
    });
    assert_eq!(of("touch: /x: Operation not permitted"), looks);
    assert_eq!(of("touch: cannot touch '/x': Read-only file system"), looks);
    assert_eq!(of("touch: /x: Permission denied"), None);
}
