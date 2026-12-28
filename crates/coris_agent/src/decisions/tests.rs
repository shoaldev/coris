use serde_json::json;

use super::*;

fn command(at: u64, what: &str, by: By) -> Entry {
    Entry::new(at, Kind::Command, what, Outcome::Allowed, by)
}

fn rule(pattern: &str) -> By {
    By::Rules(vec![(pattern.into(), Scope::User)])
}

fn layer(value: serde_json::Value) -> PermissionLayer {
    PermissionLayer::parse(&value).0
}

#[test]
fn what_decided_reads_as_drawn() {
    let api = || Scope::Folder("/code/api".into());
    let two = |a: Scope, b: Scope| By::Rules(vec![("a *".into(), a), ("b *".into(), b)]);
    for (by, text) in [
        (By::You(Lasts::Once), "You, once"),
        (By::You(Lasts::Session), "You, for this session"),
        (By::You(Lasts::Always), "You, always"),
        (rule("cargo test *"), "Rule `cargo test *` · User"),
        (two(Scope::User, Scope::User), "2 rules · User"),
        (two(Scope::User, api()), "2 rules"),
        (
            By::Action(Action::RunCommand, api()),
            "Action Run terminal commands · api",
        ),
        (By::Mode(Mode::Auto, Scope::User), "Mode Auto"),
        (By::Restricted, "Restricted folder"),
        (By::Sandbox, "In the sandbox"),
        (By::Here(Some(Scope::Workspace)), "You · Workspace"),
    ] {
        assert_eq!(by.label(), text);
    }
}

#[test]
fn long_text_is_cut_and_a_token_is_masked() {
    let long = "é".repeat(MAX_TEXT);
    let cut = command(1, &long, By::Nobody).what;
    assert!(cut.len() <= MAX_TEXT + '…'.len_utf8() && cut.ends_with('…'));
    let entry = command(1, "curl -H 'Bearer abc123'", By::Nobody);
    assert_eq!(entry.what, "curl -H 'Bearer ‹redacted›");
    assert_eq!(safe("say hunter22", &["hunter22".into()]), "say ‹redacted›");
}

#[test]
fn each_value_that_changed_is_an_entry() {
    let before = layer(json!({ "mode": "ask", "edit": "ask",
        "secret_files": ["a.json"],
        "rules": [{ "kind": "deny", "pattern": "rm *" }] }));
    let after = layer(json!({ "mode": "auto", "edit": "ask", "sandbox": true,
        "run_command": "allow", "read_secrets": "deny", "secret_files": ["b.json"], "rules": [{ "kind": "allow", "pattern": "npm *" }] }));
    let by = By::Outside("/w/.coris/settings.json".into());
    let found = layer_changes(&before, &after, &Scope::Workspace, &by, 7);
    let texts: Vec<&str> = found.iter().map(|e| e.what.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Default mode: Ask → Auto",
            "Sandbox: Not set → On",
            "Read secret files: Not set → Deny",
            "Run terminal commands: Not set → Allow",
            "Secret files added: b.json",
            "Secret files removed: a.json",
            "Allow rule added: npm *",
            "Deny rule removed: rm *",
        ]
    );
    assert!(found.iter().all(|e| e.by == by && e.at == 7));
    assert!(found.iter().all(|e| e.outcome == Outcome::Changed));
    let removed = found[7].change.as_ref().unwrap();
    assert_eq!(
        (removed.before.as_str(), removed.after.as_str()),
        ("Denied", "No such rule")
    );
    let (file, scope) = found[4].setting().unwrap();
    assert!(still_there(&file, &scope, &after) && !still_there(&file, &scope, &before));
    assert!(layer_changes(&after, &after, &Scope::User, &by, 7).is_empty());
}

#[test]
fn an_entry_knows_its_setting_and_whether_it_is_still_there() {
    let entry = command(1, "npm publish", rule("npm *"));
    let (setting, scope) = entry.setting().unwrap();
    let now = layer(json!({ "rules": [{ "kind": "allow", "pattern": "npm *" }] }));
    assert!(still_there(&setting, &scope, &now));
    assert!(!still_there(&setting, &scope, &PermissionLayer::default()));
    // A Deny rule with the same pattern is another rule.
    let deny = layer(json!({ "rules": [{ "kind": "deny", "pattern": "npm *" }] }));
    assert!(!still_there(&setting, &scope, &deny));
    let mode = By::Mode(Mode::Auto, Scope::Default);
    let (setting, scope) = command(1, "ls", mode).setting().unwrap();
    assert!(still_there(&setting, &scope, &PermissionLayer::default()));
    assert_eq!(command(1, "ls", By::Nobody).setting(), None);
}

#[test]
fn a_deny_rule_is_suggested_for_commands_only() {
    let pattern = |line: &str| command(1, line, By::Nobody).deny_pattern().unwrap();
    assert_eq!(pattern("npm publish --dry-run"), "npm publish *");
    assert_eq!(pattern("cd web && npm publish"), "npm publish *");
    // No prefix can be taken: the line itself.
    assert_eq!(pattern("echo $(rm x)"), "echo $(rm x)");
    let entry = command(1, "cd web && npm publish", By::Nobody);
    assert!(entry.denied_by("npm publish *"));
    assert!(!entry.denied_by("npm test *"));
    let edit = Entry::new(1, Kind::Edit, "a.rs", Outcome::Allowed, By::Nobody);
    assert_eq!(edit.deny_pattern(), None);
}

