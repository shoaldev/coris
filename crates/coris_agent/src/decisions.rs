//! The log of what agents were allowed to do (`094`): one [`Entry`] for each
//! decision, for each command, edit and fetch that never asked, and for each
//! change to the permissions; and how the list finds and folds them. Where
//! the log is kept is `coris_workspace::decisions`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::permissions::{
    Action, Level, Mode, PermissionLayer, Rule, RuleKind, SandboxedCommands, always_rules, matches,
};
use crate::redact;

mod recorder;
#[cfg(test)]
mod tests;

pub(crate) use recorder::{Recorder, Session, left_open};

/// What a command or a path is cut at, in bytes.
pub const MAX_TEXT: usize = 4096;

/// What an entry is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Command,
    Edit,
    /// A fetch, or an address a command reaches for (`092`).
    Fetch,
    /// Something with another session (`089`, `090`).
    Session,
    /// A reading that asked, or a tool Coris does not know.
    Other,
    /// The user or a file changed what agents may do.
    Permissions,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Command,
        Kind::Edit,
        Kind::Fetch,
        Kind::Session,
        Kind::Other,
        Kind::Permissions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Command => "Commands",
            Kind::Edit => "Edits",
            Kind::Fetch => "Fetches and addresses",
            Kind::Session => "Sessions",
            Kind::Other => "Other",
            Kind::Permissions => "Changes to permissions",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Allowed,
    Denied,
    Cancelled,
    NotAsked,
    /// Of [`Kind::Permissions`].
    Changed,
}

impl Outcome {
    pub const ALL: [Outcome; 5] = [
        Outcome::Allowed,
        Outcome::Denied,
        Outcome::Cancelled,
        Outcome::NotAsked,
        Outcome::Changed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Outcome::Allowed => "Allowed",
            Outcome::Denied => "Denied",
            Outcome::Cancelled => "Cancelled",
            Outcome::NotAsked => "Not asked",
            Outcome::Changed => "Changed",
        }
    }
}

/// Where a rule or a value is written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Nowhere: Coris's own value.
    #[default]
    Default,
    User,
    Workspace,
    Folder(PathBuf),
}

impl Scope {
    pub fn label(&self) -> String {
        match self {
            Scope::Default => "Default".into(),
            Scope::User => "User".into(),
            Scope::Workspace => "Workspace".into(),
            Scope::Folder(path) => folder_name(path),
        }
    }
}

/// Which layer a decision's values came from, kept beside them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Origins {
    pub mode: Scope,
    pub actions: HashMap<Action, Scope>,
    /// By the pattern; a rule in two layers counts for the first.
    pub allow: HashMap<String, Scope>,
    pub deny: HashMap<String, Scope>,
}

impl Origins {
    pub fn allowed(&self, pattern: &str) -> (String, Scope) {
        let scope = self.allow.get(pattern).cloned();
        (pattern.to_owned(), scope.unwrap_or_default())
    }

    pub fn denied(&self, pattern: &str) -> (String, Scope) {
        let scope = self.deny.get(pattern).cloned();
        (pattern.to_owned(), scope.unwrap_or_default())
    }
}

pub fn folder_name(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => path.display().to_string(),
    }
}

/// How long an answer of the user holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lasts {
    Once,
    Session,
    Always,
}

/// What decided, as the decision itself knew it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    You(Lasts),
    /// One for each command of the line, without those that repeat.
    Rules(Vec<(String, Scope)>),
    Action(Action, Scope),
    Mode(Mode, Scope),
    /// Every action is set to Deny.
    AllDenied,
    Sandbox,
    Restricted,
    /// Side chats change nothing (`029`).
    SideChat,
    /// The tool is turned off in Settings (`051`).
    ToolOff,
    /// The user, in Coris, where it is written if it is a setting.
    Here(Option<Scope>),
    /// A settings file that was not changed in Coris.
    Outside(PathBuf),
    Nobody,
}

/// The choices of the filter "Decided by".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Decider {
    You,
    Rule,
    Action,
    Mode,
    Else,
    Nobody,
}

impl Decider {
    pub const ALL: [Decider; 6] = [
        Decider::You,
        Decider::Rule,
        Decider::Action,
        Decider::Mode,
        Decider::Else,
        Decider::Nobody,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Decider::You => "You",
            Decider::Rule => "A rule",
            Decider::Action => "An action",
            Decider::Mode => "A mode",
            Decider::Else => "Something else",
            Decider::Nobody => "Nobody",
        }
    }
}

