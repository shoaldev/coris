//! Secret files (`093`) in the window, with the scripted agent.

use std::path::PathBuf;

use coris_agent::decisions::{Scope, Setting};
use coris_agent::testing::{Script, Step};
use coris_agent::{Entry, SavedSession, SessionId, SessionState, ToolKind, ToolStatus};
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use serde_json::json;

use super::review_tests::{claude, open, prompts};
use super::sandbox_tests::{send_to, set, switch};
use super::window_tests::{
    agents, entries, fake_agent, focus_composer, index_of, pick, selected, send, send_draft, state,
    type_task, wait_idle, wait_until,
};
use crate::decisions_view::tests::logged;
use crate::files::tests::{Opened, write};
use crate::git_panel::tests::{click, label, present, with};

/// Made up: it must be found nowhere.
const HOLDS: &str = "KEY=made-up-4711";

fn opened(cx: &mut TestAppContext) -> (Opened, Script, SessionId) {
    let o = open(cx, Script::new(), |proj| {
        write(proj, ".env", HOLDS);
        write(proj, "api/.env.local", HOLDS);
        write(proj, "notes.txt", "hello");
    });
    let file = o.proj().join(".env");
    let cat = Step::tool("c1", ToolKind::Run, "cat .env", ToolStatus::Failed)
        .command("cat .env")
        .output(&["cat: .env: Operation not permitted"]);
    let mut script = Script::new()
        .supports_load(true, Vec::new())
        .caps(true, true, false, false, false)
        .on_prompt("read", Step::ask_read("r1", &file, HOLDS))
        .on_prompt("read again", Step::ask_read("r2", &file, HOLDS))
        .on_prompt("cat", vec![cat])
        .on_prompt("*", vec![Step::say("", &["ok"])]);
    script.resume = true;
    fake_agent(cx, &o, script.clone());
    let id = claude(cx, &o, "go");
    wait_idle(cx, &o, &id);
    (o, script, id)
}

fn press(cx: &mut TestAppContext, o: &Opened, key: &str) {
    with(cx, o.window, |w, cx| w.press(key, cx));
    cx.run_until_parked();
}

fn attach(cx: &mut TestAppContext, o: &Opened, id: &SessionId, names: &[&str]) {
    let paths: Vec<PathBuf> = names.iter().map(|n| o.proj().join(n)).collect();
    let agents = agents(cx, o);
    cx.update(|cx| agents.update(cx, |a, cx| a.attach_paths(id, &paths, cx)));
    cx.run_until_parked();
}

/// The files that reached the agent.
fn sent_files(script: &Script) -> Vec<String> {
    let calls = script.calls().into_iter();
    calls
        .filter(|c| c.starts_with("prompt/part:") && c.contains("file://"))
        .collect()
}

/// The chat as it is written to the disk.
fn saved(cx: &mut TestAppContext, o: &Opened, id: &SessionId) -> String {
    let agents = agents(cx, o);
    cx.update(|cx| {
        let s = agents.read(cx).session(id).unwrap();
        let chat = SavedSession::from_live(&s.info, &s.conversation, &s.review);
        serde_json::to_string(&chat).unwrap()
    })
}

/// The row of a tool call, its group unfolded.
fn row(cx: &mut TestAppContext, o: &Opened, id: &SessionId, call: &str) -> usize {
    let ix = index_of(cx, o, id, |e| matches!(e, Entry::Tool(t) if t.id == call));
    if present(cx, o.window, &format!("tool-group-{ix}")) {
        click(cx, o.window, &format!("tool-group-{ix}"));
    }
    ix
}

