# Quickstart: checking 093

## Core tests (`coris_agent`)

| Test | Proves |
|---|---|
| Patterns: a name, a path, `*`, `**`, case, `!`, the same put back; each layer | US3, FR-005 |
| `remaining` against `is_secret` over many names: the same answer | R4 |
| `find`: nested, links, the folders left out | R3 |
| `decide` for a secret file in all modes, with Allow for everything, at Deny, allowed for the session, another file | FR-001, FR-002 |
| `!` and `read_secrets: allow` from a folder: problems, no effect | US3.4, FR-001 |
| What Claude Code and Codex are told | FR-003, FR-006 |
| A fake agent reads, changes and is sent a made-up value: in no saved row, no line of the log, no export | FR-009, FR-012 |
| "Allow for this session" holds for that file only, in that session only | US1.4 |

## Window tests (`coris_ui`), with the fake agent

The card and its keys; "contents not kept"; "Let Commands Read It…" with yes, Cancel and "Close Again"; the page: add,
remove, the scope, the sandbox off; the question before sending with each button.

## With the real agents (ignored)

`tests/sandbox_real.rs`, made-up values: Claude Code's reading tool, `cat`, `grep -r` and a script in mode `auto`
(`claude_code_asks_before_it_reads_a_secret_file`); `cat`, `grep -r` and a script for Codex, and that `.env.example`
can be read (`codex_reads_no_secret_file`). The other modes of Claude Code were tried while planning (`research.md`).

## By hand

SC-005: a dev server that needs `.env`. Then the pictures against the drawing.
