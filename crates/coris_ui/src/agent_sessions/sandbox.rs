//! The sandbox a session's commands run in (`092`): what Coris wants of it,
//! off for one session, and that nothing is sent while it cannot start.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use coris_agent::permissions::{Level, PermissionValues};
use coris_agent::sandbox::{self, Sandbox, Wanted, Wish};
use coris_agent::{RunMode, SessionId};
use gpui_kit::Context;

use super::{AgentSessions, CODEX};

const CLAUDE: &str = "claude-code";

/// What was found of the programs each agent's sandbox needs: `None` once
/// they are all there.
#[derive(Default)]
pub(super) struct Checks {
    found: HashMap<&'static str, Option<String>>,
    /// The last look that was started: an older one that ends says nothing.
    look: u64,
}

/// What the popover of the mark says of a session, beside its state.
pub(crate) struct Facts {
    /// What holds for its commands: while it is open, what it was opened
    /// with.
    pub wish: Wish,
    /// Something else holds from the next message on.
    pub changes: bool,
    /// Turned off for this session, perhaps only from then on.
    pub off: bool,
    /// The user gave Codex rules that run commands outside without asking.
    pub rules: bool,
    pub folders: Vec<PathBuf>,
}

impl AgentSessions {
    /// What is wanted for `agent`, where commands are decided with `values`.
    pub(super) fn wish(&self, agent: &str, values: &PermissionValues, off: bool) -> Wish {
        let own = match agent {
            CLAUDE => sandbox::own_settings(&self.env),
            _ => Default::default(),
        };
        let wanted = match (off, values.sandbox) {
            (true, _) => Wanted::Off,
            (_, true) => Wanted::On,
            _ if own.enabled => Wanted::Own,
            _ => Wanted::No,
        };
        // What does not count for it must not open a session again.
        let network = match wanted {
            Wanted::On => values.network(),
            _ => Level::Ask,
        };
        let on = matches!(wanted, Wanted::On | Wanted::Own);
        Wish {
            wanted,
            network,
            locked: false,
            excluded: own.excluded.into_iter().filter(|_| on).collect(),
        }
    }

    /// The same for a session of the list, or a side chat.
    pub(super) fn wish_of(&self, id: &SessionId) -> Wish {
        let off = self.session(id).is_some_and(|s| s.sandbox_off);
        self.wish_if(id, off)
    }

    fn wish_if(&self, id: &SessionId, off: bool) -> Wish {
        let Some(session) = self.session(id) else {
            return Wish::default();
        };
        let info = &session.info;
        let mut policy = self.policies.get(&info.folder).cloned().unwrap_or_default();
        policy.values = policy.values.at_most(info.mode);
        self.add_to_policy(id, &mut policy);
        self.wish(&info.agent_id, &policy.values, off)
    }

    /// The same for one that opens in `folder` and is never listed.
    pub(super) fn wish_in(&self, agent: &str, folder: &Path) -> Wish {
        let values = self.policies.get(folder).map(|p| &p.values);
        values.map_or_else(Wish::default, |v| self.wish(agent, v, false))
    }

    /// What a process of Codex is told: whether its commands reach the
    /// network, which counts for all of its sessions, so all must let them.
    /// `None` without a sandbox.
    pub(super) fn codex_sandbox(&self) -> Option<bool> {
        let folders = self.policies.keys().map(|f| self.wish_in(CODEX, f));
        let codex = self.sessions.iter().map(|s| &s.info);
        let codex = codex.filter(|i| i.agent_id == CODEX && i.run_mode == RunMode::Chat);
        let sessions = codex.map(|i| self.wish_of(&i.id));
        let on = folders.chain(sessions).filter(|w| w.wanted == Wanted::On);
        let open = on.map(|w| w.network == Level::Allow);
        open.reduce(|a, b| a && b)
    }

    /// `agent`'s process was told what holds now about the sandbox.
    pub(super) fn knows_sandbox(&self, agent: &str) -> bool {
        agent != CODEX || !self.is_running(agent) || self.told_sandbox == self.codex_sandbox()
    }

    /// It lets commands do more than they may now: they reach the network, or
    /// it knows nothing of the sandbox that `folder` wants.
    pub(super) fn lacks_sandbox(&self, agent: &str, folder: &Path) -> bool {
        !self.knows_sandbox(agent)
            && match self.told_sandbox {
                Some(network) => network,
                None => self.wish_in(agent, folder).is_on(),
            }
    }

    /// The side chat of `main` is open without the sandbox it should have
    /// now. It lives in the agent's process only, so it cannot be opened
    /// again.
    pub(super) fn side_lacks_sandbox(&self, main: &SessionId) -> bool {
        let Some(side) = self.side.get(main).filter(|s| s.view.info.connected) else {
            return false;
        };
        let opened = side.view.opened.wish();
        let mut wish = self.wish_of(&side.view.info.id);
        wish.locked = opened.locked;
        wish.is_on() && *opened != wish
    }

