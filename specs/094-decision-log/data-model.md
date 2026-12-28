# Data model: A log of what agents were allowed to do (094)

## Entry (`coris_agent::decisions`)

| Field | Type | Notes |
|---|---|---|
| `at` | Unix milliseconds | When it was decided; for a call without a request, when it ended |
| `kind` | `Kind` | Command, Edit, Fetch, Session, Other, Permissions |
| `what` | text | Command, paths, address or title. Masked, then cut at 4096 bytes with "…" |
| `outcome` | `Outcome` | Allowed, Denied, Cancelled, NotAsked, Changed |
| `by` | `By` | Below |
| `subagent` | text? | The task that wanted it |
| `place` | `Call(id)` or `Step(at)`? | Where in the chat |
| `change` | `Change`? | Of kind Permissions: the setting with its scope, before, after |
| `session`, `title`, `agent`, `folder` | ? | Filled in by the window. `title` only for a side chat and a draft; a session's name is looked up when drawn |

It holds nothing else: no prompt, answer, output, content, account or usage (FR-003).

## What decided (`By`)

| Value | Shown as | Filter "Decided by" |
|---|---|---|
| `You(Once / Session / Always)` | You, once · You, for this session · You, always | You |
| `Rules([(pattern, scope)])` | Rule `cargo test *` · User; "2 rules · User"; "2 rules" of several scopes | A rule |
| `Action(action, scope)` | Action Edit files in the workspace · api | An action |
| `Mode(mode, scope)` | Mode Auto | A mode |
| `Sandbox`, `Restricted`, `SideChat`, `ToolOff`, `AllDenied` | In the sandbox · Restricted folder · Side chat · Tool turned off · Every action set to Deny | Something else |
| `Here(scope?)` | You · User; You | You |
| `Outside(file)` | Changed outside Coris | Something else |
| `Nobody` | "Not asked" or "Cancelled", after the outcome | Nobody |

`Scope`: Default, User, Workspace, Folder(path). It is that of the moment of the decision.

## Change

`setting`: `(Setting, Scope)` or none. `Setting`: Mode, Action, Rule(kind, pattern), Sandbox, SandboxedCommands,
SecretFile(pattern) (`093`). None for trust, a folder's contents, and the sandbox and the opened secret files of one
session, which are in no settings layer.

## Secret files (`093`)

| What | Entry |
|---|---|
| A request to read one | Kind Other, its path. "Allow for this session" is `You(Session)`, and so is each later reading that it lets through |
| One whose contents went out with a message | Kind Other, "Send .env", `You(Once)`. One that was only named has none |
| "Let Commands Read It…", "Close Again" | Kind Permissions, "Read .env in commands: Denied → Allowed", `You(Session)` |
| A pattern in Settings | Kind Permissions, "Secret files added: …" or "removed" |

## Filter

Text, since when, session, folder, agent, kind, outcome, what decided. All that is chosen must hold. The text is looked for,
without regard to case, in `what` and in the text of `by`.

Folding: entries that follow each other, are equal but for time and place, and are of one day.

## Storage (`coris_workspace`, schema 21)

```sql
decision (id INTEGER PRIMARY KEY, workspace_key, session, at, json, gap_from, missing)
decision_since (workspace_key PRIMARY KEY, at)
```

| Rule | |
|---|---|
| Order | by `id`, which grows with each write |
| A gap | a row with `missing` and `gap_from`, without an entry |
| Older than 90 days | not read; removed at most once a day |
| Session deleted | its rows go; archived or closed: they stay |
| Cleared | all rows of the workspace go, `decision_since` is now |
| Workspace saved under another name, forgotten | copied, removed |
| JSON that does not read, of a later version | skipped; the others show |