impl By {
    /// As the list shows it; a rule's pattern stands in backticks.
    pub fn label(&self) -> String {
        match self {
            By::You(Lasts::Once) => "You, once".into(),
            By::You(Lasts::Session) => "You, for this session".into(),
            By::You(Lasts::Always) => "You, always".into(),
            By::Rules(rules) => match rules.as_slice() {
                [(pattern, scope)] => format!("Rule `{pattern}` · {}", scope.label()),
                [(_, first), rest @ ..] if rest.iter().all(|(_, s)| s == first) => {
                    format!("{} rules · {}", rules.len(), first.label())
                }
                _ => format!("{} rules", rules.len()),
            },
            By::Action(action, scope) => format!("Action {} · {}", action.label(), scope.label()),
            By::Mode(mode, _) => format!("Mode {}", mode_label(*mode)),
            By::AllDenied => "Every action set to Deny".into(),
            By::Sandbox => "In the sandbox".into(),
            By::Restricted => "Restricted folder".into(),
            By::SideChat => "Side chat".into(),
            By::ToolOff => "Tool turned off".into(),
            By::Here(Some(scope)) => format!("You · {}", scope.label()),
            By::Here(None) => "You".into(),
            By::Outside(_) => "Changed outside Coris".into(),
            By::Nobody => "Nobody".into(),
        }
    }

    pub fn decider(&self) -> Decider {
        match self {
            By::You(_) | By::Here(_) => Decider::You,
            By::Rules(_) => Decider::Rule,
            By::Action(..) => Decider::Action,
            By::Mode(..) => Decider::Mode,
            By::Nobody => Decider::Nobody,
            By::AllDenied
            | By::Sandbox
            | By::Restricted
            | By::SideChat
            | By::ToolOff
            | By::Outside(_) => Decider::Else,
        }
    }
}

pub fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Ask => "Ask",
        Mode::AcceptEdits => "Accept edits",
        Mode::Auto => "Auto",
    }
}

/// Where an entry is in the chat of its session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// The id of the tool call.
    Call(String),
    /// [`crate::between::SessionStep::at`].
    Step(u64),
}

/// A value of the permissions, for the way back to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Mode,
    Action(Action),
    Rule(RuleKind, String),
    Sandbox,
    SandboxedCommands,
    /// A pattern of the secret files (`093`).
    SecretFile(String),
}

/// What a change to the permissions was, for the entry's details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// `None` for trust, a folder's contents and the sandbox of one session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setting: Option<(Setting, Scope)>,
    pub before: String,
    pub after: String,
}

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix milliseconds.
    pub at: u64,
    pub kind: Kind,
    /// The command, path, address or other thing, masked and cut.
    pub what: String,
    pub outcome: Outcome,
    pub by: By,
    /// The sub-agent of the session that wanted it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    /// The rest is filled in by the window, which knows the session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Shown for a session that is in no list, such as a side chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The agent's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
}

impl Entry {
    pub fn new(at: u64, kind: Kind, what: &str, outcome: Outcome, by: By) -> Self {
        Entry {
            at,
            kind,
            what: safe(what, &[]),
            outcome,
            by,
            subagent: None,
            place: None,
            change: None,
            session: None,
            title: None,
            agent: None,
            folder: None,
        }
    }

    /// A change to what agents may do that is no value of a settings layer.
    pub fn changed(at: u64, what: &str, before: &str, after: &str) -> Self {
        let text = format!("{what}: {before} → {after}");
        Entry {
            change: Some(Change {
                setting: None,
                before: before.to_owned(),
                after: after.to_owned(),
            }),
            ..Entry::new(
                at,
                Kind::Permissions,
                &text,
                Outcome::Changed,
                By::Here(None),
            )
        }
    }

    /// Whether the list shows them as one, when they follow each other.
    fn same_as(&self, other: &Entry) -> bool {
        self.what == other.what
            && self.outcome == other.outcome
            && self.kind == other.kind
            && self.session == other.session
            && self.by == other.by
            && self.subagent == other.subagent
            && self.change == other.change
    }
}

