# Tasks: Run an agent's commands in a sandbox

**Input**: `specs/092-command-sandbox/` (`plan.md`, `spec.md`, `research.md`, `data-model.md`, `contracts/core-api.md`, `contracts/ui.md`, `quickstart.md`)

**Tests**: required by the constitution (II) and FR-012 to FR-014. Every task ships its tests in the same change. The gates start no real agent; the tests that do are ignored and run by hand. Interactive UI gets GPUI window tests.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.

## Phase 1: Setup

- [x] T001 The module `crates/coris_agent/src/sandbox.rs` with its line in `lib.rs`: `Wish`, `Sandbox`, `Reach` as defined in `data-model.md` "Wish", "Sandbox of a session" and "Request"; `state` (research R1, R7; FR-006, FR-012). Tests: every row of the state table; an old adapter, an agent the user added, a system without a sandbox

## Phase 2: Foundational (blocks every story)

- [x] T002 The two settings in `crates/coris_agent/src/permissions.rs`: `PermissionLayer.sandbox`, `PermissionLayer.sandboxed_commands`, `PermissionValues.sandbox` as defined in `data-model.md` "Settings", with the problems to report (research R2; FR-005). Tests: each layer with `false` over `true` and `true` over `false`; `allow` from each layer; values that do not read; an added folder (depends on T001)
- [x] T003 `Call.reach` and `Call.hosts` as defined in `data-model.md` "Request", and the order of research R6 in `Policy::decide` (FR-007 to FR-009). Tests: the four `decide` rows of `quickstart.md`, in every mode (depends on T002)
- [x] T004 [P] What Claude Code is told in `crates/coris_agent/src/acp.rs` and `mcp.rs`: every row of `contracts/core-api.md` "Claude Code", beside what `091` passes (research R3; FR-001). Tests: each row, allowed and restricted (depends on T001)
- [x] T005 [P] What Codex is told in `crates/coris_agent/src/process.rs`: `Spawn.sandbox` and the profile of `contracts/core-api.md` "Codex" (research R4, R9). Tests: both networks, the user's own keys, folders that do not exist (depends on T001)
- [x] T006 Reading requests and results in `crates/coris_agent/src/acp/v1.rs`, `driver.rs` and `conversation.rs`: research R5; `PermissionRequest` as defined in `data-model.md` "Request"; `stopped` of research R10 (FR-007, FR-008). Tests: each request of R5; Codex's "always" is not offered; the four cases of "Stopped" (depends on T003)
- [x] T007 The mode of Codex in `crates/coris_agent/src/driver.rs`: `workspace-write` once the session is open, before its first message (research R7; FR-004, FR-006). Tests with the fake agent (depends on T004, T005, T006)
- [x] T008 `missing`, `own_settings` and `codex_rules` in `crates/coris_agent/src/sandbox.rs` (research R3, R4, R8; US5.1, FR-004). Tests: a made-up `PATH` with neither program, one, and a `bwrap` that fails; settings that do not read (depends on T001)
- [x] T009 New `crates/coris_agent/tests/sandbox_real.rs`, ignored: the two tables at the top of `research.md`, with a fake secret (FR-013). Run on macOS here; Linux in T010 (depends on T007)
- [x] T010 T009's tests on Linux, and the open points of research R8; write what they show into `research.md` (depends on T009)
  *Accepted as done by the user on 2026-12-30, without a recorded check*
- [x] T011 `AgentSessions` in `crates/coris_ui/src/agent_sessions.rs` and `agent_sessions/review.rs`: the wish in `Opened` and `told`, opened again when it differs, off and on for a session, waiting while `Missing`, `check_sandboxes` (US1.1, US3.3, US5.1; research R7, R8). Tests with the fake agent: a change during a turn; opened again once; off for one session only; nothing sent while missing (depends on T007, T008)

**Checkpoint**: the limit holds, proved without any new screen. The switch works from the settings file.

## Phase 3: User Stories 1 and 5 — Commands stay in the folder; tell when it does not work (P1) 🎯 MVP

**Goal**: the switch, the mark, and an honest word when it cannot start.

**Independent test**: with the switch on, a script writes in the folder and not in the home folder; without the needed programs no command runs and the session names what is missing.

