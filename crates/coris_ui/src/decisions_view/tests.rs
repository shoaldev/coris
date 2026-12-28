//! `094`: the tab, what an entry leads to, and what the window logs.

use coris_agent::decisions::{By, Entry, Kind, Outcome, Scope};
use coris_agent::testing::{Script, Step};
use coris_agent::{Entry as Said, SessionId, SessionState, ToolKind, ToolStatus, now_millis};
use coris_project::FsEvent;
use coris_settings::Scope as Layer;
use coris_workspace::StateStore;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ScrollDelta, TestAppContext, point, px};
use serde_json::json;

use super::{Menu, Row};
use crate::CenterTab;
use crate::agent_sessions::window_tests::{
    agents, answered, index_of, open_with, send, side_id, side_script, start, state, wait_idle,
    wait_until,
};
use crate::files::tests::Opened;
use crate::general_view::GeneralScope;
use crate::git_panel::tests::{click, label, present, with};
use crate::tests::deliver;

const RULES: &str = r#""permissions": { "rules": [
    { "kind": "allow", "pattern": "npm *" }, { "kind": "deny", "pattern": "rm *" }] }"#;

fn script() -> Script {
    let run = |id: &str, command: &str| {
        Step::tool(id, ToolKind::Run, command, ToolStatus::Completed).command(command)
    };
    Script::new()
        .supports_load(true, Vec::new())
        .on_prompt(
            "go",
            vec![
                run("t1", "git status"),
                Step::ask_command("t2", "npm publish --dry-run"),
                Step::ask_command("t3", "rm -r x"),
            ],
        )
        .on_prompt("run", vec![run("r1", "make"), run("r2", "make")])
        .on_prompt("ask", vec![Step::ask_command("a1", "cargo build")])
        .on_prompt("*", vec![Step::say("", &["ok"])])
}

fn open(cx: &mut TestAppContext) -> Opened {
    open_with(cx, script(), RULES, |_| {})
}

fn settled(cx: &mut TestAppContext, o: &Opened) {
    wait_until(cx, "the log to be written", |cx| {
        cx.update(|cx| !o.shell.read(cx).decisions.is_writing())
    });
}

fn show(cx: &mut TestAppContext, o: &Opened, session: Option<&SessionId>) {
    with(cx, o.window, |w, cx| {
        (o.shell).update(cx, |s, cx| s.show_decisions(session, w, cx))
    });
    settled(cx, o);
}

/// What is logged of permissions and secret files (`093`), the oldest first.
pub(crate) fn logged(cx: &mut TestAppContext, o: &Opened) -> Vec<(String, String)> {
    show(cx, o, None);
    cx.update(|cx| {
        let tab = o.shell.read(cx).decisions.tab.as_ref().unwrap();
        let entries = tab.read.entries.iter().rev();
        let of = entries.filter(|e| matches!(e.kind, Kind::Other | Kind::Permissions));
        of.map(|e| (e.what.clone(), e.by.label())).collect()
    })
}

/// What the rows say, without their times. The folder is trusted by each
/// test before Coris looks: that is no entry.
fn rows(cx: &mut TestAppContext, o: &Opened) -> Vec<String> {
    settled(cx, o);
    let count = cx.update(|cx| {
        let tab = o.shell.read(cx).decisions.tab.as_ref().unwrap();
        tab.rows.len()
    });
    let mut texts = Vec::new();
    for ix in 0..count {
        let id = format!("decision-{ix}");
        if present(cx, o.window, &id) {
            let text = label(cx, o.window, &id);
            texts.push(text.split_once(", ").unwrap().1.to_owned());
        }
    }
    texts
}

fn row_of(cx: &mut TestAppContext, o: &Opened, what: &str) -> usize {
    cx.update(|cx| {
        let tab = o.shell.read(cx).decisions.tab.as_ref().unwrap();
        let is = |r: &Row| matches!(r, Row::Entry(at, _) if tab.read.entries[*at].what == what);
        tab.rows.iter().position(is).unwrap()
    })
}

