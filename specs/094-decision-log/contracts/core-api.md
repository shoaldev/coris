# Contract: core API (094)

## `coris_agent::decisions`

| Function | Does |
|---|---|
| `Entry::new(at, kind, what, outcome, by)` | Masks and cuts `what` |
| `Entry::changed(at, what, before, after)` | A change by the user that is in no settings layer: "web: Restricted → Trusted" |
| `Entry::setting() -> Option<(Setting, Scope)>` | What "Show Rule" or "Show Setting" opens |
| `Entry::deny_pattern() -> Option<String>` | For a command that was not refused by a rule |
| `Entry::denied_by(pattern) -> bool` | Whether such a rule refuses the entry's command |
| `layer_changes(before, after, scope, by, at) -> Vec<Entry>` | One for each value that differs |
| `still_there(setting, scope, layer) -> bool` | For "Removed since" |
| `Filter::find(entries) -> Vec<usize>`, `fold(entries, found, day)` | The list |

All of them are pure.

## `coris_agent`, elsewhere

- `Decision::Allow { reason, by }`, `Decision::Deny { reason, by }`: whoever adds a step to `Policy::decide` names what
  decided.
- `SessionEvent::Decided(Vec<Entry>)`: as they are made, without session, agent and folder.
- `AgentProcess::left_open(conversation, workdir) -> Vec<Entry>`: as Coris closes.

## `coris_workspace::decisions`

| Function | Does |
|---|---|
| `StateStore::decision_log() -> DecisionLog` | Opens nothing yet |
| `add(key, entries)`, `delete_session(key, session)`, `clear(key, now)` | Queue a job; never wait for a write |
| `run(now) -> Result` | Writes the queue in order. Blocks: for a background thread |
| `read(key, after, now) -> Result<Decisions>` | Rows with a larger id, newest first; `after` 0 is all. Blocks |

A `run` that fails has dropped its entries and remembers the gap; the caller only tells the user.

## `coris_project::brings`

`whole(text) -> String`: all lines, with hidden characters made visible as on the page of `091`.

## Adding to the log from later specs

A request that `Policy::decide` or the user answers is logged by itself. For anything else:

```rust
shell.log_decisions(vec![Entry::changed(now_millis(), "…", "before", "after")], cx);   // in the window
self.decided("", id, vec![entry], cx);                                                // in AgentSessions
```

A new key under `permissions` goes into `Setting`, `layer_changes` and `still_there`, and its row on the page gets
`mark_of`. For a file name its path, never what is in it.
