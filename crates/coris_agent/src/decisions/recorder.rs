//! Turns what changes in a conversation into entries of the log, each once.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::{By, Entry, Kind, Lasts, Outcome, Place, safe};
use crate::between::{self, SessionCall, SessionStep, StepState, Why};
use crate::permissions::PermissionValues;
use crate::{
    Change, Conversation, PermissionKind, PermissionOptionKind, PermissionRequest, PermissionState,
    RequestId, ToolCall, ToolKind, ToolStatus, now_millis,
};

/// What of a session its entries need.
pub(crate) struct Session<'a> {
    pub conversation: &'a Conversation,
    pub workdir: &'a Path,
    pub values: &'a PermissionValues,
    pub secrets: &'a [String],
}

/// Of one session. Only what came while it ran is logged: a replayed or a
/// restored part of the chat was logged when it happened.
#[derive(Default)]
pub(crate) struct Recorder {
    /// The requests that wait, with the entry they would be if cancelled.
    open: HashMap<RequestId, Entry>,
    /// What decided, told by the driver before the conversation changes.
    by: HashMap<RequestId, By>,
    /// Calls that run and never asked, and since when.
    calls: HashMap<String, u64>,
    /// Calls that asked.
    asked: HashSet<String>,
    /// Steps between sessions that wait for the user.
    steps: HashSet<u64>,
}

impl Recorder {
    /// To be called before the request's entry in the conversation changes.
    pub fn decided(&mut self, request: RequestId, by: By) {
        self.by.insert(request, by);
    }

    pub fn changed(&mut self, changes: &[(Change, crate::Entry)], of: &Session) -> Vec<Entry> {
        let mut found = Vec::new();
        for (change, entry) in changes {
            let new = matches!(change, Change::Appended(_));
            match entry {
                crate::Entry::Tool(call) => found.extend(self.call(call, new, of)),
                crate::Entry::Session(step) => found.extend(self.step(step, new, of)),
                entry => {
                    if let Some(request) = entry.request() {
                        self.request(request, new, of, &mut found);
                    }
                }
            }
        }
        found
    }

    fn request(
        &mut self,
        request: &PermissionRequest,
        new: bool,
        of: &Session,
        found: &mut Vec<Entry>,
    ) {
        self.calls.remove(&request.tool_call);
        self.asked.insert(request.tool_call.clone());
        if request.kind == PermissionKind::Plan {
            return;
        }
        let place = Some(Place::Call(request.tool_call.clone()));
        let by = self.by.remove(&request.id);
        let waited = self.open.remove(&request.id);
        let pending = request.state == PermissionState::Pending;
        if waited.is_none() {
            // A new request of the same call takes the place of the old one.
            let old = (self.open.iter()).find(|(_, e)| e.place == place);
            if let Some(old) = old.map(|(id, _)| *id) {
                found.extend(self.open.remove(&old));
            } else if !new && by.is_none() && !pending {
                return;
            }
        }
        let (outcome, by) = match (&request.state, by) {
            (PermissionState::Decided { kind, .. }, Some(by)) => (outcome(*kind), by),
            (PermissionState::Decided { option, kind }, None) => {
                let address = request.kind == PermissionKind::Fetch && !request.hosts.is_empty();
                let lasts = match kind {
                    // Coris's own answer for a secret file (`093`).
                    _ if option == crate::FOR_SESSION => Lasts::Session,
                    PermissionOptionKind::AllowAlways | PermissionOptionKind::RejectAlways => {
                        Lasts::Always
                    }
                    // The agent keeps an address until the session ends
                    // (`092` R5).
                    PermissionOptionKind::AllowOnce if address => Lasts::Session,
                    _ => Lasts::Once,
                };
                (outcome(*kind), By::You(lasts))
            }
            // Refused where the agent gave no option for a no.
            (PermissionState::Cancelled, Some(by)) => (Outcome::Denied, by),
            (PermissionState::Cancelled | PermissionState::Pending, _) => {
                (Outcome::Cancelled, By::Nobody)
            }
        };
        let call = of.conversation.tool_call(&request.tool_call);
        let kind = match request.kind {
            PermissionKind::Command => Kind::Command,
            PermissionKind::Edit => Kind::Edit,
            PermissionKind::Fetch => Kind::Fetch,
            PermissionKind::Read | PermissionKind::Other | PermissionKind::Plan => Kind::Other,
        };
        let what = match (&request.command, request.kind) {
            (Some(command), PermissionKind::Command) => command.clone(),
            (_, PermissionKind::Fetch) if !request.hosts.is_empty() => request.hosts.join(", "),
            (_, PermissionKind::Edit | PermissionKind::Read) => call
                .and_then(|c| paths(c, of.workdir))
                .unwrap_or_else(|| request.title.clone()),
            _ => request.title.clone(),
        };
        let entry = Entry {
            what: safe(&what, of.secrets),
            place,
            subagent: call.and_then(|c| subagent(c, of)),
            ..Entry::new(now_millis(), kind, "", outcome, by)
        };
        if pending {
            self.open.insert(request.id, entry);
        } else {
            found.push(entry);
        }
    }

