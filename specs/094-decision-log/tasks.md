# Tasks: A log of what agents were allowed to do

**Input**: `specs/094-decision-log/` (`plan.md`, `spec.md`, `research.md`, `data-model.md`, `contracts/core-api.md`, `contracts/ui.md`, `quickstart.md`)

**Tests**: required by the constitution (II) and FR-012 to FR-014. Every task ships its tests in the same change. Only the fake agent is used. Interactive UI gets GPUI window tests.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.

## Phase 1: Foundational (blocks every story)

- [x] T001 `Entry`, `Kind`, `Outcome`, `Scope`, `By`, masking and cutting in the new `crates/coris_agent/src/decisions.rs` as defined in `data-model.md` (FR-003, FR-004). Tests: every text of what decided, the cut, a token
- [x] T002 `by` in `Decision` and where each value is written, in `crates/coris_agent/src/permissions.rs` (research R1; FR-001). Tests: each way to decide (depends on T001)
- [x] T003 The recorder in the new `crates/coris_agent/src/decisions/recorder.rs`, told by `driver.rs`; `SessionEvent::Decided` and `AgentProcess::left_open` (research R2 to R4; FR-001, FR-002). Tests with the fake agent: the first row of `quickstart.md` (depends on T002)
- [x] T004 [P] `DecisionLog` in the new `crates/coris_workspace/src/decisions.rs` and schema 21 in `state.rs` (research R5; FR-005 to FR-007). Tests: `quickstart.md`, `coris_workspace`
- [x] T005 `Filter`, `fold`, `layer_changes`, `still_there` and the pattern in `crates/coris_agent/src/decisions.rs` (research R6, R7, R9; FR-012). Tests: each filter, folding over a day, each value of a layer, 50,000 entries (depends on T001)

**Checkpoint**: each decision is in the database, proved without a window.

## Phase 2: User Story 1 — See what happened (P1) 🎯 MVP

**Goal**: one list for all sessions.

**Independent test**: two fake agents in two folders; every way to decide shows once, newest first, and a click opens the right chat at the right place.

- [x] T006 [US1] Draw `Decisions.dc.html` and the link in `SettingsPermissions.dc.html`; bring `spec.md` and `contracts/ui.md` in line with the drawing
- [x] T007 [US1] The session of an entry in the new `crates/coris_ui/src/agent_sessions/decisions.rs`, and the feeding of the log in the new `decisions_view/log.rs` (FR-006). Window tests: a log that cannot be written, Coris closing (depends on T003, T004)
- [x] T008 [US1] `whole` in `crates/coris_project/src/brings/show.rs` (Edge Cases, text made to deceive), with its test
- [x] T009 [US1] The tab in the new `crates/coris_ui/src/decisions_view.rs`, with its place in `lib.rs`, `chat.rs`, `palette.rs` and `session_menu.rs`: rows, filters, an opened entry, "Open in Chat", new entries, narrow, keys and names (US1.1 to 1.7; FR-008 to FR-010, FR-015). Window tests: each (depends on T005 to T008)

## Phase 3: User Story 2 — From an entry to the rule (P1)

**Goal**: a rule that is too wide can be found and stopped.

**Independent test**: "Show Rule" opens the page at the right scope with the rule marked; "Deny Such Commands…" saves nothing before the yes.

- [x] T010 [US2] The mark and the link in `crates/coris_ui/src/permissions_view.rs`; "Show Rule", "Show Setting", "Removed since" (US2.1). Window test (depends on T009)
- [x] T011 [US2] The question in the new `crates/coris_ui/src/decisions_view/deny.rs` (US2.2, US2.3; FR-011). Window test: the next request is refused, the entry stays (depends on T010)

## Phase 4: User Story 3 — See what the user changed (P2)

**Goal**: changes to permissions stand between the commands.

**Independent test**: trust a folder, add a rule, choose mode Auto: three entries by "You".

- [x] T012 [US3] Layers compared, trust, a folder's contents and the sandbox of a session in `decisions_view/log.rs`, called from `permissions_view.rs`, `folder_contents/` and `agent_sessions/sandbox.rs` (US3.1 to 3.4; research R7). Window test: Settings, a file from outside, trust (depends on T007)

## Phase 5: User Story 4 — Clear it (P2)

**Goal**: the log is the user's to delete.

**Independent test**: after clearing, the list is empty and settings and chats are as before.

- [x] T013 [US4] "Clear Decision Log…" and the entries of a deleted session in `crates/coris_ui/src/decisions_view.rs` and `agent_sessions.rs` (US4.1, US4.2). Window test (depends on T009)

## Phase 6: Polish

- [x] T014 [P] `docs/ARCHITECTURE.md`; `specs/015-settings-permissions/spec.md` (the link) and `specs/027-agent-sessions/spec.md` (deleting a session) (FR-016)
- [x] T015 [P] `site/content/docs/agents/permissions.mdx` and `site/content/docs/reference/privacy.mdx` (FR-016)
- [x] T016 Views in `crates/coris_ui/src/visual.rs` and `decisions_view/sample.rs`, listed in `crates/coris_ui/examples/shot.rs`; compared with the drawing (depends on T013)
- [x] T017 Quality gates: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (SC-001)
- [x] T019 The decisions of `093`, once the branches came together: requests, what is sent, what commands may read, the patterns (US3.3; `data-model.md`, Secret files). Tests in `driver/tests.rs`, `decisions/tests.rs` and `agent_sessions/secrets_tests.rs`
- [x] T018 The checks by hand of `quickstart.md`, SC-004 (depends on T016)
  *Accepted as done by the user on 2026-12-30, without a recorded check*

## Dependencies

- T001 → T002 → T003 → T007 → T009 → T010 → T011; T004 beside T002; T005 needs T001 only.
- The tab needs the drawing (T006). US3 needs T007, US4 needs the tab.
- `decisions_view/log.rs` is edited by T007 and T012, `permissions_view.rs` by T010 and T012: one at a time.

## Parallel examples

- Foundation: T004 (`coris_workspace`) beside T002 and T003 (`coris_agent`).
- Polish: T014 with T015.

## Implementation strategy

1. The foundation first: what is not logged now cannot be shown later.
2. US1 and US2 ship together, as the spec says; US3 and US4 follow in the same change here.