/// Opens the entry about `what`, and gives its row.
fn open_entry(cx: &mut TestAppContext, o: &Opened, what: &str) -> usize {
    let row = row_of(cx, o, what);
    click(cx, o.window, &format!("decision-{row}"));
    assert!(present(cx, o.window, &format!("decision-detail-{row}")));
    row
}

fn pick(cx: &mut TestAppContext, o: &Opened, menu: Menu, name: &str) {
    click(cx, o.window, menu.id());
    let at = cx.update(|cx| {
        let picks = o.shell.read(cx).decision_picks(menu, cx);
        let at = picks.iter().position(|(n, ..)| n == name);
        at.unwrap_or_else(|| panic!("no {name}"))
    });
    click(cx, o.window, &format!("select-row-{at}"));
    settled(cx, o);
}

fn press(cx: &mut TestAppContext, o: &Opened, key: &str) {
    with(cx, o.window, |w, cx| w.press(key, cx));
    cx.run_until_parked();
}

fn center(cx: &mut TestAppContext, o: &Opened) -> CenterTab {
    cx.update(|cx| o.shell.read(cx).center)
}

fn log(cx: &mut TestAppContext, o: &Opened, entries: Vec<Entry>) {
    cx.update(|cx| (o.shell).update(cx, |s, cx| s.log_decisions(entries, cx)));
    settled(cx, o);
}

fn command(at: u64, what: &str) -> Entry {
    Entry::new(at, Kind::Command, what, Outcome::NotAsked, By::Nobody)
}

const GO: [&str; 3] = [
    "denied, rm -r x, Rule rm * \u{b7} User, go, Fake",
    "allowed, npm publish --dry-run, Rule npm * \u{b7} User, go, Fake",
    "not asked, git status, go, Fake",
];

/// US1.1, US1.2, US1.4.
#[gpui_kit::test]
fn all_sessions_are_in_one_list_that_filters(cx: &mut TestAppContext) {
    let o = open(cx);
    show(cx, &o, None);
    assert!(present(cx, o.window, "decisions-none"));
    assert_eq!(label(cx, o.window, "decisions-count"), "0 entries");
    let first = start(cx, &o, "go");
    wait_idle(cx, &o, &first);
    let second = start(cx, &o, "ask");
    wait_until(cx, "the request", |cx| {
        state(cx, &o, &second) == SessionState::NeedsApproval
    });
    let ask = index_of(cx, &o, &second, |e| matches!(e, Said::Permission(_)));
    click(cx, o.window, &format!("permission-{ask}-0"));
    wait_idle(cx, &o, &second);

    show(cx, &o, None);
    let all = rows(cx, &o);
    assert_eq!(all[0], "allowed, cargo build, You, once, ask, Fake");
    assert_eq!(all[1..], GO);
    assert_eq!(label(cx, o.window, "decisions-count"), "4 entries");
    assert_eq!(
        label(cx, o.window, "decisions-list"),
        "Decisions, 4 entries"
    );

    let mut only = |menu: Menu, name: &str, want: &[&str]| {
        pick(cx, &o, menu, name);
        assert_eq!(rows(cx, &o), want, "{name}");
        let count = label(cx, o.window, "decisions-count");
        assert_eq!(count, format!("{} of 4", want.len()), "{name}");
        assert!(label(cx, o.window, menu.id()).contains(name));
        click(cx, o.window, "decisions-clear-filters");
        assert_eq!(rows(cx, &o).len(), 4);
    };
    only(Menu::Session, "ask", &[&all[0]]);
    only(Menu::Outcome, "Denied", &GO[..1]);
    only(Menu::Decider, "A rule", &GO[..2]);
    only(Menu::Decider, "Nobody", &GO[2..]);
    only(Menu::Kind, "Edits", &[]);
    let every: Vec<&str> = all.iter().map(String::as_str).collect();
    only(Menu::Time, "Last hour", &every);
    only(Menu::Folder, "proj", &every);
    only(Menu::Agent, "Fake", &every);

    // The text is looked for in what was done and in the rule.
    press(cx, &o, "secondary-f");
    with(cx, o.window, |w, cx| w.input("npm", cx));
    assert_eq!(rows(cx, &o), GO[1..2]);
    with(cx, o.window, |w, cx| w.input("x", cx));
    assert!(present(cx, o.window, "decisions-no-match"));
    press(cx, &o, "escape");
    assert_eq!(rows(cx, &o).len(), 4);

    // A session's menu opens it for that session.
    with(cx, o.window, |w, cx| {
        o.shell.update(cx, |s, cx| {
            s.run_session_item(&first, crate::session_menu::Item::Decisions, w, cx)
        })
    });
    assert_eq!(rows(cx, &o), GO);
}

