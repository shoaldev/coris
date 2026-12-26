# Data model: Run an agent's commands in a sandbox (092)

Everything is in `coris_agent`. The database does not change.

## Settings (`permissions.rs`)

| Field | Values | Merging |
|---|---|---|
| `PermissionLayer.sandbox: Option<bool>`, `PermissionValues.sandbox: bool` | default false | User sets either; every other layer only `true`. A `false` there is a problem to report |
| `PermissionLayer.sandboxed_commands: Option<SandboxedCommands>` | `AsRunCommand` (default), `Allow` | `Allow` only from a layer that may loosen (`015` FR-014) |

A value that does not read: `sandbox` counts as `true`, `sandboxed_commands` as `AsRunCommand`, both reported.
`Policy::add_folder` (`085`): an added folder can turn the sandbox on for the session.

## Wish

What Coris wants for a session when it opens: `Wish { wanted, network, locked, excluded }`.

| Field | From |
|---|---|
| `wanted` | `On`: the setting. `Own`: only the user's settings of Claude Code turn it on. `Off`: off for this session. `No` |
| `network` | "Use the network" after the mode: Allow, Ask, Deny |
| `locked` | The folder brings sandbox keys that loosen (`091`); Claude Code only |
| `excluded` | The commands the user's settings of Claude Code leave out |

A session whose wish differs from the one it was opened with is opened again before its next message.

## Sandbox of a session

`Sandbox`, what the session shows (FR-006):

| State | When |
|---|---|
| `On` | Claude Code: opened with it. Codex: the switch is on, mode `workspace-write` or `read-only` |
| `Own` | Codex in a sandboxed mode of its own: the switch is off, or the user picked "Auto review" |
| `Off` | Off for this session, or a mode without a sandbox |
| `Missing(what)` | It cannot start: a program that is not there or not permitted |
| `Absent` | The agent has none, is too old, or this system has none |
| `NotAsked` | The switch is off, and the agent does not use its own: nothing is shown |

The popover also notes what does not hold as one would think: excluded commands, addresses not asked in this mode,
commands that cannot leave here, commits that ask, rules of Codex, the network for the whole process. They follow from
the wish and the mode and are not stored.

```text
NotAsked ──switch on──▶ On ──"Turn Off for This Session"──▶ Off ──"Turn On" / restart──▶ On
On ──cannot start──▶ Missing ──Try Again──▶ On | Missing        Missing ──Turn Off──▶ Off
On ◀──mode workspace-write── Own | Off (Codex, by the mode)
```

While `Missing`, no message goes to the agent; it waits in the session as in `091`.

## Request

`permissions::Call` gains:

| Field | Values |
|---|---|
| `reach: Reach` | `Open` (no sandbox known, default), `Inside`, `Leaves` |
| `hosts: Vec<String>` | Addresses, as plain text |

`PermissionRequest` (conversation) gains the same two with `#[serde(default)]`. An address request has the kind `Fetch`.
Its `says` holds what the agent says, for one that leaves; `reason` stays the word of the user's settings. Of the
agent's options only the yes and the no for this once are kept, for a request that leaves or names an address.

`Notice::Mode` is the line of a session that opened in another mode than the agent's own.

- `Inside` only when the state is `On` and there are no excluded commands. If in doubt, `Open`.
- `hosts` with invisible or direction-changing characters are shown as in `091`; an empty one makes the call `Other`: it
  asks.
- Options for `Leaves`: `AllowOnce`, `RejectOnce`. For an address: `AllowOnce`, labelled "Allow for This Session".

## Tool call

Nothing is added. That a command ran outside follows from its request, `reach` being `Leaves` and the answer a yes.
`Stopped { sure, host }` (R10) is read from the output when the line is drawn.