#[gpui_kit::test]
fn a_secret_file_is_allowed_on_its_card_only(cx: &mut TestAppContext) {
    let (o, script, id) = opened(cx);
    set(cx, &o, "permissions.mode", "auto".into());
    let ask = |cx: &mut TestAppContext, text: &str| {
        send(cx, &o, &id, text);
        wait_until(cx, "the request", |cx| {
            state(cx, &o, &id) == SessionState::NeedsApproval
        });
        index_of(cx, &o, &id, |e| e.pending_request().is_some())
    };
    let card = ask(cx, "read");
    let title = label(cx, o.window, &format!("sandbox-ask-{card}"));
    assert_eq!(title, "Read the secret file .env?");
    let path = label(cx, o.window, &format!("sandbox-ask-command-{card}"));
    assert_eq!(path, o.proj().join(".env").to_string_lossy());
    let warns = label(cx, o.window, &format!("sandbox-ask-warns-{card}"));
    assert_eq!(warns, "Its contents then go to the agent and its provider.");
    focus_composer(cx, &o, &id);
    press(cx, &o, "enter");
    assert_eq!(state(cx, &o, &id), SessionState::NeedsApproval);

    // Once: the next read asks again.
    press(cx, &o, "1");
    wait_idle(cx, &o, &id);
    let read = row(cx, &o, &id, "r1");
    let not_kept = label(cx, o.window, &format!("tool-not-kept-{read}"));
    assert_eq!(not_kept, "contents not kept");
    assert!(!saved(cx, &o, &id).contains("4711"));

    let card = ask(cx, "read again");
    click(cx, o.window, &format!("permission-{card}-1"));
    wait_idle(cx, &o, &id);
    let answer = entries(cx, &o, &id).swap_remove(card);
    let Entry::Permission(answer) = answer else {
        panic!("{answer:?}");
    };
    assert!(format!("{:?}", answer.state).contains(coris_agent::FOR_SESSION));
    let asked = |script: &Script| {
        let calls = script.calls().into_iter();
        let calls = calls.filter(|c| c.starts_with("permission:"));
        calls.collect::<Vec<_>>()
    };
    let once = "permission:AllowOnce";
    assert_eq!(asked(&script), [once; 2]);
    // For the session: no card.
    send(cx, &o, &id, "read again");
    wait_until(cx, "the answer", |_| asked(&script).len() == 3);
    wait_idle(cx, &o, &id);
    assert_eq!(asked(&script), [once; 3]);
}

#[gpui_kit::test]
fn commands_read_a_secret_file_once_the_user_lets_them(cx: &mut TestAppContext) {
    let (o, script, id) = opened(cx);
    // Without the sandbox a failure says nothing of Coris.
    send_to(cx, &o, &id, "cat");
    let first = row(cx, &o, &id, "c1");
    let line = |ix: usize| format!("tool-could-not-read-{ix}");
    assert!(!present(cx, o.window, &line(first)));

    let file = o.proj().join(".env");
    let closed = move |script: &Script| {
        let last = script.calls().into_iter().rev();
        let mut last = last.filter(|c| c.starts_with("mcp:"));
        let last = last.next().unwrap();
        last.contains("denyRead") && last.contains(&format!("\"{}\"", file.display()))
    };
    switch(cx, &o, true);
    let id = claude(cx, &o, "cat");
    wait_idle(cx, &o, &id);
    assert!(closed(&script));
    let ix = row(cx, &o, &id, "c1");
    assert_eq!(label(cx, o.window, &line(ix)), "Could not read .env");
    let let_them = format!("tool-let-read-{ix}");
    for key in ["escape", "enter"] {
        click(cx, o.window, &let_them);
        press(cx, &o, key);
        assert!(!present(cx, o.window, "dialog-confirm"));
    }
    send_to(cx, &o, &id, "more");
    assert!(closed(&script));

    click(cx, o.window, &let_them);
    click(cx, o.window, "dialog-confirm");
    send_to(cx, &o, &id, "and more");
    assert!(!closed(&script));
    click(cx, o.window, "composer-sandbox");
    let secrets = label(cx, o.window, "sandbox-secrets");
    assert_eq!(secrets, "Cannot read secret files, such as .env");
    let open = label(cx, o.window, "sandbox-opened-file-0");
    assert_eq!(open, "Can read .env");
    click(cx, o.window, "sandbox-close-file-0");
    assert!(!present(cx, o.window, "sandbox-opened-file-0"));
    send_to(cx, &o, &id, "the last");
    assert!(closed(&script));
    let all = logged(cx, &o);
    let last: Vec<_> = all.iter().rev().take(2).rev().collect();
    let by = "You, for this session".to_owned();
    assert_eq!(
        last,
        [
            &(
                "Read .env in commands: Denied → Allowed".to_owned(),
                by.clone()
            ),
            &("Read .env in commands: Allowed → Denied".to_owned(), by),
        ]
    );
}