    /// Looks for what the sandboxes need, off the UI thread; also for "Try
    /// Again". Only Linux needs anything.
    pub fn check_sandboxes(&mut self, cx: &mut Context<Self>) {
        self.sandboxes.look += 1;
        if !cfg!(target_os = "linux") || cfg!(test) {
            return;
        }
        let (look, env) = (self.sandboxes.look, self.env.clone());
        let found = cx.background_executor().spawn(async move {
            [CLAUDE, CODEX].map(|agent| (agent, sandbox::missing(agent, &env)))
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                if this.sandboxes.look == look {
                    this.sandboxes_found(HashMap::from(found), cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn sandboxes_found(
        &mut self,
        found: HashMap<&'static str, Option<String>>,
        cx: &mut Context<Self>,
    ) {
        self.sandboxes.found = found;
        self.look_at_sessions(cx);
        cx.notify();
    }

    /// Why the sandbox of `agent` cannot start here, for the settings too.
    pub fn sandbox_missing(&self, agent: &str) -> Option<&str> {
        match self.sandboxes.found.get(agent) {
            Some(missing) => missing.as_deref(),
            None if cfg!(target_os = "linux") && !cfg!(test) && sandbox::has_one(agent) => {
                Some("Coris is still looking for what it needs")
            }
            None => None,
        }
    }

    /// No message goes to the session, as its commands would run without the
    /// sandbox (`092` FR-004).
    pub(crate) fn sandbox_holds_back(&self, id: &SessionId) -> bool {
        self.session(id).is_some_and(|s| {
            s.info.run_mode == RunMode::Chat
                && self.sandbox_missing(&s.info.agent_id).is_some()
                && self.wish_of(id).is_on()
        })
    }

    /// What the session shows. While it is open, what it was opened with.
    pub fn sandbox(&self, id: &SessionId) -> Sandbox {
        let Some(session) = self.session(id) else {
            return Sandbox::NotAsked;
        };
        let info = &session.info;
        if info.run_mode != RunMode::Chat {
            return Sandbox::NotAsked;
        }
        let missing = self.sandbox_missing(&info.agent_id);
        let mode = info.modes.current.as_deref();
        match info.connected {
            true => sandbox::state(&info.agent_id, session.opened.wish(), mode, None),
            false => sandbox::state(&info.agent_id, &self.wish_of(id), None, missing),
        }
    }

    /// Whether the user wants it for the session, on or off for now.
    pub(crate) fn sandbox_wanted(&self, id: &SessionId) -> bool {
        self.wish_if(id, false).wanted == Wanted::On
    }

    pub(crate) fn sandbox_is_off(&self, id: &SessionId) -> bool {
        self.session(id).is_some_and(|s| s.sandbox_off)
    }

    /// It is off from the next message on, and still on for the running turn.
    pub(crate) fn sandbox_goes_off(&self, id: &SessionId) -> bool {
        self.session(id)
            .is_some_and(|s| s.sandbox_off && s.info.connected && s.opened.wish().is_on())
    }

    /// Reads files: only for an open popover.
    pub(crate) fn sandbox_facts(&self, id: &SessionId) -> Option<Facts> {
        let next = self.wish_next(id)?;
        let session = self.session(id)?;
        let info = &session.info;
        let now = info.connected.then_some(session.opened.wish());
        let mut folders = vec![info.workdir.dir().to_path_buf()];
        folders.extend(info.extra_folders.iter().cloned());
        Some(Facts {
            changes: now.is_some_and(|now| *now != next),
            wish: now.cloned().unwrap_or(next),
            off: session.sandbox_off,
            rules: info.agent_id == CODEX && sandbox::codex_rules(&self.env),
            folders,
        })
    }

    /// Turns it off for this session, which the user confirmed, or on again.
    /// It counts from the next message on, and until Coris ends.
    pub fn set_sandbox_off(&mut self, id: &SessionId, off: bool, cx: &mut Context<Self>) {
        let Some(session) = self.session_mut(id) else {
            return;
        };
        session.sandbox_off = off;
        // Codex has one mode without it. It is told when the session opens;
        // the control shows it before.
        let info = &mut session.info;
        let mode = match off {
            true => sandbox::mode_without(&info.agent_id),
            false => (info.agent_id == CODEX).then_some(sandbox::CODEX_ASKS),
        };
        if let Some(mode) = mode.filter(|_| !info.state.is_live_turn())
            && info.modes.available.iter().any(|m| m.id == mode)
        {
            info.modes.current = Some(mode.to_owned());
        }
        self.close_after_trust_change(id, cx);
        self.look_at_session(id, cx);
        cx.notify();
    }
}