/// `text` as the log keeps it: masked as in the traffic log, then cut.
fn safe(text: &str, secrets: &[String]) -> String {
    let mut text = redact(text, secrets);
    if text.len() > MAX_TEXT {
        let end = (0..=MAX_TEXT).rev().find(|i| text.is_char_boundary(*i));
        text.truncate(end.unwrap_or(0));
        text.push('…');
    }
    text
}

/// One entry for each value that differs between two states of a layer.
pub fn layer_changes(
    before: &PermissionLayer,
    after: &PermissionLayer,
    scope: &Scope,
    by: &By,
    at: u64,
) -> Vec<Entry> {
    let mut found = Vec::new();
    let mut add = |setting: Setting, what: String, before: String, after: String| {
        found.push(Entry {
            change: Some(Change {
                setting: Some((setting, scope.clone())),
                before,
                after,
            }),
            ..Entry::new(at, Kind::Permissions, &what, Outcome::Changed, by.clone())
        });
    };
    let mut value = |setting: Setting, name: &str, before: &str, after: &str| {
        if before != after {
            let what = format!("{name}: {before} → {after}");
            add(setting, what, before.to_owned(), after.to_owned());
        }
    };
    let mode = |m: Option<Mode>| m.map_or(NOT_SET, mode_label);
    let name = "Default mode";
    value(Setting::Mode, name, mode(before.mode), mode(after.mode));
    let on = |v: Option<bool>| v.map_or(NOT_SET, |on| if on { "On" } else { "Off" });
    value(
        Setting::Sandbox,
        "Sandbox",
        on(before.sandbox),
        on(after.sandbox),
    );
    let commands = |v: Option<SandboxedCommands>| match v {
        None => NOT_SET,
        Some(SandboxedCommands::Allow) => "Allow",
        Some(SandboxedCommands::AsRunCommand) => "As “Run terminal commands”",
    };
    value(
        Setting::SandboxedCommands,
        "Commands in the sandbox",
        commands(before.sandboxed_commands),
        commands(after.sandboxed_commands),
    );
    let level = |v: Option<Level>| v.map_or(NOT_SET, level_label);
    for (ix, action) in Action::ALL.into_iter().enumerate() {
        value(
            Setting::Action(action),
            action.label(),
            level(before.actions[ix]),
            level(after.actions[ix]),
        );
    }
    let mut files = |of: &[String], than: &[String], (word, before, after): (&str, &str, &str)| {
        for pattern in of.iter().filter(|p| !than.contains(p)) {
            add(
                Setting::SecretFile(pattern.clone()),
                format!("Secret files {word}: {pattern}"),
                before.to_owned(),
                after.to_owned(),
            );
        }
    };
    let (none, some) = ("Not in the list", "In the list");
    let (old, new) = (&before.secret_files, &after.secret_files);
    files(new, old, ("added", none, some));
    files(old, new, ("removed", some, none));
    let mut rules = |of: &[Rule], than: &[Rule], word: &str| {
        for rule in of.iter().filter(|r| !than.contains(r)) {
            let (name, done) = match rule.kind {
                RuleKind::Allow => ("Allow", "Allowed"),
                RuleKind::Deny => ("Deny", "Denied"),
            };
            let (none, some) = ("No such rule".to_owned(), done.to_owned());
            let (before, after) = match word {
                "added" => (none, some),
                _ => (some, none),
            };
            add(
                Setting::Rule(rule.kind, rule.pattern.clone()),
                format!("{name} rule {word}: {}", rule.pattern),
                before,
                after,
            );
        }
    };
    rules(&after.rules, &before.rules, "added");
    rules(&before.rules, &after.rules, "removed");
    found
}

const NOT_SET: &str = "Not set";

fn level_label(level: Level) -> &'static str {
    match level {
        Level::Allow => "Allow",
        Level::Ask => "Ask",
        Level::Deny => "Deny",
    }
}

/// Whether the rule or value that decided is still written where it was.
/// `layer` is the one of the scope now.
pub fn still_there(setting: &Setting, scope: &Scope, layer: &PermissionLayer) -> bool {
    if *scope == Scope::Default {
        return true;
    }
    match setting {
        Setting::Mode => layer.mode.is_some(),
        Setting::Action(action) => Action::ALL
            .iter()
            .position(|a| a == action)
            .is_some_and(|ix| layer.actions[ix].is_some()),
        Setting::Rule(kind, pattern) => layer
            .rules
            .iter()
            .any(|r| r.kind == *kind && r.pattern == *pattern),
        Setting::Sandbox => layer.sandbox.is_some(),
        Setting::SandboxedCommands => layer.sandboxed_commands.is_some(),
        Setting::SecretFile(pattern) => layer.secret_files.contains(pattern),
    }
}