#[test]
fn all_that_is_chosen_must_hold() {
    let mut other = command(20, "ls", By::You(Lasts::Once));
    other.session = Some("b".into());
    other.outcome = Outcome::Denied;
    let mut first = command(10, "npm test", rule("NPM *"));
    first.session = Some("a".into());
    first.agent = Some("codex".into());
    first.folder = Some("/w/web".into());
    let entries = [first, other];
    let find = |filter: Filter| filter.find(&entries);
    let none = Filter::default;
    assert_eq!(find(none()), [0, 1]);
    let text = |t: &str| Filter {
        text: t.into(),
        ..none()
    };
    assert_eq!(find(text(" LS ")), [1]);
    // Also in the rule.
    assert_eq!(find(text("npm *")), [0]);
    for (filter, found) in [
        (
            Filter {
                since: Some(15),
                ..none()
            },
            1,
        ),
        (
            Filter {
                session: Some("a".into()),
                ..none()
            },
            0,
        ),
        (
            Filter {
                agent: Some("codex".into()),
                ..none()
            },
            0,
        ),
        (
            Filter {
                folder: Some("/w/web".into()),
                ..none()
            },
            0,
        ),
        (
            Filter {
                outcome: Some(Outcome::Denied),
                ..none()
            },
            1,
        ),
        (
            Filter {
                decider: Some(Decider::Rule),
                ..none()
            },
            0,
        ),
    ] {
        assert_eq!(filter.chosen(), 1);
        assert_eq!(filter.find(&entries), [found]);
        let both = Filter {
            kind: Some(Kind::Edit),
            ..filter
        };
        assert!(both.find(&entries).is_empty());
    }
}

#[test]
fn equal_entries_in_a_row_fold_but_not_over_two_days() {
    let entries: Vec<Entry> = [(31, "a"), (30, "a"), (20, "a"), (19, "b"), (18, "a")]
        .map(|(at, what)| command(at, what, By::Nobody))
        .into();
    let all: Vec<usize> = (0..entries.len()).collect();
    let folds = fold(&entries, &all, |at| (at / 10) as i64);
    assert_eq!(folds, [(0, 2), (2, 1), (3, 1), (4, 1)]);
    // What a filter leaves out does not part them.
    let found = [0, 1, 4];
    assert_eq!(fold(&entries, &found, |_| 0), [(0, 3)]);
}

/// SC-003, with room for a debug build.
#[test]
fn fifty_thousand_entries_are_read_and_filtered_quickly() {
    let lines: Vec<String> = (0..50_000)
        .map(|n| {
            let entry = command(n, &format!("cargo test -p crate_{n}"), rule("cargo test *"));
            serde_json::to_string(&entry).unwrap()
        })
        .collect();
    let start = std::time::Instant::now();
    let entries: Vec<Entry> = (lines.iter())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let read = start.elapsed();
    let filter = Filter {
        text: "crate_4999".into(),
        ..Filter::default()
    };
    let start = std::time::Instant::now();
    let found = filter.find(&entries);
    assert_eq!(found.len(), 11);
    fold(&entries, &found, |_| 0);
    let filtered = start.elapsed();
    eprintln!("read {read:?}, filtered {filtered:?}");
    assert!(filtered.as_millis() < 500 && read.as_secs() < 5);
}

/// Logged when it is decided, once; reading that no one was asked about and
/// the text of a message never are.
#[test]
fn a_step_between_sessions_is_an_entry_of_its_own() {
    use crate::between::{By as Between, How, Peer, SessionCall, SessionStep, StepState, Why};
    let mut recorder = Recorder::default();
    let mut tell = |new: bool, at: u64, call: SessionCall, state: StepState| {
        let step = SessionStep {
            id: crate::RequestId(at),
            at,
            tool_call: None,
            call,
            with: Some(Peer {
                id: crate::SessionId("b".into()),
                title: "Cart".into(),
                agent: "Codex".into(),
            }),
            state,
        };
        let change = match new {
            true => crate::Change::Appended(0),
            false => crate::Change::Changed(0),
        };
        let of = Session {
            conversation: &crate::Conversation::default(),
            workdir: Path::new("/w"),
            values: &Default::default(),
            secrets: &[],
        };
        let changes = [(change, crate::Entry::Session(Box::new(step)))];
        recorder.changed(&changes, &of)
    };
    let done = |by| StepState::Done {
        by,
        how: How::Started,
    };
    let text = || SessionCall::Message {
        text: "a private word".into(),
    };
    assert!(tell(true, 1, text(), StepState::Waiting).is_empty());
    let sent = tell(false, 1, text(), done(Between::Once));
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].what, "Message to “Cart”");
    assert_eq!(sent[0].by, By::You(Lasts::Once));
    assert_eq!(sent[0].place, Some(Place::Step(1)));
    assert!(tell(false, 1, text(), done(Between::Once)).is_empty());

    let refused = StepState::NotDone(Why::Settings);
    let refused = tell(true, 2, SessionCall::Archive, refused);
    let by = By::Action(Action::SessionArchive, Scope::Default);
    assert_eq!((refused[0].outcome, &refused[0].by), (Outcome::Denied, &by));

    assert!(tell(true, 3, text(), StepState::Held).is_empty());
    let ended = tell(false, 3, text(), StepState::NotDone(Why::TurnEnded));
    assert_eq!(ended[0].outcome, Outcome::Cancelled);

    let list = tell(true, 4, SessionCall::List, done(Between::Settings));
    assert!(list.is_empty());
}
