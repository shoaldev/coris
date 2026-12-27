# Research: ask before an agent reads a secret file

*Tried* on 2026-12-26 on macOS, with made-up values: Claude Code through the SDK of adapter 0.119.2 with a small model,
Codex CLI 0.177.4 of adapter 2.14.1 with `codex sandbox`.

| Claude Code | Result |
|---|---|
| Rule `Read(//folder/**/.env)` under `ask`, its reading tool | a request in `default`, `auto` and `bypassPermissions`; also for a link to the file, a name in other case, an added folder and a subagent |
| Its edit tool on a file it has not read | refused by itself: "Read it first" |
| Its own search tool | this version has none; it searches with `grep` in the shell |
| `sandbox.filesystem.denyRead` with whole paths: `cat`, `grep -r`, a script, a link | "Operation not permitted" |
| The same: `mv`, `ln`, then reading the new name | both refused, so no other name leads to it |
| The same: a file made afterwards, `.env.new` | can be read |
| `denyRead` with patterns (`/folder/**/.env.*`) | hold, also for a new file; but `cp` cannot make such a file any more |
| `allowRead` with a pattern, to take `.env.example` out again | **no effect**; with a whole path it works |

| Codex, `permissions.<name>.filesystem.":workspace_roots"` | Result |
|---|---|
| `"**/.env.*": "deny"`, also with `[eE]` for either case | `cat`, `grep`, `mv`, `ln` refused, in every folder of the session |
| `".env.example": "read"` beside it | no effect: deny wins |
| Making a file with such a name | refused |

## R1. How the reading reaches Coris

**Decision.** Coris passes an `ask` rule for each pattern and folder with every session of Claude Code, with or without
the sandbox. Coris decides about each request by the name. A file taken out of the list (`.env.example`) comes as a
request too, and "Read files in the workspace" answers it.

**Why.** The rules hold in every mode of the agent and need no file. They have no exceptions, but Coris has.

Codex reads by commands only, so for it there is nothing to ask. An agent the user added is decided when it asks. A file
an agent reads through Coris (`fs/read_text_file`) is refused when it is secret: that call has no request of its own.

## R2. The list

**Decision.** `permissions.secret_files`: a list of patterns. Coris's own come first and are not in a file. A pattern
without `/` is a file name in any folder; with `/` it is a path from the top of the folder. `*` stops at `/`, `**` does
not. Case never counts. `!` takes files out, wherever it stands in the list; the same pattern written later without `!`
puts them back. `!` counts only in the user's own settings.

**Why.** "Out wins" can be told to both sandboxes; an order cannot.

**Coris's own.** `.env`, `.env.*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `*.kdbx`, `id_rsa`, `id_dsa`, `id_ecdsa`,
`id_ed25519`, `.netrc`, `.pgpass`, `.git-credentials`; not `.env.example`, `.env.sample`, `.env.template`, and not
`cacert.pem`, the public list of authorities that Python packages bring: without it a sandboxed `pip` reaches nothing.

**Links.** A path is secret by its own name or by that of the file it leads to.

**Weighed.** `globset`: in the tree through `ignore`, but the two sandboxes need the patterns in their own form anyway,
and matching them is thirty lines.

## R3. Commands of Claude Code

**Decision.** When a session opens, the driver looks for the secret files that are there and passes their whole paths as
`denyRead`, with the files that links among them lead to. It leaves out `.git`, `node_modules`, `target`, `.venv` and
`venv`. The driver looks again before each message, and opens the session again when a new one is there, as it does for a
changed folder (`085` R10); not while a background task runs, which that would end.

**Why whole paths.** Patterns would close `.env.example` and `cacert.pem` too, and `cp .env.example .env`, the first step
of most projects, would fail. It works alike on Linux.

**Large folders.** Coris stops looking after 200,000 entries and passes the patterns instead. They close what `!` takes
out too: better closed than read.

**The gap.** A secret file made during a turn can be read by commands until the next message. Most often the agent made it
and knows what is in it. The page names this and the folders left out.

## R4. Commands of Codex

**Decision.** Patterns, in the profile of `092`, for the folders of each session. Codex learns them when its process
starts, for all sessions, so it gets the patterns of all folders together. A pattern that a `!` cuts into is written as
the patterns that remain: `.env.*` without `.env.example` becomes `.env.[!e]*`, `.env.e`, `.env.e[!x]*`, and so on.
Only a whole name can be cut out so. One with `*` or a folder (`!fixtures/*.key`) is not, and stays closed.

*Tried* on macOS with Codex CLI 0.177.4: the system matches a class such as `[^est]` wrongly, and `.env.example` was
closed. With neighbours written as a range, `[^es-t]`, 202 of 202 random sets were right, so Coris writes them so.

**Why.** Whole paths would differ for each session, and a new one would start the process again. One function of forty
lines gives Codex the same list as everything else.

**The way out** is the request Codex makes itself: to run the one command outside the sandbox (`092` US3). "Let Commands
Read It" would open the file to all sessions of Codex, so it is not offered there.

**By the documentation**, Codex on Linux finds the files when a command starts, not after.

## R5. "Let Commands Read It"

**Decision.** `Wish` holds the opened files of the session; they are left out of `denyRead`. The session opens again before
its next message. Kept in memory only, ended with the session or with Coris.

## R6. Keeping nothing

| Where | What happens |
|---|---|
| A tool call that reads a secret file | Its output is dropped in the driver, before the chat, its copy, search and export |
| A tool call that changes one | Its diff shows while the session is open. In the saved copy the texts are left out |
| The review of changes | The same: not among the saved rows |
| A message that mentions one | `ResolvedContext.text` is left out of the saved copy. Attached files never were in it |
| A read through Coris (`fs/read_text_file`) | Refused for a secret file |
| The traffic log | A call that names one is logged by length, as a background task is (`073`); a file inside a prompt too |
| Checkpoints (`064`) | Git objects in the repository. A secret file that git does not ignore is in them, as restoring needs it. The page on privacy says so |

After "Let Commands Read It" a command may print the contents, and nothing tells them from other output. The question
says so (FR-010).

## R7. "Allow for this session"

**Decision.** Coris remembers the file in the driver, by its real path, and answers the next request with the agent's
"allow once". The agent's own "always" is not offered: it would be written to its settings.

## R8. What "Read files in the workspace" at Ask means today

Claude Code reads without a request where no rule says otherwise, so Ask and Deny do not hold for its reading (spec,
Assumptions). The same means would close it, with one request for every file read. It is a change to `015` with a price
of its own and stays out; the page on permissions says that it holds only for what an agent asks.
