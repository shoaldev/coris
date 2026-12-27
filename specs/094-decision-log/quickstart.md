# Quickstart: checking 094

## Gates

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Core tests

| Test (`coris_agent`, `coris_workspace`, `coris_project`) | Proves |
|---|---|
| `driver::tests`: a request answered by each button, a rule, an action, a mode, the sandbox, a restricted folder, a side chat, a tool that is off; one cancelled; a call without a request; a token in a command | FR-001, FR-002, FR-004, SC-002 |
| `decisions::tests`: texts of what decided, cutting, `layer_changes`, `still_there`, the pattern, each filter, folding, steps between sessions | US1 to US3 |
| `decisions::tests::fifty_thousand_entries_are_read_and_filtered_quickly` | SC-003 |
| `coris_workspace::decisions`: order, a gap, 90 days, a deleted session, clearing, reading after an id | FR-005 to FR-007, US4 |
| `coris_workspace::state`: from version 20; a copied and a forgotten workspace | R5 |
| `coris_project::brings`: `whole` | Edge Cases, text made to deceive |

## Window tests (`coris_ui::decisions_view`)

One for each story: two sessions in one list with each filter; a side chat; an opened entry and "Open in Chat"; "Show Rule", "Removed
since" and "Deny Such Commands…"; what the user and files change; clearing and deleting a session; new entries while
scrolled; a log that cannot be written; Coris closing; hidden characters; 50,000 entries.

## Pictures

```sh
cargo run -p coris_ui --features visual-test --example shot -- <folder> out.png decisions
```

`decisions=` with `none`, `open`, `asked`, `subagent`, `address`, `changed`, `filter`, `menu`, `more`, `deny`, `clear`, `gap`,
`new`, `rule` or `narrow` shows each state of the drawing. One after the other: they share one temporary folder.

## By hand, with a real agent

1. Two sessions, one Claude Code and one Codex, mode Ask. Allow one command, deny one, let one edit through. Each reads as
   decided; `git status` of Claude Code reads "Not asked".
2. Add a rule in Settings, change `.coris/settings.json` in another editor: two entries, the second in yellow.
3. Delete one session. Search the state database for its command: nothing.
4. SC-004: give someone a command; they find its rule in three steps.