/// US1.3, US1.5, FR-015.
#[gpui_kit::test]
fn an_entry_opens_in_place_and_leads_to_the_chat(cx: &mut TestAppContext) {
    let o = open(cx);
    let first = start(cx, &o, "go");
    wait_idle(cx, &o, &first);
    let second = start(cx, &o, "hello");
    wait_idle(cx, &o, &second);
    show(cx, &o, None);
    // With the keys: down to the first, open, close, the last.
    press(cx, &o, "down");
    press(cx, &o, "enter");
    let row = row_of(cx, &o, "rm -r x");
    assert!(present(cx, o.window, &format!("decision-detail-{row}")));
    assert_eq!(
        label(cx, o.window, &format!("decision-whole-{row}")),
        "rm -r x"
    );
    press(cx, &o, "escape");
    assert!(!present(cx, o.window, &format!("decision-detail-{row}")));
    press(cx, &o, "end");
    press(cx, &o, "secondary-c");
    let copied = cx.update(|cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied.as_deref(), Some("git status"));

    let row = open_entry(cx, &o, "npm publish --dry-run");
    assert!(!present(cx, o.window, &format!("decision-removed-{row}")));
    click(cx, o.window, "decision-open-chat");
    assert_eq!(center(cx, &o), CenterTab::Chat);
    let agents = agents(cx, &o);
    assert_eq!(
        cx.update(|cx| agents.read(cx).selected_id().cloned()),
        Some(first.clone())
    );

    // Also of a session that was archived.
    with(cx, o.window, |_, cx| {
        agents.update(cx, |a, cx| {
            a.close(&first, cx);
            a.select(&second, cx);
        })
    });
    show(cx, &o, None);
    open_entry(cx, &o, "git status");
    // What was not asked has no rule to show.
    assert!(!present(cx, o.window, "decision-show-rule"));
    click(cx, o.window, "decision-open-chat");
    assert_eq!(
        cx.update(|cx| agents.read(cx).selected_id().cloned()),
        Some(first)
    );
}

