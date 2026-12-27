# Implementation Plan: Ask before an agent reads a secret file

**Branch**: `feat/093-secret-files` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Design reference**: `shoaldev/shoal-design`, `SecretFiles.dc.html` and `SettingsPermissions.dc.html`; texts in
[contracts/ui.md](./contracts/ui.md).

## Summary

One module, `coris_agent::secrets`, says which files are secret. Everything else uses it: the rules that make Claude Code
ask, what the sandboxes of `092` close, `Policy::decide`, what is dropped before anything is kept, and the question
before sending. The trials closed the open points: links, renaming and copying do not get around it; the sandbox of
Claude Code needs whole paths, that of Codex takes patterns ([research](./research.md)).

## Technical Context

**Language/Version**: Rust, edition 2024. **Dependencies**: none new. **Storage**: one key under `permissions`; no change
to the database. **Testing**: unit tests, window tests with the fake agent, ignored tests with the real ones.
**Platform**: macOS and Linux; Linux is tried together with `092` T010. **Performance**: the search for secret files runs
on the driver's thread when a session opens.

## Constitution Check

*Passes, before research and after the design.*

| Principle | How it holds |
|---|---|
| I. Core without GPUI | The list, the decision and the dropping are in `coris_agent` |
| II. Tests | Quickstart; the search for a made-up value in all that Coris writes |
| III. Untrusted | A folder adds names and never takes one away; no mode or rule allows a reading |
| IV. No credentials | The point of the feature: contents are dropped before they are kept |
| V. Protocols | Rules and profiles of the agents stay in `acp.rs` and `process.rs` |
| VI. Simplicity | One module, no dependency; opening again and holding messages exist |

## Structure

```text
crates/coris_agent/src/
├── secrets.rs, secrets/tests.rs     # NEW
├── permissions.rs                   # the action, the list, the step in decide
├── sandbox.rs, acp.rs, process.rs   # what each agent is told
├── driver.rs                        # the request, "for this session", dropping contents
├── conversation.rs, review.rs, saved.rs, compose.rs   # what is not saved
crates/coris_ui/src/
├── secrets_view.rs                  # NEW: the card, the questions, the section
├── agent_sessions/sandbox.rs        # opened files, new files
├── permissions_view.rs, sandbox_view.rs, chat.rs
```

## Order of work

1. `secrets.rs`, settings, `decide`. 2. What agents are told. 3. Dropping and saving. 4. The screens. 5. Documents,
pictures, gates, real agents.

US1 and US2 ship together, after `092`.

## Risks

| Risk | Handling |
|---|---|
| A new Claude Code brings its search tool back, or matches rules otherwise | The real tests after each adapter update |
| A project keeps test certificates (`*.pem`) that its tests read | "Could not read …" with the button; `!` in the settings |
| A large folder takes long to search | Dependencies are left out; measured in T003 |

## Spec adjustments found while planning

1. **US1.3**: Claude Code has no search tool of its own now; it uses `grep`, which User Story 2 covers.
2. **US2.5, R4**: for Codex the way out is its own request to run outside the sandbox, not the button.
3. **US3.3**: `!` counts wherever it stands. `cacert.pem` is taken out at first.
4. **Edge Cases**: a file made during a turn, and dependency folders, are open to commands of Claude Code.
5. **FR-009**: checkpoints hold what git does not ignore.

## Complexity Tracking

No violation.
