//! What agents were allowed to do (`094`), on its way from their processes to
//! the window, which keeps the log: each entry gets the session it goes with.

use std::path::Path;

use coris_agent::decisions::{By, Entry, Lasts};
use coris_agent::{SessionId, now_millis};
use gpui_kit::Context;

use super::{AgentSessions, AgentSessionsEvent};

/// The user let the commands of one session read a secret file (`093`), or
/// closed it again.
pub(super) fn opened(file: &Path, dir: &Path, open: bool) -> Entry {
    let (no, yes) = ("Denied", "Allowed");
    let (before, after) = if open { (no, yes) } else { (yes, no) };
    let file = file.strip_prefix(dir).unwrap_or(file);
    let what = format!("Read {} in commands", file.display());
    Entry {
        by: By::You(Lasts::Session),
        ..Entry::changed(now_millis(), &what, before, after)
    }
}

impl AgentSessions {
    pub(super) fn decided(
        &mut self,
        agent: &str,
        id: &SessionId,
        entries: Vec<Entry>,
        cx: &mut Context<Self>,
    ) {
        let entries = self.of_session(agent, id, entries);
        if !entries.is_empty() {
            cx.emit(AgentSessionsEvent::Decided(entries));
        }
    }

    /// A side chat's go with its main session, a draft's with none.
    fn of_session(&self, agent: &str, id: &SessionId, mut entries: Vec<Entry>) -> Vec<Entry> {
        let main = self.main_of(id);
        let main = main.or_else(|| self.resolvers.get(id).map(|r| r.main.clone()));
        let title = match main {
            Some(_) => Some("Side chat".to_owned()),
            None => (self.drafts.iter().any(|d| d.session == *id)).then(|| "Draft".to_owned()),
        };
        let id = main.as_ref().unwrap_or(id);
        let info = self.session(id).map(|s| &s.info);
        // Deleted meanwhile: its entries went with it.
        if info.is_none() && title.is_none() {
            return Vec::new();
        }
        for entry in &mut entries {
            entry.session = info.map(|i| i.id.0.clone());
            entry.title = title.clone();
            entry.agent = Some(info.map_or_else(|| agent.to_owned(), |i| i.agent_id.clone()));
            entry.folder = info.map(|i| i.folder.clone());
        }
        entries
    }

    /// The user turned the sandbox of one session off or on.
    pub(super) fn sandbox_decided(&mut self, id: &SessionId, off: bool, cx: &mut Context<Self>) {
        let (before, after) = if off { ("On", "Off") } else { ("Off", "On") };
        let entry = Entry {
            by: By::You(Lasts::Session),
            ..Entry::changed(now_millis(), "Sandbox", before, after)
        };
        self.decided("", id, vec![entry], cx);
    }

    /// Coris closes in the middle of these turns.
    pub(crate) fn decisions_left_open(&self) -> Vec<Entry> {
        let open = self.sessions.iter().filter(|s| {
            let info = &s.info;
            info.connected && info.state.is_live_turn()
        });
        let left = open.filter_map(|s| {
            let process = self.process_of(&s.info.id)?;
            let left = process.left_open(&s.conversation, s.info.workdir.dir());
            Some(self.of_session("", &s.info.id, left))
        });
        left.flatten().collect()
    }
}