/// US2.
#[gpui_kit::test]
fn an_entry_leads_to_its_rule_and_can_deny_its_like(cx: &mut TestAppContext) {
    let o = open(cx);
    let id = start(cx, &o, "go");
    wait_idle(cx, &o, &id);
    show(cx, &o, None);
    open_entry(cx, &o, "npm publish --dry-run");
    click(cx, o.window, "decision-show-rule");
    assert_eq!(center(cx, &o), CenterTab::Settings);
    assert!(present(cx, o.window, "perm-marked"));
    let user = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let shell = o.shell.read(cx);
            assert_eq!(shell.general.scope, GeneralScope::User);
            shell.raw_rules(Layer::User).len()
        })
    };
    assert_eq!(user(cx), 2);
    // The next click takes the mark away; this one the rule.
    click(cx, o.window, "perm-rule-0-remove");
    assert!(!present(cx, o.window, "perm-marked"));
    assert_eq!(user(cx), 1);

    show(cx, &o, None);
    let row = open_entry(cx, &o, "npm publish --dry-run");
    assert!(present(cx, o.window, &format!("decision-removed-{row}")));
    assert!(!present(cx, o.window, "decision-show-rule"));

    click(cx, o.window, "decision-deny");
    let project = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let shell = o.shell.read(cx);
            shell.raw_rules(Layer::Project(&shell.workspace.projects[0].root))
        })
    };
    assert_eq!(label(cx, o.window, "deny-scope-0"), "User");
    press(cx, &o, "escape");
    assert_eq!((user(cx), project(cx).len()), (1, 0));

    // It says when the pattern would not have stopped this one.
    click(cx, o.window, "decision-deny");
    assert!(!present(cx, o.window, "deny-misses"));
    press(cx, &o, "secondary-a");
    with(cx, o.window, |w, cx| w.input("yarn *", cx));
    assert!(present(cx, o.window, "deny-misses"));
    press(cx, &o, "secondary-a");
    with(cx, o.window, |w, cx| w.input("npm publish *", cx));
    assert!(!present(cx, o.window, "deny-misses"));
    let folder = match present(cx, o.window, "deny-scope-2") {
        true => "deny-scope-2",
        false => "deny-scope-1",
    };
    assert_eq!(label(cx, o.window, folder), "proj");
    click(cx, o.window, folder);
    click(cx, o.window, "dialog-confirm");
    let rule = json!({ "kind": "deny", "pattern": "npm publish *" });
    assert_eq!(project(cx), [rule]);
    let toasts = with(cx, o.window, |w, cx| crate::toast::texts(w, cx));
    assert!(
        toasts
            .iter()
            .any(|t| t == "Deny rule `npm publish *` added \u{b7} proj")
    );

    // It counts from the next request on, and is an entry itself.
    with(cx, o.window, |w, cx| {
        o.shell.update(cx, |s, cx| s.show_session(&id, w, cx))
    });
    send(cx, &o, &id, "go");
    wait_idle(cx, &o, &id);
    show(cx, &o, None);
    let all = rows(cx, &o);
    assert_eq!(
        all[1],
        "denied, npm publish --dry-run, Rule npm publish * \u{b7} proj, go, Fake"
    );
    let added = "changed, Deny rule added: npm publish *, You \u{b7} proj";
    let removed = "changed, Allow rule removed: npm *, You \u{b7} User";
    // The fake agent's second "t1" is the call it already made.
    assert_eq!(all[2..4], [added, removed]);
    assert_eq!(all[4..], GO);
}

/// A side chat is in no list: its entries go with its main session.
#[gpui_kit::test]
fn a_side_chats_entries_go_with_its_main_session(cx: &mut TestAppContext) {
    let refused = vec![
        Step::ask_command("s1", "npm test"),
        Step::say("a", &["Because 402"]),
    ];
    let script = side_script().on_prompt("try", refused);
    let o = open_with(cx, script, RULES, |_| {});
    let main = start(cx, &o, "hello");
    wait_idle(cx, &o, &main);
    with(cx, o.window, |w, cx| {
        (o.shell).update(cx, |s, cx| s.open_side_chat(&main, None, w, cx))
    });
    let side = side_id(cx, &o, &main);
    let agents = agents(cx, &o);
    cx.update(|cx| agents.update(cx, |a, cx| a.send(&side, "try".into(), cx)))
        .unwrap();
    wait_until(cx, "the answer", |cx| answered(cx, &o, &side));
    wait_idle(cx, &o, &side);
    show(cx, &o, Some(&main));
    // Not by the rule `npm *`: a side chat changes nothing.
    assert_eq!(
        rows(cx, &o),
        ["denied, npm test, Side chat, Side chat, Fake"]
    );
}