- [x] T012 [US1] The drawn screens: record the design commit in `spec.md` "Design reference" and bring `contracts/ui.md` in line with the drawing
- [x] T013 [US1] The section in `crates/coris_ui/src/permissions_view.rs` (US1.1, US2.4, US5.2; `contracts/ui.md` "SANDBOX"). Window tests: the switch at each scope, a system without a sandbox, keyboard and names (depends on T011, T012)
- [x] T014 [US1] The mark and its popover in `crates/coris_ui/src/composer.rs` (US1.3, US1.4; `contracts/ui.md` "The mark"). Window tests: each state, each note (depends on T011, T012)
- [x] T015 [US1] The lines in `crates/coris_ui/src/chat.rs` (US1.6; `contracts/ui.md` "Lines in the chat"). Window tests: each line (depends on T006, T012)
- [x] T016 [US5] The bar in `crates/coris_ui/src/chat.rs` and the count in "need you" (US5.1; `contracts/ui.md` "The bar"). Window tests: the message waits; both buttons (depends on T014)

## Phase 4: User Story 2 — Decide about the network by address (P1)

**Goal**: a card names the address.

**Independent test**: with the network at Ask, the fake agent asks for an address: Deny and Allow answer as said, and nothing lasts beyond the session.

- [x] T017 [US2] The two requests with addresses in `crates/coris_ui/src/chat.rs` (US2.1 to 2.3; FR-010; `contracts/ui.md` "Requests"). Window tests: the buttons, a long address, hidden characters, keyboard (depends on T006, T012)

## Phase 5: User Story 3 — When a command needs more (P1)

**Goal**: one command may leave, by the user's word.

**Independent test**: in mode Auto with an Allow rule the fake agent asks to leave: a card waits; the next command is inside again.

- [x] T018 [US3] The request to leave in `crates/coris_ui/src/chat.rs` (US3.1, US3.2). Window tests: the independent test; nothing that lasts is offered (depends on T017)
- [x] T019 [US3] Turning it off, and the questions before Codex's "Auto review" and Full access, in `crates/coris_ui/src/composer.rs` and `dialog.rs` (US3.3, US3.4; `contracts/ui.md` "Questions"). Window tests: each question, Cancel is the default, another session keeps its own (depends on T014)

**Checkpoint**: US1, US2, US3 and US5 ship together.

## Phase 6: User Story 4 — Fewer questions in the sandbox (P2)

**Goal**: commands in the sandbox run without a card.

**Independent test**: "Commands in the sandbox" at Allow, mode Ask: no card in a sandboxed session, a card in another; a Deny rule still refuses.

- [x] T020 [US4] The row "Commands in the sandbox" in `crates/coris_ui/src/permissions_view.rs` and its line in the chat (US4.1 to 4.3). Window tests: the independent test, dim while off, each scope (depends on T013, T015)

## Phase 7: Polish

- [x] T021 [P] `docs/ARCHITECTURE.md`; `specs/015-settings-permissions/spec.md` (settings, FR-006, FR-014) and `specs/091-folder-contents/spec.md` (a folder's sandbox keys) (FR-016)
- [x] T022 [P] `site/content/docs/agents/permissions.mdx`: the sandbox and what it does not cover (FR-003, FR-016)
- [x] T023 Views in `crates/coris_ui/src/visual.rs`, listed in `crates/coris_ui/examples/shot.rs`; compare with the drawing (depends on T020)
- [x] T024 Quality gates: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (SC-001)
  *The gates pass in CI on Linux and macOS at `03addfb` (run 52257602380)*
- [x] T025 The checks by hand of `quickstart.md`, SC-002 to SC-005 (depends on T023)
  *Accepted as done by the user on 2026-12-30, without a recorded check*

## Dependencies

- T001 → T002 → T003 → T006 → T007 → T009 → T010; T004, T005 and T008 beside T002; T011 needs T007 and T008.
- Every screen needs the drawing (T012). US2 and US3 share `chat.rs` with T015 and T016: one at a time. US4 needs US1.
- `sandbox.rs` is edited by T001, T005 and T008, `permissions_view.rs` by T013 and T020.

## Parallel examples

- Foundation: T004 (`acp.rs`) and T005 (`process.rs`) beside T002 and T003 (`permissions.rs`).
- US1: T013 (`permissions_view.rs`) beside T014 (`composer.rs`). Polish: T021 with T022.

## Implementation strategy

1. Foundation up to T010. If Linux behaves otherwise than `research.md` says, the plan changes before any screen is built.
2. The screens are drawn meanwhile.
3. US1 and US5, the MVP, then US2 and US3; none ships without the others. US4 last.
