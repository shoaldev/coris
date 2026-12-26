# Implementation Plan: Run an agent's commands in a sandbox

**Branch**: `feat/092-command-sandbox` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/092-command-sandbox/spec.md`

**Design reference**: `shoaldev/shoal-design` @ `3bd741b`, `Sandbox.dc.html` and `SettingsPermissions.dc.html`; texts in
[contracts/ui.md](./contracts/ui.md).

## Summary

A new module `coris_agent::sandbox` turns on the sandbox that Claude Code and Codex bring, through the options and the
configuration Coris passes already, and reads from each request whether a command runs in it or wants out.
`Policy::decide` gets two steps for that. The trials found that both agents let commands out by themselves in the mode
they start in: Claude Code in `auto`, Codex in "Auto review". Coris closes the first with two ask rules and a hook, the
second by using another mode (R3, R4). Codex cannot ask for a single address.

## Technical Context

**Language/Version**: Rust, edition 2024, toolchain pinned in `rust-toolchain.toml`.

**Primary Dependencies**: none new.

**Storage**: two keys under `permissions` in the settings layers. No change to the database.

**Testing**: `cargo test`; GPUI window tests with the fake agent; ignored tests with the real agents
([quickstart](./quickstart.md)).

**Target Platform**: macOS and Linux. On Linux the user installs `bubblewrap` and `socat`. Windows has no sandbox.

**Project Type**: desktop app (Cargo workspace).

**Performance Goals**: no wait on the UI thread; the check on Linux starts one program, in the background.

**Constraints**: nothing is written into the project or the user's settings of an agent; no command runs without the
sandbox in silence; a session never shows more than what holds.

**Scale/Scope**: two agents, two settings, five user stories.

## Constitution Check

*Checked before research and again after the design: passes.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | State, options and decisions are in `coris_agent`. `coris_ui` draws and forwards. |
| II. Core logic is tested | yes | Quickstart's core table; window tests per story (FR-014). |
| III. Untrusted until the user says | yes | It gets stricter: a folder can turn the sandbox on, never off, and leaving it always asks. "Commands in the sandbox" lets commands run only after the user set it. |
| IV. No credentials | yes | Folders with credentials are passed by name and closed. One list is read from the user's Claude Code settings; nothing of it is kept or logged. |
| V. Protocols behind our own types | yes | `Wish`, `Sandbox` and `Reach` are Coris's own. |
| VI. Simplicity | yes | One module, no trait, no dependency, no program between Coris and an agent. Opening a session again, holding a message and restarting Codex exist from `091`. |

## Project Structure

### Documentation (this feature)

```text
specs/092-command-sandbox/
├── spec.md
├── plan.md
├── research.md            # R1–R10, with what was tried
├── data-model.md
├── contracts/{core-api,ui}.md
├── quickstart.md
└── tasks.md               # /speckit-tasks
```

### Source Code (repository root)

```text
crates/coris_agent/src/
├── sandbox.rs                             # NEW: Wish, Sandbox, missing, the user's own settings
├── permissions.rs                         # the two settings, Reach, two steps in decide
├── acp.rs, acp/v1.rs                      # options for Claude Code, reading requests and results
├── process.rs                             # the profile in CODEX_CONFIG
├── mcp.rs                                # the wish of a session
├── driver.rs                              # what a request means, the mode of Codex
└── conversation.rs                        # reach and hosts of a request
crates/coris_agent/tests/sandbox_real.rs   # NEW: the trials of research.md
crates/coris_ui/src/
├── agent_sessions.rs, agent_sessions/review.rs   # open again, off for a session, waiting
├── permissions_view.rs                    # the section
├── chat.rs                                # the requests, the lines, the bar
└── composer.rs                            # the mark, the questions of modes
docs/ARCHITECTURE.md
specs/{015-settings-permissions,091-folder-contents}/spec.md
site/content/docs/agents/permissions.mdx
```

**Structure Decision**: `coris_agent` already owns what agents are told and how requests are decided. What a folder
brings comes from `coris_project::brings` as it is.

## Design notes

**One wish, compared.** Everything that changes what an agent is told is in `Wish`. `Opened` compares it, so the
switch, a layer, the network and "off for this session" all go the same way: the turn ends, the next message opens the
session again.

**Doubt goes to asking.** `Reach` starts at `Open`. `Inside` needs the agent's own word. For Codex every command request
is `Leaves` while the sandbox is on.

**The network of Codex is per process.** The strictest folder decides, and the session says so.

**Not a promise about reading.** Commands can read most of the disk. With an open network that is a way out for
data, so the popover states both beside each other.

## Order of work

1. **Linux first.** `sandbox_real.rs` with today's options, run on Linux: the open points of R8. If a command runs
   though the sandbox cannot start, that agent has no sandbox on Linux until solved.
2. **Core**: settings, `decide`, options, reading requests, state, `missing`. Then `AgentSessions` with the fake agent.
3. **US1 and US5 together**: the section, the mark, the bar. Needs the drawings.
4. **US2 and US3**: the requests, turning it off, the modes of Codex.
5. **US4**: "Commands in the sandbox".
6. Documents (FR-016), gates, screenshots, checks by hand.

Nothing is released before steps 3 and 4 are both done (spec, Assumptions).

## Risks

| Risk | Handling |
|---|---|
| A new version of Claude Code renames `dangerouslyDisableSandbox`, and the ask rule no longer matches | The real tests after each adapter update. Until they pass, the adapter is not raised |
| Codex's `network_proxy` is marked experimental | If it goes, the network stays closed, which is the safe side; the real test shows it |
| Linux behaves otherwise | Step 1 |
| Many commands ask to leave, and users press Allow | The card says what it means; no lasting yes. Counted in SC-004 |
| Users take the sandbox for more than it is | The popover and the page name what is not covered, first of all reading |
| Codex in Full access is the only way without a sandbox | The question says that nothing asks then |

## Spec adjustments found while planning

1. **US2.1**: Claude Code keeps a yes for an address for the whole session, so there is no "Allow once" for it. Its
   request does not name the command; the card shows it when only one runs.
2. **US2.2, Edge Cases**: with the network at Ask, Claude Code's `bypassPermissions` lets addresses through. The session
   says so.
3. **US1.5, FR-002**: a commit by Codex asks to run outside, also in a worktree. Found while building: git's places in
   the main checkout, once open, let a command point the worktree at other hooks (R4).
4. **US1.6**: a second, weaker mark where only the system's error text points to the sandbox.
5. **US3.1, US3.3**: a reason only where the agent gives one. Without a sandbox Codex does not ask at all.
6. **FR-008**: Codex's own rules cannot be turned off; the session names them.
7. **Edge Cases**: a folder's loosening settings are not used at all, instead of counting once allowed. Caches stay
   closed. Local servers are allowed, and with them services on this computer.
8. **"Off for this session"** ends with a restart of Coris.
9. **Design reference**: the drawing comes after the plan, as in `091`.

## Complexity Tracking

No violation.
