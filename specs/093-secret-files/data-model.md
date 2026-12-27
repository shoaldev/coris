# Data model: secret files

## Names (`coris_agent::secrets`)

| Field | Meaning |
|---|---|
| `names: Vec<String>` | Patterns, Coris's own first, then those of each layer; none twice |
| `except: Vec<String>` | The patterns of `!`, without it |

A path is secret when one of `names` matches it and none of `except` does (research R2). An empty pattern, `!` in a layer
that is not the user's, and one with `..` or a leading `/` are problems of the settings and do not count.

`PermissionLayer.secret_files: Vec<String>` as written; `PermissionValues.secret_files: Names`.

## Action

`Action::ReadSecrets`, key `read_secrets`, label "Read secret files", Ask at first, never Allow (`never_allow`).

## Wish (`092`), more fields

| Field | Meaning |
|---|---|
| `secrets: Names` | For Claude Code and Codex, whether or not the sandbox is on; empty for others |
| `opened: Vec<PathBuf>` | Files the user let the commands of this session read |

Another wish opens the session again before its next message.

## Request

`PermissionRequest.secrets: Vec<PathBuf>`, serde default: the secret files a request to read is about. Its options are
"Allow once", "Allow for this session" (Coris's own, id `coris:session`) and "Deny". `on_card_only()` is true for it and
for those of `092` that widen the sandbox.

## Tool call

`ToolCall.secret: bool`, serde default: it reads or changes a secret file. Its output and pictures are never set. In the
saved copy its diffs keep the path and the counts, without texts.

## Change of a file

`FileChange.secret: bool`: left out when a session is saved.

## Message that names one

`ResolvedContext.secret: Option<String>` holds the text instead of `text`. It is sent and never saved: a message that
waited in the queue while Coris was closed sends a link.

## States of a file for the commands of a session

```text
closed ──"Let Commands Read It", yes──▶ opened (from the next message on)
opened ──"Close Again" / the session ends / Coris ends──▶ closed
```
