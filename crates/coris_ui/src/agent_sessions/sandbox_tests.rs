//! The sandbox a session is opened with (`092`), with the scripted agent.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use coris_agent::sandbox::Sandbox;
use coris_agent::testing::Script;
use coris_agent::{SessionId, SessionState};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};

use super::Starter;
use super::review_tests::{claude, open, prompts, script};
use super::trust_tests::codex_session;
use super::window_tests::{
    agents, answered, fake_agent, send, side_id, side_script, start, state, wait_idle, wait_until,
};
use crate::files::tests::{Opened, open_proj, write};
use crate::git_panel::tests::{click, with};

pub(super) fn set(cx: &mut TestAppContext, o: &Opened, key: &'static str, value: Value) {
    with(cx, o.window, |w, cx| {
        o.shell
            .update(cx, |s, cx| s.write_user_setting(key, key, value, w, cx))
    });
    cx.run_until_parked();
}

pub(super) fn switch(cx: &mut TestAppContext, o: &Opened, on: bool) {
    set(cx, o, "permissions.sandbox", on.into());
}

/// For each time a session was opened, what Claude Code was told.
pub(super) fn told(script: &Script) -> Vec<Value> {
    let calls = script.calls();
    let opened = calls.iter().filter_map(|c| {
        let (_, json) = c.strip_prefix("mcp:")?.split_once(':')?;
        serde_json::from_str::<Value>(json).ok()
    });
    opened
        .map(|v| v["meta"]["claudeCode"]["options"]["sandbox"]["enabled"].clone())
        .collect()
}

pub(super) fn shown(cx: &mut TestAppContext, o: &Opened, id: &SessionId) -> Sandbox {
    let agents = agents(cx, o);
    cx.update(|cx| agents.read(cx).sandbox(id))
}

pub(super) fn found(cx: &mut TestAppContext, o: &Opened, missing: Option<&str>) {
    let agents = agents(cx, o);
    let found = HashMap::from([("claude-code", missing.map(str::to_owned))]);
    cx.update(|cx| agents.update(cx, |a, cx| a.sandboxes_found(found, cx)));
    cx.run_until_parked();
}

pub(super) fn send_to(cx: &mut TestAppContext, o: &Opened, id: &SessionId, text: &str) {
    let agents = agents(cx, o);
    cx.update(|cx| agents.update(cx, |a, cx| a.select(id, cx)));
    cx.run_until_parked();
    send(cx, o, id, text);
    wait_idle(cx, o, id);
}

