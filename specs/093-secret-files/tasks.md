# Tasks: Ask before an agent reads a secret file

**Input**: `specs/093-secret-files/`: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

## Phase 1: Foundation

- [X] T001 `crates/coris_agent/src/secrets.rs`: `Names` as in `data-model.md` "Names"; `own`, `add`, `is_secret`, `leads_to_secret`, `find`, `remaining`, `refused` (R2 to R4). Tests: quickstart rows 1 to 3
- [X] T002 `permissions.rs`: `Action::ReadSecrets`, `secret_files` of a layer and of the values, the step in `decide` (FR-001, FR-002; `contracts/core-api.md`). Tests: quickstart rows 4 and 5 (depends on T001)
- [X] T003 `sandbox.rs`, `acp.rs`, `process.rs`: the new fields of `Wish`, the rules and `denyRead`, the profile of Codex (FR-003, FR-006). Tests: row 6 (depends on T001)

## Phase 2: User Story 1 — The agent asks for the file (P1)

- [X] T004 [US1] `driver.rs`, `conversation.rs`: `PermissionRequest.secrets`, its options, "for this session", `fs/read_text_file`, `ToolCall.secret` (US1.1 to 1.5; `data-model.md` "Request", "Tool call"). Tests: rows 7 and 8 (depends on T002)
- [X] T005 [US1] `saved.rs`, `review.rs`, `compose.rs`, `process.rs`: nothing is kept (FR-009; R6). Tests: row 7 over the rows and the log (depends on T004)
- [X] T006 [US1] The card and the row in the chat, in `crates/coris_ui/src/secrets_view.rs` and `chat.rs`; no yes from elsewhere. Window tests (depends on T004)

## Phase 3: User Story 2 — Commands cannot read it (P1)

- [X] T007 [US2] `agent_sessions/sandbox.rs`: names and opened files in the wish; new files before a message, in `driver.rs` (US2.1, 2.3). Tests with the fake agent (depends on T003)
- [X] T008 [US2] The line under a command, the question, the popover (US2.2 to 2.5). Window tests (depends on T007)

## Phase 4: User Story 3 — Say which files are secret (P2)

- [X] T009 [US3] SECRET FILES and the action in `permissions_view.rs` (US3.1 to 3.4, US2.4). Window tests (depends on T002)

## Phase 5: User Story 4 — Not by the user's own slip (P2)

- [X] T010 [US4] The question before sending, from the chat and from New session (US4.1, 4.2). Window tests (depends on T001)

## Phase 6: Polish

- [X] T011 `015`, `027`, `092`, `docs/ARCHITECTURE.md`, the site's pages on permissions and privacy (FR-016)
- [X] T012 A view in `visual.rs`, listed in `shot.rs`; compare with the drawing (depends on T006, T008 to T010)
- [X] T013 The real agents: `tests/sandbox_real.rs` (FR-013, SC-002) (depends on T007)
- [X] T014 Gates (SC-001); SC-003 to SC-005 by hand. Gates pass on macOS; by hand is open, above all SC-005, a dev server that needs `.env`; Linux is open
  *Accepted as done by the user on 2026-12-30, without a recorded check; the gates pass in CI on Linux and macOS at `03addfb` (run 52257602380)*

T001 to T008 ship together. `permissions_view.rs` and `chat.rs` are each edited by one task at a time.