#[gpui_kit::test]
fn a_secret_file_is_sent_after_a_question(cx: &mut TestAppContext) {
    let (o, script, id) = opened(cx);
    attach(cx, &o, &id, &[".env", "notes.txt"]);
    send(cx, &o, &id, "look");
    let title = "Send .env to Claude Code?";
    assert_eq!(label(cx, o.window, "dialog-title"), title);
    // Cancel is the default and leaves the message where it is.
    press(cx, &o, "enter");
    assert!(!present(cx, o.window, "dialog-confirm"));
    assert!(present(cx, o.window, "attachment-1"));
    assert_eq!(prompts(&script), ["go"]);

    focus_composer(cx, &o, &id);
    press(cx, &o, "enter");
    click(cx, o.window, "dialog-other");
    wait_until(cx, "the message", |_| prompts(&script).len() == 2);
    wait_idle(cx, &o, &id);
    let sent = sent_files(&script);
    assert!(
        matches!(&*sent, [one] if one.contains("notes.txt")),
        "{sent:?}"
    );

    attach(cx, &o, &id, &[".env", "api/.env.local"]);
    send(cx, &o, &id, "both");
    let title = "Send 2 secret files to Claude Code?";
    assert_eq!(label(cx, o.window, "dialog-title"), title);
    click(cx, o.window, "dialog-confirm");
    wait_until(cx, "the message", |_| prompts(&script).len() == 3);
    wait_idle(cx, &o, &id);
    assert_eq!(sent_files(&script).len(), 3);
    assert!(!saved(cx, &o, &id).contains("4711"));

    // The file was all there was.
    attach(cx, &o, &id, &[".env"]);
    send(cx, &o, &id, "");
    click(cx, o.window, "dialog-other");
    assert!(!present(cx, o.window, "attachment-0"));
    assert_eq!(prompts(&script).len(), 3);

    // Nothing is asked where nothing is secret.
    attach(cx, &o, &id, &["notes.txt"]);
    send(cx, &o, &id, "plain");
    wait_until(cx, "the message", |_| prompts(&script).len() == 4);
}

#[gpui_kit::test]
fn a_mentioned_secret_file_is_asked_for_too(cx: &mut TestAppContext) {
    let (o, script, id) = opened(cx);
    let mention = |cx: &mut TestAppContext, text: &str| {
        focus_composer(cx, &o, &id);
        with(cx, o.window, |w, cx| w.input("@env.local", cx));
        wait_until(cx, "the file", |cx| present(cx, o.window, "mention-0"));
        press(cx, &o, "enter");
        with(cx, o.window, |w, cx| w.input(text, cx));
        press(cx, &o, "enter");
        assert!(label(cx, o.window, "dialog-title").contains(".env.local"));
    };
    mention(cx, "explain");
    click(cx, o.window, "dialog-other");
    wait_until(cx, "the message", |_| prompts(&script).len() == 2);
    wait_idle(cx, &o, &id);
    assert!(prompts(&script)[1].contains(".env.local"));
    assert!(sent_files(&script).is_empty());

    mention(cx, "again");
    click(cx, o.window, "dialog-confirm");
    wait_until(cx, "the message", |_| prompts(&script).len() == 3);
    wait_idle(cx, &o, &id);
    assert_eq!(sent_files(&script).len(), 1);
    let sent = logged(cx, &o).pop().unwrap();
    assert_eq!(sent, ("Send api/.env.local".into(), "You, once".into()));
    // It was sent, and is not kept.
    assert!(!saved(cx, &o, &id).contains("4711"));
}

