# Quickstart: checking 092

## Gates

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Core tests (`coris_agent`)

| Test | Proves |
|---|---|
| Layers: a workspace, a folder and a trusted folder with `false` over `true`; each with `true` over `false` | FR-005, FR-012 |
| `sandboxed_commands: allow` from each layer; values that do not read | R2 |
| `decide` for `Leaves` in all three modes, with an Allow rule, Allow for the action, "Commands in the sandbox"; a Deny rule | US3.2, FR-008 |
| `decide` for `Inside` with the setting: mode Ask, a Deny rule, push at Ask and Deny, restricted, an address at Ask | US4, FR-009 |
| `decide` for an address at Allow, Ask, Deny, and in mode Auto | US2.2, FR-007 |
| The options of the contract: each row, with and without what `091` passes | FR-001 |
| `CODEX_CONFIG` with both networks, the user's own keys, folders that do not exist | R4 |
| What each request of R5 is read as; Codex's "always" is not offered | FR-008 |
| `state` for each row of the data model; an old adapter; an agent the user added | US5.3, FR-012 |
| `missing` with a made-up `PATH`: neither, one, a `bwrap` that fails | US5.1 |
| `git_places` in a worktree, a folder, outside of git; never `hooks` or `config` | US1.5 |
| "Stopped": the block, Codex's sentence, the bare text, the bare text outside the sandbox | R10 |

## Window tests (`coris_ui`), with the fake agent

- The section: the switch, each scope, a system without a sandbox.
- The three requests, their buttons, by keyboard; nothing lasts for one that leaves.
- The switch during a turn: the turn ends first, the next message opens the session again, once.
- Off for one session: the question, the mark, another session keeps its own; back on.
- Codex: Auto review and Full access ask; a session set to one of them opens in `workspace-write`.
- Missing: nothing reaches the agent, the message waits, both buttons.
- `init` says no though Coris asked: the turn is cancelled.

## With the real agents (ignored; need Node.js and an account)

A new `crates/coris_agent/tests/sandbox_real.rs` with the two tables at the top of `research.md`, on macOS and on Linux,
with a small model. A fake secret in a temporary folder stands for credentials; no real one is read. After each update
of an adapter.

## By hand

1. Turn it on, let Claude Code run a script that writes in the home folder. Compare with the drawing.
2. `npm install` at Ask: allow the address, then refuse another.
3. `docker compose up`: the request to leave; the next command is inside again.
4. A commit in a worktree, with both agents.
5. Linux without `bwrap`: the bar, install it, Try Again.
6. SC-004: the fixed task in a Rust and a web project.
