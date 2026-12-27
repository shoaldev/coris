//! Feeds the log of decisions (`094`) and keeps the tab in step with it. The
//! writing is done in the background: nothing here waits for it, and what
//! goes wrong with it changes no decision.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use coris_agent::decisions::{By, Entry, Kind, Outcome, Scope, layer_changes};
use coris_agent::now_millis;
use coris_agent::permissions::PermissionLayer;
use coris_workspace::WorkspaceKey;
use coris_workspace::decisions::{self as store, DecisionLog, NewDecision, Stored};
use gpui_kit::{Context, Task};

use super::{DecisionsTab, Gap, Read, clock};
use crate::Shell;
use crate::general_view::GeneralScope;
use crate::toast::{self, Toast};

/// The log and its tab, kept by the shell.
pub(crate) struct Decisions {
    pub(crate) log: Arc<DecisionLog>,
    pub(crate) tab: Option<DecisionsTab>,
    writing: Option<Task<()>>,
    /// More came while it was written.
    again: bool,
    /// Made while there was no workspace to log for.
    held: Vec<NewDecision>,
    /// The last write failed, and the user was told.
    told: bool,
    /// The layers of the permissions as they were looked at last, and the
    /// workspace they are of.
    seen: Option<(Option<WorkspaceKey>, HashMap<Scope, PermissionLayer>)>,
    /// The settings are read again because a file changed on the disk.
    pub(crate) from_disk: bool,
}

/// The permissions this Coris wrote last in each settings file: another of
/// its windows sees the file change and knows who it was.
#[derive(Default)]
struct WrittenHere(HashMap<PathBuf, PermissionLayer>);

impl gpui_kit::Global for WrittenHere {}

impl Decisions {
    pub(crate) fn new(log: DecisionLog) -> Self {
        Self {
            log: Arc::new(log),
            tab: None,
            writing: None,
            again: false,
            held: Vec::new(),
            told: false,
            seen: None,
            from_disk: false,
        }
    }

    #[cfg(test)]
    pub(super) fn is_writing(&self) -> bool {
        self.writing.is_some()
    }
}

/// Reads and decodes on a background thread.
fn read(
    log: &DecisionLog,
    key: &WorkspaceKey,
    after: i64,
    now: i64,
) -> Result<(u64, Read), String> {
    let store::Decisions { since, rows } = log.read(key, after, now).map_err(|e| e.to_string())?;
    let mut read = Read::default();
    for row in rows {
        read.last = read.last.max(row.id);
        match row.what {
            // Of a later version, or damaged: the others still show.
            Stored::Entry(json) => {
                if let Ok(entry) = serde_json::from_str(&json) {
                    read.ids.push(row.id);
                    read.entries.push(entry);
                }
            }
            Stored::Gap { from, missing } => read.gaps.push(Gap {
                from: from.max(0) as u64,
                to: row.at.max(0) as u64,
                missing,
            }),
        }
    }
    Ok((since.max(0) as u64, read))
}

impl Shell {
    pub(crate) fn log_decisions(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        if entries.is_empty() {
            return;
        }
        self.queue_decisions(&entries);
        self.write_decisions(cx);
    }

    fn queue_decisions(&mut self, entries: &[Entry]) {
        let new = entries.iter().filter_map(|entry| {
            Some(NewDecision {
                at: entry.at as i64,
                session: entry.session.clone(),
                json: serde_json::to_string(entry).ok()?,
            })
        });
        self.decisions.held.extend(new);
        if let Some(key) = self.workspace.key() {
            let held = std::mem::take(&mut self.decisions.held);
            self.decisions.log.add(&key, held);
        }
    }

    /// Writes what is queued, then brings the tab up to date.
    pub(crate) fn write_decisions(&mut self, cx: &mut Context<Self>) {
        if self.decisions.writing.is_some() {
            self.decisions.again = true;
            return;
        }
        let log = self.decisions.log.clone();
        let wanted = self.decisions.tab.as_ref().zip(self.workspace.key());
        let wanted = wanted.map(|(tab, key)| {
            let known = !tab.stale && tab.key.as_ref() == Some(&key);
            let after = match known {
                true => tab.read.last.max(tab.waiting.last),
                false => 0,
            };
            (key, after)
        });
        if let Some(tab) = &mut self.decisions.tab {
            tab.stale = false;
        }
        self.decisions.writing = Some(cx.spawn(async move |this, cx| {
            let work = cx.background_executor().spawn(async move {
                let now = now_millis() as i64;
                let written = log.run(now).map_err(|e| e.to_string());
                let found = wanted.map(|(key, after)| {
                    let read = read(&log, &key, after, now);
                    (key, after, read)
                });
                (written, found)
            });
            let (written, found) = work.await;
            this.update(cx, |this, cx| {
                this.decisions.writing = None;
                this.decisions_written(written, cx);
                if let Some((key, after, Ok((since, read)))) = found {
                    this.decisions_read(key, after, since, read, cx);
                }
                if std::mem::take(&mut this.decisions.again) {
                    this.write_decisions(cx);
                }
            })
            .ok();
        }));
    }