#[gpui_kit::test]
fn a_new_session_asks_before_it_sends_a_secret_file(cx: &mut TestAppContext) {
    let (o, script, _) = opened(cx);
    let draft = |cx: &mut TestAppContext| {
        click(cx, o.window, "new-session");
        pick(cx, &o, "draft-agent", "draft-agent-claude-code");
        pick(cx, &o, "draft-where", "draft-where-folder");
        type_task(cx, o.window, "with a file");
        let paths = [o.proj().join(".env")];
        cx.update(|cx| {
            let draft = o.shell.read(cx).draft.clone().unwrap();
            draft.update(cx, |d, _| d.attach_paths(&paths));
        });
        send_draft(cx, &o);
        let title = "Send .env to Claude Code?";
        assert_eq!(label(cx, o.window, "dialog-title"), title);
    };
    draft(cx);
    press(cx, &o, "escape");
    assert!(present(cx, o.window, "new-session-draft"));
    assert_eq!(prompts(&script), ["go"]);
    for (n, (button, files)) in [("dialog-other", 0), ("dialog-confirm", 1)]
        .into_iter()
        .enumerate()
    {
        match n {
            0 => send_draft(cx, &o),
            _ => draft(cx),
        }
        click(cx, o.window, button);
        wait_until(cx, "the message", |_| prompts(&script).len() == n + 2);
        let id = selected(cx, &o);
        wait_idle(cx, &o, &id);
        assert_eq!(sent_files(&script).len(), files);
    }
}

#[gpui_kit::test]
fn the_page_lists_what_is_secret(cx: &mut TestAppContext) {
    let (o, _, _) = opened(cx);
    click(cx, o.window, "title-settings");
    click(cx, o.window, "settings-nav-permissions");
    let found = |cx: &mut TestAppContext, text: &str| {
        wait_until(cx, "the files", |cx| {
            present(cx, o.window, "perm-secrets-found")
                && label(cx, o.window, "perm-secrets-found") == text
        });
    };
    found(cx, "In proj: .env, api/.env.local");
    assert!(label(cx, o.window, "perm-secrets-own").starts_with(".env  "));
    let note = label(cx, o.window, "perm-secrets-note");
    assert!(
        note.ends_with("turn on Sandbox to keep them out."),
        "{note}"
    );

    let add = |cx: &mut TestAppContext, text: &str| {
        with(cx, o.window, |w, cx| {
            let field = o.shell.read(cx).permissions_page.secret.clone().unwrap();
            field.update(cx, |f, cx| f.set_value(text.to_owned(), w, cx));
            o.shell.update(cx, |s, cx| s.add_secret_file(w, cx));
        });
        cx.run_until_parked();
    };
    add(cx, "notes.txt");
    found(cx, "In proj: .env, api/.env.local, notes.txt");
    assert_eq!(label(cx, o.window, "perm-secret-0"), "notes.txt");
    // Only the user takes files out.
    click(cx, o.window, "general-scope-folder-0");
    add(cx, "!.env");
    assert!(!present(cx, o.window, "perm-secret-1"));
    assert!(!present(cx, o.window, "perm-secret-0-remove"));
    click(cx, o.window, "general-scope-user");
    add(cx, "!.env.local");
    found(cx, "In proj: .env, notes.txt");
    let remove = |cx: &mut TestAppContext| {
        with(cx, o.window, |w, cx| {
            o.shell.update(cx, |s, cx| s.remove_secret_file(0, w, cx))
        });
        cx.run_until_parked();
    };
    remove(cx);
    found(cx, "In proj: .env");
    remove(cx);
    found(cx, "In proj: .env, api/.env.local");
    let user = std::fs::read_to_string(o.dir.path().join("user/settings.json")).unwrap();
    assert!(!user.contains("secret_files"), "{user}");

    // An entry of the log leads to its pattern.
    add(cx, "notes.txt");
    let added = logged(cx, &o).pop().unwrap();
    assert_eq!(
        added,
        ("Secret files added: notes.txt".into(), "You · User".into())
    );
    assert!(!present(cx, o.window, "perm-marked"));
    let setting = Setting::SecretFile("notes.txt".into());
    with(cx, o.window, |w, cx| {
        o.shell
            .update(cx, |s, cx| s.show_permission(&setting, &Scope::User, w, cx))
    });
    assert!(present(cx, o.window, "perm-marked"));

    set(cx, &o, "permissions.sandbox", true.into());
    set(cx, &o, "permissions.read_secrets", json!("deny"));
    let note = label(cx, o.window, "perm-secrets-note");
    assert_eq!(
        note,
        "Agents cannot open these. Commands in the sandbox cannot read them."
    );
}
