# Contract: core API and what agents are told (093)

## `coris_agent::secrets`

| Function | Does |
|---|---|
| `Names::own() -> Names` | Coris's list |
| `Names::add(pattern, may_except)` | One pattern of a layer; one that `problem` names does not count |
| `Names::join(other)`, `sorted()` | What either closes: for Codex, which has one list for all sessions |
| `Names::patterns()`, `is_empty()` | For the page |
| `Names::is_secret(path, folders) -> bool` | Pure: by the name, or the path in one of `folders` |
| `Names::leads_to_secret(path, folders) -> bool` | The same, also for the file a link leads to. Reads the disk |
| `Names::find(folder) -> (Vec<PathBuf>, bool)` | The files that are there (R3), sorted, and whether the whole folder was searched. Not on the UI thread |
| `Names::told(folders, closed, opened) -> Told` | The rules and paths for Claude Code (R1, R3) |
| `Names::remaining() -> BTreeSet<String>` | Patterns with what `except` takes out cut away (R4) |
| `problem(pattern) -> Option<&str>` | Why a pattern cannot count |
| `refused(output, names, folder) -> Option<PathBuf>` | Pure: the secret file an error of a command names |

## Order in `Policy::decide`

After "Deny" of the other actions and the restricted folder: a request to read that names a secret file is refused at
Deny, else asks, unless every such file was allowed for the session. Rules, modes and other actions do not count.

## Claude Code

`_meta.claudeCode.options`, for each pattern, and for those with `/` each folder:

```json
{ "settings": { "permissions": { "ask": [ "Read(//**/.env)", "Read(//Users/me/shop/config/keys.json)" ] } },
  "sandbox": { "filesystem": { "denyRead": [ "/Users/me/shop/.env" ] } } }
```

`sandbox.filesystem` only with the sandbox on, also when the user's own settings turn it on.

## Codex

In the profile of `092`: `"filesystem": { ":workspace_roots": { "**/.[eE][nN][vV]": "deny", "config/…": "deny" } }`.

## `AgentSessions` (`coris_ui`)

| Function | Does |
|---|---|
| `open_to_commands(id, file)`, `close_to_commands(id, file)` | From the next message on |
| `could_not_read(id, output) -> Option<PathBuf>` | `refused`, while the sandbox is on |
| `secret_files(folder, dirs, files)`, `secret_files_of(id, files)` | Which of `files` are secret: for the question before sending |