pub(super) fn turn_off(cx: &mut TestAppContext, o: &Opened, id: &SessionId, off: bool) {
    let agents = agents(cx, o);
    cx.update(|cx| agents.update(cx, |a, cx| a.set_sandbox_off(id, off, cx)));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_session_is_opened_again_once_with_the_switch(cx: &mut TestAppContext) {
    let script = script();
    let o = open(cx, script.clone(), |_| {});
    let id = claude(cx, &o, "go");
    wait_idle(cx, &o, &id);
    assert!(told(&script).iter().all(Value::is_null));
    assert_eq!(shown(cx, &o, &id), Sandbox::NotAsked);
    let before = told(&script).len();

    switch(cx, &o, true);
    assert_eq!(told(&script).len(), before, "nothing starts by itself");
    assert_eq!(shown(cx, &o, &id), Sandbox::On);
    for text in ["more", "third"] {
        send(cx, &o, &id, text);
        wait_idle(cx, &o, &id);
    }
    assert_eq!(told(&script)[before..], [json!(true)]);
    assert_eq!(prompts(&script), ["go", "more", "third"]);
    // The network counts too.
    set(cx, &o, "permissions.network", "allow".into());
    send(cx, &o, &id, "fourth");
    wait_idle(cx, &o, &id);
    assert_eq!(told(&script).len(), before + 2);
}

#[gpui_kit::test]
fn a_running_turn_ends_as_it_began(cx: &mut TestAppContext) {
    let script = script();
    let o = open(cx, script.clone(), |_| {});
    let id = claude(cx, &o, "wait");
    wait_until(cx, "the request", |cx| {
        state(cx, &o, &id) == SessionState::NeedsApproval
    });
    let before = told(&script).len();
    switch(cx, &o, true);
    // What it was opened with is what holds.
    assert_eq!(shown(cx, &o, &id), Sandbox::NotAsked);
    send(cx, &o, &id, "next");
    assert_eq!(told(&script).len(), before);

    click(cx, o.window, "permission-2-0");
    wait_until(cx, "the queued message", |_| prompts(&script).len() == 2);
    wait_idle(cx, &o, &id);
    assert_eq!(told(&script)[before..], [json!(true)]);
    assert_eq!(shown(cx, &o, &id), Sandbox::On);
}

#[gpui_kit::test]
fn it_is_off_for_one_session_only(cx: &mut TestAppContext) {
    let script = script();
    let o = open(cx, script.clone(), |_| {});
    switch(cx, &o, true);
    let first = claude(cx, &o, "a");
    wait_idle(cx, &o, &first);
    let second = claude(cx, &o, "b");
    wait_idle(cx, &o, &second);
    let before = told(&script).len();

    turn_off(cx, &o, &first, true);
    assert_eq!(shown(cx, &o, &first), Sandbox::Off);
    assert_eq!(shown(cx, &o, &second), Sandbox::On);
    for id in [&second, &first] {
        send_to(cx, &o, id, "more");
    }
    assert_eq!(told(&script)[before..], [json!(false)]);

    turn_off(cx, &o, &first, false);
    send_to(cx, &o, &first, "again");
    assert_eq!(told(&script)[before..], [json!(false), json!(true)]);
}

#[gpui_kit::test]
fn nothing_is_sent_while_it_cannot_start(cx: &mut TestAppContext) {
    let script = script();
    let o = open(cx, script.clone(), |_| {});
    found(cx, &o, Some("bubblewrap is not installed"));
    // Without the switch nothing is missed.
    let id = claude(cx, &o, "go");
    wait_idle(cx, &o, &id);

    switch(cx, &o, true);
    let missing = Sandbox::Missing("bubblewrap is not installed".into());
    assert_eq!(shown(cx, &o, &id), missing);
    send(cx, &o, &id, "more");
    let new = claude(cx, &o, "new");
    let other = start(cx, &o, "of another agent");
    wait_idle(cx, &o, &other);
    assert_eq!(prompts(&script), ["go", "of another agent"]);
    let agents = agents(cx, &o);
    cx.update(|cx| {
        let waiting = agents.read(cx).waiting();
        assert!(waiting.contains(&&id) && waiting.contains(&&new));
        agents.update(cx, |a, cx| a.check_sandboxes(cx));
    });
    cx.run_until_parked();
    assert_eq!(
        prompts(&script).len(),
        2,
        "looking again finds nothing here"
    );

    // Either the user goes on without it, or what was missing is there.
    turn_off(cx, &o, &id, true);
    wait_until(cx, "the message", |_| prompts(&script).len() == 3);
    assert_eq!(prompts(&script)[2], "more");
    assert_eq!(told(&script).last(), Some(&json!(false)));
    found(cx, &o, None);
    wait_until(cx, "the other message", |_| prompts(&script).len() == 4);
    wait_idle(cx, &o, &new);
    assert_eq!(prompts(&script)[3], "new");
    assert_eq!(told(&script).last(), Some(&json!(true)));
}

/// Codex learns of its sandbox when it starts.
#[gpui_kit::test]
fn codex_starts_again_for_its_sandbox(cx: &mut TestAppContext) {
    const CODEX: &str = r#"{ "agents": { "codex": { "name": "Codex",
        "acp": { "program": "/bin/sh" }, "cli": { "program": "/bin/sh" } } } }"#;
    let script = script();
    let o = open_proj(cx, |proj| {
        write(proj.parent().unwrap(), "user/settings.json", CODEX);
    });
    fake_agent(cx, &o, script.clone());
    let started = Rc::new(Cell::new(0));
    let agents = agents(cx, &o);
    cx.update(|cx| {
        let started = started.clone();
        agents.update(cx, |a, _| {
            a.starter = Starter::Fake(Rc::new(move |_| {
                started.set(started.get() + 1);
                script.clone()
            }))
        })
    });
    let knows = |cx: &mut TestAppContext| {
        cx.update(|cx| agents.read(cx).told_sandbox.as_ref().map(|t| t.0))
    };
    let first = codex_session(cx, &o, "go");
    wait_idle(cx, &o, &first);
    let second = codex_session(cx, &o, "wait");
    wait_until(cx, "the request", |cx| {
        state(cx, &o, &second) == SessionState::NeedsApproval
    });
    assert_eq!((started.get(), knows(cx)), (1, None));

    switch(cx, &o, true);
    let reopen = |cx: &mut TestAppContext| {
        cx.update(|cx| agents.update(cx, |a, cx| a.reconnect(&first, false, cx)))
    };
    let refused = reopen(cx).unwrap_err();
    assert!(refused.contains("other sandbox settings"), "{refused}");
    assert_eq!(started.get(), 1);

    cx.update(|cx| agents.read(cx).cancel(&second));
    wait_until(cx, "the other session to close", |cx| {
        cx.update(|cx| !agents.read(cx).session(&second).unwrap().info.connected)
    });
    reopen(cx).unwrap();
    wait_idle(cx, &o, &first);
    assert_eq!((started.get(), knows(cx)), (2, Some(false)));

    // One process serves every session: with the network it starts anew.
    set(cx, &o, "permissions.network", "allow".into());
    send_to(cx, &o, &first, "more");
    assert_eq!((started.get(), knows(cx)), (3, Some(true)));
}

/// A side chat lives in the agent's process only: one that was opened
/// without the sandbox cannot be opened again with it.
#[gpui_kit::test]
fn a_side_chat_without_the_sandbox_closes(cx: &mut TestAppContext) {
    let mut script = side_script();
    script.resume = true;
    let o = open(cx, script.clone(), |_| {});
    let main = claude(cx, &o, "hello");
    wait_idle(cx, &o, &main);
    let has_side = |cx: &mut TestAppContext| {
        let agents = agents(cx, &o);
        cx.update(|cx| agents.read(cx).side_chat(&main).is_some())
    };
    let ask = |cx: &mut TestAppContext| {
        with(cx, o.window, |w, cx| {
            o.shell
                .update(cx, |s, cx| s.open_side_chat(&main, None, w, cx))
        });
        let side = side_id(cx, &o, &main);
        let agents = agents(cx, &o);
        cx.update(|cx| {
            agents
                .update(cx, |a, cx| a.send(&side, "why".into(), cx))
                .unwrap()
        });
        wait_until(cx, "the answer", |cx| answered(cx, &o, &side));
        wait_idle(cx, &o, &side);
    };
    ask(cx);
    switch(cx, &o, true);
    assert!(!has_side(cx));

    // One in the sandbox may stay when the switch goes off.
    ask(cx);
    assert_eq!(told(&script).last(), Some(&json!(true)));
    switch(cx, &o, false);
    assert!(has_side(cx));
}