/// US3.
#[gpui_kit::test]
fn what_the_user_and_files_change_is_listed(cx: &mut TestAppContext) {
    let o = open(cx);
    let id = start(cx, &o, "hello");
    wait_idle(cx, &o, &id);
    let root = cx.update(|cx| o.shell.read(cx).workspace.projects[0].root.clone());
    let trust = |cx: &mut TestAppContext, on: bool| {
        let root = root.clone();
        with(cx, o.window, |w, cx| {
            (o.shell).update(cx, |s, cx| s.set_folder_trust(root, on, w, cx))
        });
        cx.run_until_parked();
    };
    trust(cx, true);
    trust(cx, false);
    trust(cx, true);
    with(cx, o.window, |w, cx| {
        o.shell.update(cx, |s, cx| {
            s.write_general("permissions.mode", json!("auto"), w, cx)
        })
    });
    let agents = agents(cx, &o);
    cx.update(|cx| agents.update(cx, |a, cx| a.set_sandbox_off(&id, true, cx)));
    crate::files::tests::write(
        &o.proj(),
        ".coris/settings.json",
        r#"{ "permissions": { "edit": "deny" } }"#,
    );
    for dir in [o.proj(), o.proj().join(".coris")] {
        deliver(cx, o.window, &o.shell, FsEvent::DirChanged(dir));
    }
    show(cx, &o, None);
    pick(cx, &o, Menu::Kind, "Changes to permissions");
    assert_eq!(
        rows(cx, &o),
        [
            "changed, Edit files in the workspace: Not set \u{2192} Deny, Changed outside Coris",
            "changed, Sandbox: On \u{2192} Off, You, for this session, hello, Fake",
            "changed, Default mode: Not set \u{2192} Auto, You \u{b7} User",
            "changed, proj: Restricted \u{2192} Trusted, You",
            "changed, proj: Trusted \u{2192} Restricted, You",
        ]
    );
    open_entry(cx, &o, "Edit files in the workspace: Not set \u{2192} Deny");
    click(cx, o.window, "decision-show-rule");
    let shown = cx.update(|cx| o.shell.read(cx).general.scope.clone());
    assert_eq!(shown, GeneralScope::Folder(root));
    assert!(present(cx, o.window, "perm-marked"));
}

/// US4, FR-007.
#[gpui_kit::test]
fn the_log_is_cleared_and_goes_with_its_session(cx: &mut TestAppContext) {
    let o = open(cx);
    let first = start(cx, &o, "go");
    wait_idle(cx, &o, &first);
    let second = start(cx, &o, "run");
    wait_idle(cx, &o, &second);
    show(cx, &o, None);
    // Equal ones are one row, until it is clicked.
    let twice = "not asked, make, 2 times, run, Fake";
    assert_eq!(rows(cx, &o)[0], twice);
    click(cx, o.window, "decision-1");
    assert_eq!(rows(cx, &o)[..2], ["not asked, make, run, Fake"; 2]);

    let agents = agents(cx, &o);
    cx.update(|cx| agents.update(cx, |a, cx| a.delete(&first, cx)));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(5));
    wait_until(cx, "its entries to go", |cx| rows(cx, &o).len() == 2);

    click(cx, o.window, Menu::More.id());
    click(cx, o.window, "select-row-0");
    assert_eq!(
        label(cx, o.window, "dialog-text"),
        "All 2 entries of this workspace are deleted. Rules, settings, trust and chats stay as \
         they are."
    );
    // Cancel is the default.
    press(cx, &o, "enter");
    assert_eq!(rows(cx, &o).len(), 2);
    click(cx, o.window, Menu::More.id());
    click(cx, o.window, "select-row-0");
    click(cx, o.window, "dialog-confirm");
    settled(cx, &o);
    assert!(present(cx, o.window, "decisions-none"));
    assert!(cx.update(|cx| agents.read(cx).session(&second).is_some()));
}

/// US1.6.
#[gpui_kit::test]
fn new_entries_wait_while_the_user_reads_further_down(cx: &mut TestAppContext) {
    let o = open(cx);
    let now = now_millis();
    show(cx, &o, None);
    let old = (0..200).map(|n| command(now - 1000 - n, &format!("old {n}")));
    log(cx, &o, old.collect());
    assert_eq!(rows(cx, &o)[0], "not asked, old 0");
    // At the top they come in by themselves.
    log(cx, &o, vec![command(now, "one")]);
    assert_eq!(rows(cx, &o)[0], "not asked, one");
    assert!(!present(cx, o.window, "decisions-new"));

    with(cx, o.window, |w, cx| {
        let by = ScrollDelta::Pixels(point(px(0.), px(-1500.)));
        w.scroll("decisions-list", by, cx)
    });
    cx.run_until_parked();
    let seen = rows(cx, &o);
    log(
        cx,
        &o,
        vec![command(now + 1, "two"), command(now + 2, "three")],
    );
    assert_eq!(rows(cx, &o), seen);
    assert_eq!(label(cx, o.window, "decisions-new"), "2 new");
    click(cx, o.window, "decisions-new");
    assert_eq!(rows(cx, &o)[..2], ["not asked, three", "not asked, two"]);
    assert!(!present(cx, o.window, "decisions-new"));

    // Also while one is open.
    let row = open_entry(cx, &o, "two");
    log(cx, &o, vec![command(now + 3, "four")]);
    assert!(present(cx, o.window, &format!("decision-detail-{row}")));
    assert_eq!(label(cx, o.window, "decisions-new"), "1 new");
}

