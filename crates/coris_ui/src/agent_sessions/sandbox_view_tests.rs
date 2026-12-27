//! What a session shows of its sandbox (`092`), with the scripted agent.

use coris_agent::sandbox::Sandbox;
use coris_agent::testing::{Script, Step};
use coris_agent::{Entry, SessionId, SessionState, ToolKind, ToolStatus};
use gpui_kit::TestAppContext;
use gpui_kit::px;
use gpui_kit::test::TestWindowExt as _;
use serde_json::json;

use super::review_tests::{claude, open, prompts};
use super::sandbox_tests::{found, send_to, set, shown, switch, turn_off};
use super::trust_tests::codex_session;
use super::window_tests::{
    agents, entries, fake_agent, focus_composer, index_of, send, start, state, wait_idle,
    wait_until,
};
use crate::files::tests::{Opened, open_proj, write};
use crate::git_panel::tests::{click, label, present, with};

const MARK: &str = "composer-sandbox";

fn script() -> Script {
    let leaves = |command: &str| {
        Step::ask_command("t1", command).input(json!({ "command": command,
            "dangerouslyDisableSandbox": true, "description": "Docker's socket is not here" }))
    };
    let host = |name: &str| Step::ask_titled("n1", name).input(json!({ "host": name }));
    let run = |id: &str, command: &str| {
        Step::tool(id, ToolKind::Run, command, ToolStatus::Running).command(command)
    };
    let failed = |id: &str, says: &str| {
        Step::tool(id, ToolKind::Run, id, ToolStatus::Failed)
            .command(id)
            .output(&[says])
    };
    let named = |hosts: &[&str]| {
        Step::ask_command("t1", "curl x")
            .input(json!({ "command": "curl x", "allowed_domains": hosts }))
    };
    let mut script = Script::new()
        .supports_load(true, Vec::new())
        .on_prompt("wait", vec![Step::ask_command("t1", "ls")])
        .on_prompt("leave", vec![leaves("docker up")])
        .on_prompt("fetch", vec![run("r1", "npm install"), host("npmjs.org")])
        .on_prompt(
            "fetch two",
            vec![
                run("r1", "npm install"),
                run("r2", "make"),
                host("npmjs.org"),
            ],
        )
        .on_prompt("hidden", vec![host("example\u{200b}.com")])
        .on_prompt("named", vec![named(&["a.com", "b.com"])])
        .on_prompt("named one", vec![named(&["a.com"])])
        .on_prompt(
            "fail",
            vec![
                failed(
                    "sure",
                    "<sandbox_violations>deny network-outbound a.com:443</sandbox_violations>",
                ),
                failed("perhaps", "touch: x: Operation not permitted"),
                failed("other", "error: no such command"),
            ],
        )
        .on_prompt("*", vec![Step::say("", &["ok"])]);
    script.resume = true;
    script
}

/// A session of Claude Code with its sandbox on.
fn sandboxed(cx: &mut TestAppContext, task: &str) -> (Opened, Script, SessionId) {
    let script = script();
    let o = open(cx, script.clone(), |_| {});
    switch(cx, &o, true);
    let id = claude(cx, &o, task);
    (o, script, id)
}

fn codex(cx: &mut TestAppContext) -> (Opened, Script) {
    const CODEX: &str = r#"{ "agents": { "codex": { "name": "Codex",
        "acp": { "program": "/bin/sh" }, "cli": { "program": "/bin/sh" } } } }"#;
    let mut script = script();
    let modes = [
        ("agent", "Auto review"),
        ("read-only", "Read-only"),
        ("workspace-write", "Workspace access"),
        ("agent-full-access", "Full access"),
    ];
    script.modes = modes.map(|(id, name)| (id.into(), name.into())).to_vec();
    let o = open_proj(cx, |proj| {
        write(proj.parent().unwrap(), "user/settings.json", CODEX);
    });
    fake_agent(cx, &o, script.clone());
    (o, script)
}

/// Waits for the request of the running turn and gives its row.
fn request(cx: &mut TestAppContext, o: &Opened, id: &SessionId) -> usize {
    wait_until(cx, "the request", |cx| {
        state(cx, o, id) == SessionState::NeedsApproval
    });
    let pending = |e: &Entry| e.pending_request().is_some();
    index_of(cx, o, id, pending)
}