    fn call(&mut self, call: &ToolCall, new: bool, of: &Session) -> Option<Entry> {
        if new && !self.asked.contains(&call.id) {
            self.calls.insert(call.id.clone(), now_millis());
        }
        if !call.status.is_finished() {
            return None;
        }
        self.asked.remove(&call.id);
        let at = self.calls.remove(&call.id)?;
        if call.mcp.is_some() {
            return None;
        }
        let (kind, what) = match call.kind {
            ToolKind::Run => (Kind::Command, call.command.clone()),
            ToolKind::Edit | ToolKind::Create | ToolKind::Delete | ToolKind::Move => {
                (Kind::Edit, paths(call, of.workdir))
            }
            ToolKind::Fetch => (Kind::Fetch, None),
            ToolKind::Read | ToolKind::Search | ToolKind::Think | ToolKind::Other => return None,
        };
        let what = what.unwrap_or_else(|| call.title.clone());
        Some(Entry {
            what: safe(&what, of.secrets),
            place: Some(Place::Call(call.id.clone())),
            subagent: subagent(call, of),
            ..Entry::new(at, kind, "", Outcome::NotAsked, By::Nobody)
        })
    }

    fn step(&mut self, step: &SessionStep, new: bool, of: &Session) -> Option<Entry> {
        let waited = self.steps.remove(&step.at);
        if step.waits() {
            self.steps.insert(step.at);
            return None;
        }
        if !new && !waited {
            return None;
        }
        let action = step.call.action()?;
        let set = || By::Action(action, of.values.scope_of(action));
        let (outcome, by) = match &step.state {
            StepState::Done { by, .. } => {
                let by = match by {
                    between::By::Settings => set(),
                    between::By::Mode => By::Mode(of.values.mode, of.values.scope_of_mode()),
                    between::By::Once => By::You(Lasts::Once),
                    between::By::Session | between::By::Pair => By::You(Lasts::Session),
                    between::By::Nobody => return None,
                };
                // As a file that is read without a question.
                if matches!(step.call, SessionCall::List | SessionCall::Read { .. })
                    && !matches!(by, By::You(_))
                {
                    return None;
                }
                (Outcome::Allowed, by)
            }
            StepState::NotDone(why) => match why {
                Why::Denied | Why::DeniedBefore => (Outcome::Denied, By::You(Lasts::Once)),
                Why::Settings => (Outcome::Denied, set()),
                Why::NotTrusted => (Outcome::Denied, By::Restricted),
                // It could not be done, whoever allowed it.
                _ if !waited => return None,
                _ => (Outcome::Cancelled, By::Nobody),
            },
            StepState::Waiting | StepState::Held => return None,
        };
        let with = match &step.with {
            Some(peer) => format!("“{}”", peer.title),
            None => "a session".to_owned(),
        };
        let what = match &step.call {
            SessionCall::List => "List the sessions".to_owned(),
            SessionCall::Read { .. } => format!("Read {with}"),
            SessionCall::Message { .. } => format!("Message to {with}"),
            SessionCall::Rename { name } => format!("Rename {with} to “{name}”"),
            SessionCall::Archive => format!("Archive {with}"),
            SessionCall::Split(proposal) => {
                format!("Split the work into {} sessions", proposal.parts.len())
            }
            SessionCall::Suggest(_) => return None,
        };
        Some(Entry {
            what: safe(&what, of.secrets),
            place: Some(Place::Step(step.at)),
            ..Entry::new(now_millis(), Kind::Session, "", outcome, by)
        })
    }
}

/// What a session leaves behind that Coris closes in the middle of a turn:
/// the requests nobody answered, and the calls that still run.
pub(crate) fn left_open(of: &Session) -> Vec<Entry> {
    let mut recorder = Recorder::default();
    let mut found = Vec::new();
    let entries = of.conversation.entries();
    for request in entries.iter().filter_map(|e| e.request()) {
        recorder.asked.insert(request.tool_call.clone());
        if request.state == PermissionState::Pending {
            let mut request = request.clone();
            request.state = PermissionState::Cancelled;
            recorder.request(&request, true, of, &mut found);
        }
    }
    for entry in entries {
        if let crate::Entry::Tool(call) = entry
            && !call.status.is_finished()
            && !recorder.asked.contains(&call.id)
        {
            let mut call = call.clone();
            call.status = ToolStatus::Completed;
            found.extend(recorder.call(&call, true, of));
        }
    }
    found
}

fn outcome(kind: PermissionOptionKind) -> Outcome {
    if kind.allows() {
        Outcome::Allowed
    } else {
        Outcome::Denied
    }
}

/// The files of a call, those of the session's folder without it.
fn paths(call: &ToolCall, workdir: &Path) -> Option<String> {
    let mut paths: Vec<String> = Vec::new();
    let diffs = call.diffs.iter().map(|d| &d.path);
    for path in call.locations.iter().chain(diffs) {
        let path = path.strip_prefix(workdir).unwrap_or(path);
        let path = path.display().to_string();
        if !path.is_empty() && !paths.contains(&path) {
            paths.push(path);
        }
    }
    (!paths.is_empty()).then(|| paths.join(", "))
}

fn subagent(call: &ToolCall, of: &Session) -> Option<String> {
    let parent = of.conversation.tool_call(call.parent.as_ref()?)?;
    let sub = parent.subagent.as_ref();
    let named = sub.into_iter().flat_map(|s| [&s.task, &s.kind]);
    let name = named.chain([&parent.title]).find(|n| !n.is_empty())?;
    Some(safe(name, of.secrets))
}