/// FR-006: the user is told once, and the agent goes on.
#[gpui_kit::test]
fn a_log_that_cannot_be_written_changes_no_decision(cx: &mut TestAppContext) {
    let o = open(cx);
    let broken = tempfile::tempdir().unwrap();
    let store = StateStore::open(broken.path()).unwrap();
    let unusable = store.decision_log();
    drop(store);
    for file in std::fs::read_dir(broken.path()).unwrap().flatten() {
        std::fs::remove_file(file.path()).unwrap();
        std::fs::create_dir(file.path()).unwrap();
    }
    cx.update(|cx| {
        (o.shell).update(cx, |s, _| s.decisions.log = std::sync::Arc::new(unusable));
    });
    let id = start(cx, &o, "go");
    wait_idle(cx, &o, &id);
    send(cx, &o, &id, "go");
    wait_idle(cx, &o, &id);
    settled(cx, &o);
    let refused = |e: &Said| matches!(e, Said::Permission(r) if r.state != coris_agent::PermissionState::Pending);
    index_of(cx, &o, &id, refused);
    let toasts = with(cx, o.window, |w, cx| crate::toast::texts(w, cx));
    let told = |t: &&String| t.starts_with("Decisions are not logged since ");
    assert_eq!(toasts.iter().filter(told).count(), 1, "{toasts:?}");
}

/// Coris closes while a request waits: it was cancelled.
#[gpui_kit::test]
fn a_request_that_waits_when_coris_closes_was_cancelled(cx: &mut TestAppContext) {
    let o = open(cx);
    let id = start(cx, &o, "ask");
    wait_until(cx, "the request", |cx| {
        state(cx, &o, &id) == SessionState::NeedsApproval
    });
    cx.update(|cx| o.shell.update(cx, |s, cx| s.close_decisions(cx)));
    show(cx, &o, None);
    assert_eq!(
        rows(cx, &o),
        ["cancelled, cargo build, Cancelled, ask, Fake"]
    );
}

/// Text made to deceive shows what hides in it; without a session there is
/// no chat to open.
#[gpui_kit::test]
fn hidden_characters_are_shown(cx: &mut TestAppContext) {
    let o = open(cx);
    show(cx, &o, None);
    log(cx, &o, vec![command(now_millis(), "ls\u{200b} \\\n  -l")]);
    assert_eq!(
        rows(cx, &o),
        ["not asked, ls\u{27e8}U+200B\u{27e9} \\ \u{23ce}   -l"]
    );
    click(cx, o.window, "decision-1");
    assert_eq!(
        label(cx, o.window, "decision-whole-1"),
        "ls\u{27e8}U+200B\u{27e9} \\\n  -l"
    );
    assert!(!present(cx, o.window, "decision-open-chat"));
}

/// SC-003, with room for a debug build: 50,000 entries.
#[gpui_kit::test]
fn many_entries_are_found_at_once(cx: &mut TestAppContext) {
    let o = open(cx);
    show(cx, &o, None);
    let now = now_millis();
    let many = (0..50_000).map(|n| command(now - n * 1000, &format!("cargo test {n}")));
    let rule = By::Rules(vec![("a".into(), Scope::User)]);
    let mut many: Vec<Entry> = many.collect();
    many[40_000].by = rule;
    log(cx, &o, many);
    let started = std::time::Instant::now();
    pick(cx, &o, Menu::Decider, "A rule");
    let took = started.elapsed();
    assert_eq!(rows(cx, &o).len(), 1);
    assert!(took < std::time::Duration::from_secs(5), "{took:?}");
}