impl Entry {
    /// The setting that decided or was changed, and where it is written.
    pub fn setting(&self) -> Option<(Setting, Scope)> {
        if let Some(change) = &self.change {
            return change.setting.clone();
        }
        let kind = match self.outcome {
            Outcome::Denied => RuleKind::Deny,
            _ => RuleKind::Allow,
        };
        match &self.by {
            By::Rules(rules) => {
                let (pattern, scope) = rules.first()?;
                Some((Setting::Rule(kind, pattern.clone()), scope.clone()))
            }
            By::Action(action, scope) => Some((Setting::Action(*action), scope.clone())),
            By::Mode(_, scope) => Some((Setting::Mode, scope.clone())),
            _ => None,
        }
    }

    /// The Deny rule "Deny Such Commands…" starts with: the first words of
    /// the command, as "Always allow" takes them.
    pub fn deny_pattern(&self) -> Option<String> {
        if self.kind != Kind::Command {
            return None;
        }
        let line = self.what.trim_end_matches('…');
        Some(match always_rules(line).as_slice() {
            [one] => one.clone(),
            // A Deny rule holds for a whole line as soon as one of its
            // commands matches: the last one is what the line is for.
            [.., last] => last.clone(),
            [] => line.to_owned(),
        })
    }

    /// Whether a Deny rule with this pattern refuses the entry's command.
    pub fn denied_by(&self, pattern: &str) -> bool {
        let split = crate::permissions::split_command(&self.what);
        (split.commands.iter().chain(&split.inner)).any(|c| matches(pattern.trim(), c))
    }
}

/// What the list shows; all that is chosen must hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    pub since: Option<u64>,
    pub session: Option<String>,
    pub folder: Option<PathBuf>,
    pub agent: Option<String>,
    pub kind: Option<Kind>,
    pub outcome: Option<Outcome>,
    pub decider: Option<Decider>,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        self.chosen() == 0 && self.text.trim().is_empty()
    }

    /// How many choices are made, beside the text.
    pub fn chosen(&self) -> usize {
        [
            self.since.is_some(),
            self.session.is_some(),
            self.folder.is_some(),
            self.agent.is_some(),
            self.kind.is_some(),
            self.outcome.is_some(),
            self.decider.is_some(),
        ]
        .into_iter()
        .filter(|on| *on)
        .count()
    }

    /// The places in `entries` of those that match.
    pub fn find(&self, entries: &[Entry]) -> Vec<usize> {
        let text = self.text.trim().to_lowercase();
        let of = |e: &Entry| {
            self.since.is_none_or(|since| e.at >= since)
                && (self.session.is_none() || self.session == e.session)
                && (self.folder.is_none() || self.folder == e.folder)
                && (self.agent.is_none() || self.agent == e.agent)
                && self.kind.is_none_or(|k| k == e.kind)
                && self.outcome.is_none_or(|o| o == e.outcome)
                && self.decider.is_none_or(|d| d == e.by.decider())
                && (text.is_empty()
                    || e.what.to_lowercase().contains(&text)
                    || matches!(&e.by, By::Rules(rules)
                        if rules.iter().any(|(p, _)| p.to_lowercase().contains(&text))))
        };
        (entries.iter().enumerate())
            .filter(|(_, e)| of(e))
            .map(|(ix, _)| ix)
            .collect()
    }
}

/// Puts equal entries that follow each other together: the place in `found`
/// of the first of each, and how many there are. Never over two days, which
/// `day` tells apart.
pub fn fold(entries: &[Entry], found: &[usize], day: impl Fn(u64) -> i64) -> Vec<(usize, usize)> {
    let mut folds: Vec<(usize, usize)> = Vec::new();
    for (ix, at) in found.iter().enumerate() {
        let entry = &entries[*at];
        if let Some((first, count)) = folds.last_mut()
            && let last = &entries[found[*first + *count - 1]]
            && entry.same_as(last)
            && day(entry.at) == day(last.at)
        {
            *count += 1;
        } else {
            folds.push((ix, 1));
        }
    }
    folds
}
