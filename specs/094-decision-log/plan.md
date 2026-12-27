# Implementation Plan: A log of what agents were allowed to do

**Branch**: `feat/094-decision-log` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/094-decision-log/spec.md`

**Design reference**: `shoaldev/shoal-design`, branch `feat/coris-decision-log` (from `3bd741b`), `Decisions.dc.html` and
`SettingsPermissions.dc.html`; texts in [contracts/ui.md](./contracts/ui.md).

## Summary

A decision now says what decided it as a value (`By`), beside the sentence the chat shows. The driver of each agent
turns decisions and calls that never asked into entries, masked and cut. The window adds the session and hands them to
a queue in `coris_workspace`, which writes them to the database in the background. A new tab reads the log of the
workspace once, keeps it in memory and filters it there.

## Technical Context

**Language/Version**: Rust, edition 2024, toolchain pinned in `rust-toolchain.toml`.

**Primary Dependencies**: none new.

**Storage**: two tables in the state database, schema version 21.

**Testing**: `cargo test`; GPUI window tests with the fake agent ([quickstart](./quickstart.md)).

**Target Platform**: macOS and Linux; nothing in it depends on the system.

**Project Type**: desktop app (Cargo workspace).

**Performance Goals**: with 50,000 entries the tab opens and a filter answers within half a second (SC-003).

**Constraints**: no decision waits for the log; nothing the log holds leaves the computer or goes to an agent.

**Scale/Scope**: one tab, two commands, four user stories.

## Constitution Check

*Checked before research and again after the design: passes.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | Making, masking, filtering and folding entries is in `coris_agent::decisions`, storing them in `coris_workspace::decisions`. `coris_ui` draws and forwards. |
| II. Core logic is tested | yes | Quickstart's core table; window tests per story (FR-013, FR-014). |
| III. Untrusted until the user says | yes | The log only looks. From an entry the user can deny, never allow. |
| IV. No credentials | yes | Text is masked as in the traffic log before it leaves the driver, so also before it is written. |
| V. Protocols behind our own types | yes | An entry has Coris's own types; the store sees a string of JSON. |
| VI. Simplicity | yes | No trait, no dependency, no new crate. The filters use the select menu of Settings. |

## Project Structure

### Documentation (this feature)

```text
specs/094-decision-log/
├── spec.md
├── plan.md
├── research.md            # R1–R9
├── data-model.md
├── contracts/{core-api,ui}.md
├── quickstart.md
└── tasks.md               # /speckit-tasks
```

### Source Code (repository root)

```text
crates/coris_agent/src/
├── decisions.rs                           # NEW: Entry, By, Filter, fold, layer_changes
├── decisions/recorder.rs                  # NEW: entries from what changes in a conversation
├── permissions.rs                         # `by` in Decision, where each value is written
└── driver.rs                              # tells the recorder, SessionEvent::Decided
crates/coris_workspace/src/
├── decisions.rs                           # NEW: DecisionLog, a queue with its own connection
└── state.rs                               # schema 21
crates/coris_project/src/brings/show.rs    # `whole`: hidden characters made visible, all lines
crates/coris_ui/src/
├── decisions_view.rs                      # NEW: the tab
├── decisions_view/{log,deny,sample}.rs    # NEW: feeding the log; the question; pictures
├── agent_sessions/decisions.rs            # NEW: which session an entry goes with
├── permissions_view.rs                    # the link, the mark, what changed
├── session_menu.rs, palette.rs, chat.rs   # the ways in, the tab's name
└── select_menu.rs                         # long menus scroll
docs/ARCHITECTURE.md
specs/{015-settings-permissions,027-agent-sessions}/spec.md
site/content/docs/agents/permissions.mdx
site/content/docs/reference/privacy.mdx
```

**Structure Decision**: `coris_agent` knows what decided, `coris_workspace` owns the database. Neither knows the other;
the window carries entries from one to the other, as it does for saved chats.

## Design notes

**The decision says it itself.** `Decision::Allow` and `Decision::Deny` carry `By`. Nothing reads the sentence in the
chat again, so a changed wording cannot change the log.

**From what changed in the chat.** The recorder looks at the changes that the driver applies to a conversation. Each
request and each call goes through there once, whoever answered; a replayed or restored part is left out.

**One queue.** Adding, deleting a session's entries and clearing keep their order. What cannot be written is dropped,
counted and shown as a gap; it is not kept to be tried again, as the queue would grow without end.

**All in memory.** 90 days of entries are read when the tab opens. Filters then need no index and no query per letter.

## Order of work

1. **Core**: `By` in decisions, entries, the recorder, the store. Proved without a window.
2. **The drawing**, then the spec brought in line with it.
3. **US1 and US2 together**: the tab, filters, an opened entry, the rule, the Deny rule.
4. **US3 and US4**: changes to permissions, clearing, deleting a session.
5. Documents (FR-016), pictures, gates.

## Risks

| Risk | Handling |
|---|---|
| A new way to decide forgets the log | `by` is a field of `Decision`, so the compiler asks for it |
| "Not asked" fills the list for Claude Code | It is dim, equal ones fold, and Outcome filters it out |
| Users take the log for proof | The page and the tab say what is not in it; the page says who could change it |
| A secret the masking does not know | The page on privacy says so; deleting the session or clearing removes it |
| Agents that do not report a tool | They cannot be in the log; the spec's Assumptions say so |

## Spec adjustments found while planning

1. **US1.2**: the action's full name, "Action Edit files in the workspace · api". Three more texts: "2 rules · User",
   "Side chat", "Tool turned off".
2. **US2.1**: a mode has "Show Setting" only when it is written in Settings; one chosen in the chat is the session's.
3. **US3.2**: a settings file edited in Coris's own editor reads "Changed outside Coris" too: it was not changed in
   Settings.
4. **US4.2**: Coris does not ask before "Delete session", and this is no reason to begin. The tab's last line says that
   entries go with their session.
5. **Edge Cases**: a side chat's entries go with its main session; a draft's have no session and stay when it is
   discarded.
6. **Edge Cases, two windows**: Coris shows one workspace in one window, so nothing is to be kept in step.
7. **FR-001, FR-002**: a call without a request is logged when it ends, or as Coris closes. If Coris is killed, what ran
   at that moment is missing.
8. **FR-004**: cut at 4096 bytes.
9. **Listing and reading sessions** (`089`) that Settings allow is reading without a question and not logged.

## Complexity Tracking

No violation.
