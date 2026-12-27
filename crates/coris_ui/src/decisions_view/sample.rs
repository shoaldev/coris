//! The entries of `Decisions.dc.html`, for a picture of the tab.

use std::path::Path;

use coris_agent::decisions::{By, Change, Entry, Kind, Lasts, Outcome, Scope, Setting};
use coris_agent::now_millis;
use coris_agent::permissions::{Action, Mode, RuleKind};
use gpui_kit::{Context, Window};

use super::{Days, Gap, Menu, Pick, Row};
use crate::Shell;

const MINUTE: u64 = 60 * 1000;

fn entries(folder: &Path) -> Vec<Entry> {
    let today = Days::default().start(now_millis());
    let yesterday = Days::default().start(today - MINUTE);
    let here = || Scope::Folder(folder.to_path_buf());
    let rule = |pattern: &str, scope| By::Rules(vec![(pattern.into(), scope)]);
    let at = |day: u64, hour: u64, minute: u64| day + (hour * 60 + minute) * MINUTE + 7000;
    let of = |session: usize, entry: Entry| {
        let (title, agent) = [
            ("Add refund endpoint", "claude-code"),
            ("Fix flaky cart test", "codex"),
            ("Checkout copy review", "gemini"),
        ][session];
        Entry {
            session: Some(format!("sample-{session}")),
            title: Some(title.into()),
            agent: Some(agent.into()),
            folder: Some(folder.to_path_buf()),
            ..entry
        }
    };
    let changed = |at: u64, what: &str, by: By, change: Change| Entry {
        change: Some(change),
        ..Entry::new(at, Kind::Permissions, what, Outcome::Changed, by)
    };
    let change = |setting, before: &str, after: &str| Change {
        setting,
        before: before.into(),
        after: after.into(),
    };
    use Outcome::{Allowed, Cancelled, Denied, NotAsked};
    let mut all = Vec::new();
    for second in 0..6 {
        let test = "cargo test -p payments refund";
        let by = rule("cargo test *", Scope::User);
        let at = at(today, 16, 42) + second * 1000;
        all.push(of(0, Entry::new(at, Kind::Command, test, Allowed, by)));
    }
    let edits = By::Action(Action::Edit, here());
    let push = "git push --force origin agent/refund";
    let publish = "npm publish --dry-run --registry https://registry.npmjs.org --tag next";
    let message = "Message to \u{201c}Fix flaky cart test\u{201d}";
    let once = By::You(Lasts::Once);
    let removed = Setting::Rule(RuleKind::Deny, "rm -rf *".into());
    let file = folder.join(".coris/settings.json");
    all.extend([
        of(
            0,
            Entry::new(
                at(today, 16, 41),
                Kind::Edit,
                "src/routes/orders.rs",
                Allowed,
                edits,
            ),
        ),
        of(
            0,
            Entry::new(
                at(today, 16, 40),
                Kind::Command,
                "git status --short",
                NotAsked,
                By::Nobody,
            ),
        ),
        of(
            0,
            Entry::new(
                at(today, 16, 38),
                Kind::Command,
                push,
                Denied,
                rule("git push --force *", Scope::User),
            ),
        ),
        of(
            1,
            Entry::new(
                at(today, 16, 31),
                Kind::Command,
                publish,
                Allowed,
                rule("npm *", here()),
            ),
        ),
        of(
            1,
            Entry::new(
                at(today, 16, 30),
                Kind::Fetch,
                "registry.npmjs.org",
                Allowed,
                By::You(Lasts::Session),
            ),
        ),
        of(
            0,
            Entry::new(
                at(today, 16, 22),
                Kind::Command,
                "docker compose up -d db",
                Cancelled,
                By::Nobody,
            ),
        ),
        changed(
            at(today, 16, 20),
            "Default mode: Ask \u{2192} Auto",
            By::Here(Some(Scope::User)),
            change(Some((Setting::Mode, Scope::User)), "Ask", "Auto"),
        ),
        Entry {
            subagent: Some("Find flaky tests".into()),
            ..of(
                1,
                Entry::new(
                    at(today, 16, 12),
                    Kind::Command,
                    "rm -r node_modules",
                    Denied,
                    once.clone(),
                ),
            )
        },
        changed(
            at(today, 15, 44),
            "Deny rule removed: rm -rf *",
            By::Outside(file),
            change(Some((removed, here())), "Denied", "No such rule"),
        ),
        of(
            1,
            Entry::new(
                at(yesterday, 18, 4),
                Kind::Command,
                "pnpm test --filter cart",
                Allowed,
                By::Mode(Mode::Auto, Scope::User),
            ),
        ),
        of(
            2,
            Entry::new(
                at(yesterday, 17, 58),
                Kind::Command,
                "terraform apply",
                Denied,
                By::Restricted,
            ),
        ),
        of(
            0,
            Entry::new(at(yesterday, 17, 52), Kind::Session, message, Allowed, once),
        ),
    ]);
    all
}

impl Shell {
    /// The tab with nothing in it yet, then with the entries of the drawing.
    pub(crate) fn sample_decisions(
        &mut self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_decisions(None, window, cx);
        if query != "none" {
            let folder = self.workspace.projects[0].root.clone();
            self.log_decisions(entries(&folder), cx);
        }
    }

    /// The state that `query` names, once the entries show.
    pub(crate) fn sample_decisions_state(
        &mut self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (state, wanted) = match query {
            "asked" => ("open", "git status --short"),
            "subagent" => ("open", "rm -r node_modules"),
            "address" => ("open", "registry.npmjs.org"),
            "changed" => ("open", "Deny rule removed: rm -rf *"),
            "open" | "deny" | "new" => (query, "npm publish"),
            _ => (query, ""),
        };
        let Some(tab) = &mut self.decisions.tab else {
            return;
        };
        let is = |entries: &[Entry], row: &Row| matches!(row, Row::Entry(at, _) if entries[*at].what.starts_with(wanted));
        let row = tab.rows.iter().position(|r| is(&tab.read.entries, r));
        let entry = row.and_then(|ix| match tab.rows[ix] {
            Row::Entry(at, _) => Some(tab.read.entries[at].clone()),
            _ => None,
        });
        match state {
            "gap" => {
                let from = Days::default().start(now_millis()) + (16 * 60 + 23) * MINUTE;
                tab.read.gaps.push(Gap {
                    from,
                    to: from + 6 * MINUTE,
                    missing: 12,
                });
                tab.find();
            }
            "filter" => {
                self.pick_decisions(Pick::Kind(Some(Kind::Command)), window, cx);
                self.pick_decisions(
                    Pick::Decider(Some(coris_agent::decisions::Decider::Rule)),
                    window,
                    cx,
                );
            }
            "menu" => self.open_decisions_menu(Menu::Kind, window, cx),
            "more" => self.open_decisions_menu(Menu::More, window, cx),
            "clear" => self.ask_to_clear_decisions(window, cx),
            "rule" => {
                let scope = Scope::Folder(self.workspace.projects[0].root.clone());
                let rule = Setting::Rule(RuleKind::Allow, "npm *".into());
                self.show_permission(&rule, &scope, window, cx);
            }
            "deny" => {
                if let Some(entry) = entry {
                    self.ask_to_deny(&entry, window, cx);
                }
            }
            "open" | "new" => {
                if let Some(row) = row {
                    self.use_decision(row, cx);
                }
                if state == "new" {
                    let folder = self.workspace.projects[0].root.clone();
                    let mut late = entries(&folder);
                    late.truncate(3);
                    self.log_decisions(late, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }
}