fn press(cx: &mut TestAppContext, o: &Opened, key: &str) {
    with(cx, o.window, |w, cx| w.press(key, cx));
    cx.run_until_parked();
}

fn decisions(script: &Script) -> Vec<String> {
    let calls = script.calls().into_iter();
    calls.filter(|c| c.starts_with("permission:")).collect()
}

fn text_of(cx: &mut TestAppContext, o: &Opened, id: String) -> String {
    label(cx, o.window, &id)
}

fn mode_of(cx: &mut TestAppContext, o: &Opened, id: &SessionId) -> String {
    let agents = agents(cx, o);
    cx.update(|cx| {
        let info = &agents.read(cx).session(id).unwrap().info;
        info.modes.current.clone().unwrap()
    })
}

fn pick_mode(cx: &mut TestAppContext, o: &Opened, id: &SessionId, mode: &str) {
    with(cx, o.window, |w, cx| {
        o.shell.update(cx, |s, cx| s.pick_mode(id, mode, w, cx))
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_mark_says_what_holds(cx: &mut TestAppContext) {
    let script = script();
    let o = open(cx, script, |_| {});
    let id = claude(cx, &o, "go");
    wait_idle(cx, &o, &id);
    assert!(!present(cx, o.window, MARK), "nobody asked for a sandbox");

    switch(cx, &o, true);
    let on = "Sandbox on, Claude Code. Commands write only in this session's folders";
    assert_eq!(label(cx, o.window, MARK), on);
    click(cx, o.window, MARK);
    assert_eq!(
        label(cx, o.window, "sandbox-title"),
        "Claude Code's sandbox"
    );
    let writes = label(cx, o.window, "sandbox-writes");
    assert!(writes.starts_with("Writes only in "), "{writes}");
    assert!(writes.ends_with("proj and a temporary folder"), "{writes}");
    let reaches = "Reaches this computer, and an address once you allow it";
    assert_eq!(label(cx, o.window, "sandbox-reaches"), reaches);
    assert!(label(cx, o.window, "sandbox-reads").starts_with("Can read most of your files"));
    let not_in_it = label(cx, o.window, "sandbox-not-in-it");
    assert!(not_in_it.ends_with("its own tools, hooks and MCP servers."));
    click(cx, o.window, MARK);
    assert!(!present(cx, o.window, "sandbox-popover"));

    // "Use the network" at Allow: every address.
    set(cx, &o, "permissions.network", "allow".into());
    click(cx, o.window, MARK);
    let reaches = label(cx, o.window, "sandbox-reaches");
    assert_eq!(reaches, "Reaches any address");
    click(cx, o.window, "sandbox-settings");
    assert!(present(cx, o.window, "perm-sandbox-card"));

    // An agent without one says so.
    let other = start(cx, &o, "of another agent");
    wait_idle(cx, &o, &other);
    assert_eq!(label(cx, o.window, MARK), "No sandbox, Fake");
    click(cx, o.window, MARK);
    let none = "No sandbox for this agent";
    assert_eq!(label(cx, o.window, "sandbox-title"), none);
    assert!(!present(cx, o.window, "sandbox-turn-off"));
}

#[gpui_kit::test]
fn the_popover_notes_what_does_not_hold(cx: &mut TestAppContext) {
    let (o, _, id) = sandboxed(cx, "go");
    wait_idle(cx, &o, &id);
    click(cx, o.window, MARK);
    for note in ["excluded", "addresses", "locked", "rules", "next"] {
        assert!(!present(cx, o.window, &format!("sandbox-note-{note}")));
    }
    click(cx, o.window, MARK);

    // The user's own settings of Claude Code leave commands out.
    let home = o.dir.path().join("claude-home");
    let own = r#"{ "sandbox": { "excludedCommands": ["docker *"] } }"#;
    write(&home, "settings.json", own);
    let agents = agents(cx, &o);
    cx.update(|cx| {
        agents.update(cx, |a, _| {
            a.env.push(("CLAUDE_CONFIG_DIR".into(), home.into()));
        })
    });
    send_to(cx, &o, &id, "wait for nothing");
    click(cx, o.window, MARK);
    let outside = "Your Claude Code settings run these outside: docker *.";
    assert_eq!(label(cx, o.window, "sandbox-note-excluded"), outside);
    click(cx, o.window, MARK);

    // While a turn runs, a change holds only from the next message on.
    send(cx, &o, &id, "wait");
    request(cx, &o, &id);
    set(cx, &o, "permissions.network", "deny".into());
    click(cx, o.window, MARK);
    let next = "Holds from your next message on.";
    assert_eq!(label(cx, o.window, "sandbox-note-next"), next);
}

/// Card 12: a narrow chat keeps the icon.
#[gpui_kit::test]
fn a_narrow_chat_keeps_the_icon(cx: &mut TestAppContext) {
    let (o, _, id) = sandboxed(cx, "go");
    wait_idle(cx, &o, &id);
    assert!(present(cx, o.window, "composer-sandbox-text"));
    let size = gpui_kit::size(px(740.), px(700.));
    cx.simulate_window_resize(o.window.into(), size);
    with(cx, o.window, |_, _| ());
    let width = with(cx, o.window, |w, _| w.find("chat-view").bounds().size.width);
    assert!(width < px(crate::theme::SANDBOX_NARROW), "{width:?}");
    assert!(present(cx, o.window, MARK));
    assert!(!present(cx, o.window, "composer-sandbox-text"));
}

#[gpui_kit::test]
fn a_command_that_leaves_asks_in_auto_and_a_stray_enter_is_no_yes(cx: &mut TestAppContext) {
    let (o, script, id) = sandboxed(cx, "go");
    wait_idle(cx, &o, &id);
    set(cx, &o, "permissions.mode", "auto".into());
    let rules = json!([{ "kind": "allow", "pattern": "docker *" }]);
    set(cx, &o, "permissions.rules", rules);
    send(cx, &o, &id, "leave");
    let ask = request(cx, &o, &id);
    let title = text_of(cx, &o, format!("sandbox-ask-{ask}"));
    assert_eq!(title, "Run outside the sandbox?");
    let command = text_of(cx, &o, format!("sandbox-ask-command-{ask}"));
    assert_eq!(command, "docker up");
    let says = text_of(cx, &o, format!("sandbox-ask-says-{ask}"));
    assert_eq!(says, "Claude Code says: Docker's socket is not here");
    let warns = text_of(cx, &o, format!("sandbox-ask-warns-{ask}"));
    assert!(warns.starts_with("It can then change any of your files"));
    // Nothing that lasts.
    assert!(!present(cx, o.window, &format!("permission-{ask}-2")));

    focus_composer(cx, &o, &id);
    press(cx, &o, "enter");
    assert_eq!(state(cx, &o, &id), SessionState::NeedsApproval);
    press(cx, &o, "1");
    wait_idle(cx, &o, &id);
    assert_eq!(decisions(&script), ["permission:AllowOnce"]);
    // Its line says so.
    let row = index_of(cx, &o, &id, |e| matches!(e, Entry::Tool(t) if t.id == "t1"));
    if !present(cx, o.window, &format!("tool-{row}")) {
        click(cx, o.window, &format!("tool-group-{row}"));
    }
    let outside = text_of(cx, &o, format!("tool-outside-{row}"));
    assert_eq!(outside, "Outside the sandbox");

    // The next one stays in, and runs without a card.
    send(cx, &o, &id, "wait");
    wait_idle(cx, &o, &id);
    assert_eq!(decisions(&script).len(), 2);
}

/// Another session's request opens a dialog: it cannot allow this one.
#[gpui_kit::test]
fn a_command_that_leaves_is_not_allowed_from_elsewhere(cx: &mut TestAppContext) {
    let (o, script, id) = sandboxed(cx, "go");
    wait_idle(cx, &o, &id);
    let front = claude(cx, &o, "front");
    wait_idle(cx, &o, &front);
    let agents = agents(cx, &o);
    cx.update(|cx| agents.update(cx, |a, cx| a.send(&id, "leave".into(), cx)))
        .unwrap();
    wait_until(cx, "the dialog", |cx| {
        present(cx, o.window, "dialog-open-session")
    });
    assert!(!present(cx, o.window, "dialog-allow"));
    click(cx, o.window, "dialog-deny");
    wait_idle(cx, &o, &id);
    assert_eq!(decisions(&script), ["permission:RejectOnce"]);
}

#[gpui_kit::test]
fn a_new_address_is_asked_for(cx: &mut TestAppContext) {
    let (o, script, id) = sandboxed(cx, "fetch");
    let ask = request(cx, &o, &id);
    let title = text_of(cx, &o, format!("sandbox-ask-{ask}"));
    assert_eq!(title, "Connect to npmjs.org?");
    let about = text_of(cx, &o, format!("sandbox-ask-about-{ask}"));
    assert_eq!(about, "Claude Code \u{b7} for this command");
    let command = text_of(cx, &o, format!("sandbox-ask-command-{ask}"));
    assert_eq!(command, "npm install");
    assert!(!present(cx, o.window, &format!("permission-{ask}-2")));
    focus_composer(cx, &o, &id);
    press(cx, &o, "2");
    wait_idle(cx, &o, &id);
    assert_eq!(decisions(&script), ["permission:RejectOnce"]);

    // With two commands Coris cannot tell which one asks.
    send(cx, &o, &id, "fetch two");
    let ask = request(cx, &o, &id);
    let about = text_of(cx, &o, format!("sandbox-ask-about-{ask}"));
    assert_eq!(about, "Claude Code \u{b7} 2 commands are running");
    assert!(!present(
        cx,
        o.window,
        &format!("sandbox-ask-command-{ask}")
    ));
    focus_composer(cx, &o, &id);
    press(cx, &o, "enter");
    wait_idle(cx, &o, &id);
    assert_eq!(decisions(&script).last().unwrap(), "permission:AllowOnce");
}

#[gpui_kit::test]
fn addresses_show_whole_and_hide_nothing(cx: &mut TestAppContext) {
    let (o, script, id) = sandboxed(cx, "hidden");
    let ask = request(cx, &o, &id);
    let title = text_of(cx, &o, format!("sandbox-ask-{ask}"));
    assert_eq!(title, "Connect to example\u{27e8}U+200B\u{27e9}.com?");
    let warns = text_of(cx, &o, format!("sandbox-ask-warns-{ask}"));
    assert_eq!(warns, "This address has a character that cannot be seen.");
    focus_composer(cx, &o, &id);
    press(cx, &o, "enter");
    assert!(decisions(&script).is_empty());
    press(cx, &o, "escape");
    wait_idle(cx, &o, &id);

    // A command that names its addresses beforehand.
    send(cx, &o, &id, "named");
    let ask = request(cx, &o, &id);
    let title = text_of(cx, &o, format!("sandbox-ask-{ask}"));
    assert_eq!(title, "Run and connect to 2 addresses?");
    let hosts = text_of(cx, &o, format!("sandbox-ask-hosts-{ask}"));
    assert_eq!(hosts, "a.com, b.com");
    // The yes, the no, and none that lasts.
    assert!(present(cx, o.window, &format!("permission-{ask}-1")));
    assert!(!present(cx, o.window, &format!("permission-{ask}-2")));
    click(cx, o.window, &format!("permission-{ask}-0"));
    wait_idle(cx, &o, &id);
    send(cx, &o, &id, "named one");
    let ask = request(cx, &o, &id);
    let title = text_of(cx, &o, format!("sandbox-ask-{ask}"));
    assert_eq!(title, "Run and connect to a.com?");
}

#[gpui_kit::test]
fn a_command_the_sandbox_stopped_says_so(cx: &mut TestAppContext) {
    let (o, _, id) = sandboxed(cx, "fail");
    wait_idle(cx, &o, &id);
    let row = |cx: &mut TestAppContext, name: &str| {
        index_of(cx, &o, &id, |e| matches!(e, Entry::Tool(t) if t.id == name))
    };
    let first = row(cx, "sure");
    if present(cx, o.window, &format!("tool-group-{first}")) {
        click(cx, o.window, &format!("tool-group-{first}"));
    }
    let sure = text_of(cx, &o, format!("tool-stopped-{first}"));
    assert_eq!(sure, "Stopped by the sandbox: a.com");
    let perhaps = row(cx, "perhaps");
    let perhaps = text_of(cx, &o, format!("tool-stopped-{perhaps}"));
    assert_eq!(perhaps, "Probably stopped by the sandbox");
    let other = row(cx, "other");
    assert!(!present(cx, o.window, &format!("tool-stopped-{other}")));
}

#[gpui_kit::test]
fn the_bar_holds_the_message_until_it_works_or_is_off(cx: &mut TestAppContext) {
    let (o, script, id) = sandboxed(cx, "go");
    wait_idle(cx, &o, &id);
    set(cx, &o, "permissions.network", "deny".into());
    found(cx, &o, Some("bubblewrap and socat are missing"));
    let text = "The sandbox cannot start: bubblewrap and socat are missing";
    assert_eq!(label(cx, o.window, "sandbox-bar"), text);
    assert!(label(cx, o.window, MARK).starts_with("Sandbox failed"));
    send(cx, &o, &id, "more");
    assert_eq!(label(cx, o.window, "sandbox-held-0"), "more");
    assert_eq!(prompts(&script), ["go"]);
    assert!(present(cx, o.window, &format!("session-review-{}", id.0)));
    click(cx, o.window, "sandbox-copy");
    let copied = cx.update(|cx| cx.read_from_clipboard().and_then(|c| c.text()));
    let line = "sudo apt install bubblewrap socat";
    assert_eq!(copied.as_deref(), Some(line));
    click(cx, o.window, "sandbox-retry");
    assert_eq!(prompts(&script), ["go"], "looking again finds nothing here");

    // Escape and Enter keep it on.
    for key in ["escape", "enter"] {
        click(cx, o.window, "sandbox-bar-off");
        press(cx, &o, key);
        assert!(!present(cx, o.window, "dialog-confirm"));
        assert!(present(cx, o.window, "sandbox-bar"));
    }
    click(cx, o.window, "sandbox-bar-off");
    click(cx, o.window, "dialog-confirm");
    wait_until(cx, "the message", |_| prompts(&script).len() == 2);
    wait_idle(cx, &o, &id);
    assert!(!present(cx, o.window, "sandbox-bar"));
    assert!(!present(cx, o.window, "sandbox-held-0"));
    assert_eq!(shown(cx, &o, &id), Sandbox::Off);
}

#[gpui_kit::test]
fn it_goes_off_after_a_question_and_on_without(cx: &mut TestAppContext) {
    let (o, _, id) = sandboxed(cx, "go");
    wait_idle(cx, &o, &id);
    click(cx, o.window, MARK);
    click(cx, o.window, "sandbox-turn-off");
    assert!(!present(cx, o.window, "sandbox-popover"));
    let text = label(cx, o.window, "dialog-text");
    assert!(text.ends_with("Your permissions still ask."), "{text}");
    click(cx, o.window, "dialog-confirm");
    assert_eq!(shown(cx, &o, &id), Sandbox::Off);
    click(cx, o.window, MARK);
    assert_eq!(label(cx, o.window, "sandbox-title"), "Sandbox off");
    click(cx, o.window, "sandbox-turn-on");
    assert_eq!(shown(cx, &o, &id), Sandbox::On);

    // While a turn runs it stays as it is, and can be taken back.
    send(cx, &o, &id, "wait");
    request(cx, &o, &id);
    turn_off(cx, &o, &id, true);
    assert_eq!(shown(cx, &o, &id), Sandbox::On);
    let line = "Sandbox off from your next message on";
    assert_eq!(label(cx, o.window, "sandbox-goes-off"), line);
    click(cx, o.window, "sandbox-undo");
    assert!(!present(cx, o.window, "sandbox-goes-off"));
}

/// US3.4: Codex's modes that let commands out ask first.
#[gpui_kit::test]
fn the_modes_of_codex_that_let_commands_out_ask(cx: &mut TestAppContext) {
    let (o, _) = codex(cx);
    switch(cx, &o, true);
    let id = codex_session(cx, &o, "go");
    wait_idle(cx, &o, &id);
    assert_eq!(mode_of(cx, &o, &id), "workspace-write");
    let line = "Opened in Workspace access, not Auto review: commands ask before they leave the \
                sandbox.";
    let told = entries(cx, &o, &id)
        .into_iter()
        .any(|e| matches!(e, Entry::Notice(coris_agent::Notice::Mode(text)) if text == line));
    assert!(told);

    // Its own review: Cancel is the default.
    pick_mode(cx, &o, &id, "agent");
    press(cx, &o, "enter");
    assert_eq!(mode_of(cx, &o, &id), "workspace-write");
    pick_mode(cx, &o, &id, "agent");
    click(cx, o.window, "dialog-confirm");
    assert_eq!(mode_of(cx, &o, &id), "agent");
    assert_eq!(label(cx, o.window, MARK), "Codex's sandbox");
    click(cx, o.window, MARK);
    let says = "Codex can let commands out of it by itself.";
    assert_eq!(label(cx, o.window, "sandbox-says"), says);
    click(cx, o.window, MARK);

    // Full access is without the sandbox.
    pick_mode(cx, &o, &id, "agent-full-access");
    let text = label(cx, o.window, "dialog-text");
    assert!(text.ends_with("Codex then runs every command without asking."));
    click(cx, o.window, "dialog-confirm");
    assert_eq!(shown(cx, &o, &id), Sandbox::Off);
    assert_eq!(mode_of(cx, &o, &id), "agent-full-access");
    send_to(cx, &o, &id, "more");
    assert_eq!(mode_of(cx, &o, &id), "agent-full-access");
    assert_eq!(shown(cx, &o, &id), Sandbox::Off);

    // Back to one with it: nothing is asked.
    pick_mode(cx, &o, &id, "read-only");
    assert!(!present(cx, o.window, "dialog-confirm"));
    send_to(cx, &o, &id, "again");
    assert_eq!(mode_of(cx, &o, &id), "read-only");
    assert_eq!(shown(cx, &o, &id), Sandbox::On);
}

/// Without the switch Codex's modes are as they were.
#[gpui_kit::test]
fn the_modes_of_codex_ask_nothing_without_the_switch(cx: &mut TestAppContext) {
    let (o, _) = codex(cx);
    let id = codex_session(cx, &o, "go");
    wait_idle(cx, &o, &id);
    assert_eq!(mode_of(cx, &o, &id), "agent");
    pick_mode(cx, &o, &id, "workspace-write");
    assert!(!present(cx, o.window, "dialog-confirm"));
    pick_mode(cx, &o, &id, "agent");
    assert!(!present(cx, o.window, "dialog-confirm"));
    // The agent's answer to the first may come after the second was picked.
    wait_until(cx, "the mode", |cx| mode_of(cx, &o, &id) == "agent");
}

/// US4: no card in the sandbox, one without it, and Deny still refuses.
#[gpui_kit::test]
fn commands_in_the_sandbox_may_run_unasked(cx: &mut TestAppContext) {
    let (o, script, id) = sandboxed(cx, "go");
    wait_idle(cx, &o, &id);
    set(cx, &o, "permissions.sandboxed_commands", "allow".into());
    send_to(cx, &o, &id, "wait");
    assert_eq!(decisions(&script), ["permission:AllowOnce"]);
    let row = index_of(cx, &o, &id, |e| matches!(e, Entry::Permission(_)));
    let line = with(cx, o.window, |w, _| {
        w.try_find(format!("permission-outcome-{row}")).is_some()
    });
    assert!(line);
    let reason = entries(cx, &o, &id).into_iter().find_map(|e| match e {
        Entry::Permission(p) => p.reason,
        _ => None,
    });
    assert_eq!(reason.as_deref(), Some("Allowed: in the sandbox"));

    let other = start(cx, &o, "wait");
    request(cx, &o, &other);
    let deny = json!([{ "kind": "deny", "pattern": "ls" }]);
    set(cx, &o, "permissions.rules", deny);
    send_to(cx, &o, &id, "wait");
    assert_eq!(decisions(&script).last().unwrap(), "permission:RejectOnce");
}