    /// Told once, until a write works again.
    fn decisions_written(&mut self, written: Result<(), String>, cx: &mut Context<Self>) {
        let told = std::mem::replace(&mut self.decisions.told, written.is_err());
        if let Err(error) = written
            && !told
        {
            let text = format!(
                "Decisions are not logged since {}: {error}. Agents go on as before.",
                clock(now_millis())
            );
            let handle = self.window;
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        toast::show(Toast::warning(text).wrap(), window, cx)
                    })
                    .ok();
            });
        }
    }

    fn decisions_read(
        &mut self,
        key: WorkspaceKey,
        after: i64,
        since: u64,
        read: Read,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = &mut self.decisions.tab else {
            return;
        };
        tab.since = since;
        if after == 0 {
            // Another workspace's entries are not those that were open.
            if tab.key.as_ref() != Some(&key) {
                tab.open = None;
                tab.selected = None;
            }
            tab.key = Some(key);
            tab.read = read;
            tab.waiting = Read::default();
            tab.open = tab.open.filter(|id| tab.read.ids.contains(id));
            tab.find();
            tab.selected = tab.selected.filter(|ix| *ix < tab.rows.len());
        } else if read.last > 0 {
            match tab.at_rest() {
                true => {
                    tab.read.add(read);
                    tab.find();
                }
                false => tab.waiting.add(read),
            }
        }
        cx.notify();
    }

    /// A session was deleted: its entries went with it.
    pub(crate) fn forget_decisions(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = &mut self.decisions.tab {
            tab.stale = true;
        }
        self.write_decisions(cx);
    }

    pub(super) fn clear_decisions(&mut self, cx: &mut Context<Self>) {
        self.decisions.held.clear();
        if let Some(key) = self.workspace.key() {
            self.decisions.log.clear(&key, now_millis() as i64);
        }
        if let Some(tab) = &mut self.decisions.tab {
            tab.open = None;
            tab.selected = None;
        }
        self.forget_decisions(cx);
    }

    /// Coris closes: what runs is logged as it is, and all is written.
    pub(crate) fn close_decisions(&mut self, cx: &mut Context<Self>) {
        let left = self.agents.read(cx).decisions_left_open();
        self.queue_decisions(&left);
        if let Err(error) = self.decisions.log.run(now_millis() as i64) {
            eprintln!("coris: decisions were not logged: {error}");
        }
    }

    // What the user, or a file, changed (US3).

    /// Looks what is different in the permissions since the last time. What
    /// is seen for the first time, as of a folder that was added, is not a
    /// change.
    pub(crate) fn log_permission_changes(&mut self, cx: &mut Context<Self>) {
        let mut scopes = vec![
            (Scope::User, GeneralScope::User),
            (Scope::Workspace, GeneralScope::Workspace),
        ];
        let folders = self.workspace.projects.iter().filter(|p| p.available);
        scopes.extend(folders.map(|p| {
            let root = p.root.clone();
            (Scope::Folder(root.clone()), GeneralScope::Folder(root))
        }));
        let key = self.workspace.key();
        let old = self.decisions.seen.take().filter(|(k, _)| *k == key);
        let mut old = old.map(|(_, layers)| layers).unwrap_or_default();
        let mut now = HashMap::new();
        let mut found = Vec::new();
        for (scope, shown) in scopes {
            let layer = self.permission_layer(&shown);
            if let Some(before) = old.remove(&scope)
                && before != layer
            {
                let file = self.settings.file(shown.scope()).map(Path::to_path_buf);
                let by = self.changed_by(&scope, file, &layer, cx);
                found.extend(layer_changes(&before, &layer, &scope, &by, now_millis()));
            }
            now.insert(scope, layer);
        }
        self.decisions.seen = Some((key, now));
        self.log_decisions(found, cx);
    }

    fn changed_by(
        &self,
        scope: &Scope,
        file: Option<PathBuf>,
        layer: &PermissionLayer,
        cx: &mut Context<Self>,
    ) -> By {
        if let Some(file) = file {
            let written = &mut cx.default_global::<WrittenHere>().0;
            if !self.decisions.from_disk {
                written.insert(file, layer.clone());
            } else if written.get(&file) != Some(layer) {
                return By::Outside(file);
            }
        }
        By::Here(Some(scope.clone()))
    }

    pub(crate) fn log_trust(&mut self, folder: &Path, trusted: bool, cx: &mut Context<Self>) {
        let (before, after) = match trusted {
            true => ("Restricted", "Trusted"),
            false => ("Trusted", "Restricted"),
        };
        let name = self.decision_folder(folder);
        let entry = Entry::changed(now_millis(), &name, before, after);
        self.log_of_folder(folder, entry, cx);
    }

    /// The user allowed what `folder` brings for agents (`091`).
    pub(crate) fn log_contents(&mut self, folder: &Path, count: usize, cx: &mut Context<Self>) {
        let changes = match count {
            0 => return,
            1 => "1 change".to_owned(),
            n => format!("{n} changes"),
        };
        let what = format!(
            "Contents of {}: {changes} allowed",
            self.decision_folder(folder)
        );
        let by = By::Here(None);
        let now = now_millis();
        let entry = Entry::new(now, Kind::Permissions, &what, Outcome::Changed, by);
        self.log_of_folder(folder, entry, cx);
    }

    fn log_of_folder(&mut self, folder: &Path, entry: Entry, cx: &mut Context<Self>) {
        let folder = Some(folder.to_path_buf());
        self.log_decisions(vec![Entry { folder, ..entry }], cx);
    }
}
