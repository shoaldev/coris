# Research: Run an agent's commands in a sandbox (092)

Each entry: the decision, why, and what else was weighed. What only a run on Linux can answer is named in R8.

**Tried on 2026-12-26** on macOS in temporary folders, over ACP without Coris: Claude Code adapter 0.119.2 (CLI
2.1.357) with a small model, Codex adapter 2.14.1 (CLI 0.177.4). Nothing was tried on Linux.

| Claude Code, `sandbox: {enabled, failIfUnavailable}` in the session's options | Result |
|---|---|
| Write outside the folder, from a script, through a link | "Operation not permitted" |
| Read `~/.ssh`; write `.git/hooks` or `.git/config`, also the main checkout's from a worktree | refused |
| Write `commondir` or `config.worktree` of the worktree in `.git/worktrees/<name>` | refused |
| Commit in a worktree; write in an added folder; `cargo build --offline` | works |
| `dangerouslyDisableSandbox` in a command, the agent's mode `auto` | **ran outside, Coris was not asked** |
| The same with the ask rule of R3, in `auto` and in `bypassPermissions` | a request, `rawInput.dangerouslyDisableSandbox: true` |
| A new address, mode `default` | a request `SandboxNetworkAccess` with `rawInput.host`, without the command |
| "Allow once" for it, then the same address again | no second request; a refusal is asked again |
| A new address, mode `auto` | refused without a request; the output names it in `<sandbox_violations>` |
| The same with `allowed_domains` in the command, mode `auto` | the agent may let it through by itself |
| The same with the hook of R3 | a request with the addresses; it holds for that command |
| A new address, mode `bypassPermissions` | goes through; with `strictAllowlist` it does not |
| `excludedCommands` in the user's or the project's settings | runs outside, with no sign in request or result |
| `allowUnsandboxedCommands: false` | nothing leaves; what the project loosens is ignored |
| A server on 127.0.0.1 and `curl` to it | only with `network.allowLocalBinding` |
| `sandbox_enabled` in the `init` message | `true` with the options, `false` without; reaches Coris over ACP v1 only |

| Codex, mode `workspace-write`, with the configuration of R4 | Result |
|---|---|
| Write outside, from a script, through a link | refused |
| Read a folder set to `deny` | refused; without the setting `~/.ssh` can be read |
| Commit in a worktree, git's places passed as added folders | works; `.git/config` and `.git/hooks` stay closed, `commondir` does not (R4) |
| Commit in the folder itself | refused: `.git` is read only, and added folders do not change that |
| A new address | refused, "was blocked: domain is not on the allowlist" |
| `domains: {"*": "allow"}` | every address goes through |
| A server on 127.0.0.1 and `curl` to it | only with `allow_local_binding` |
| A command that is to run outside | an ordinary command request with nothing that tells it apart |
| Mode `agent` ("Auto review") | **a reviewer of Codex lets commands out by itself** |
| Mode `agent-full-access` | no sandbox, no requests, and the configuration does not count |

## R1. Whose sandbox, and where the code lives

**Decision.** The agents' own. A new module `coris_agent::sandbox` holds the state of a session, what each agent is told
and what a request means. `permissions.rs` decides.

**Why.** Both hold on macOS and are turned on without a file. Options of the agents stay in their crate (principle V).

**Weighed.** Coris's own around the whole agent: the agent needs its network, login and settings, so the limit would
be much wider, for two systems to maintain.

## R2. The two settings

**Decision.** `permissions.sandbox: true|false`, default false. A workspace or folder can only set `true`; `false` there
is ignored and reported, also in a trusted folder. `permissions.sandboxed_commands: "as_run_command"|"allow"`, default
the first; "allow" follows the rule of `015` FR-014.

**Why.** A folder must not be able to remove the limit that protects from it. It gives nothing away by adding one.

## R3. Claude Code

**Decision.** With the sandbox on, the options of the [contract](./contracts/core-api.md#claude-code) go with each
session.

- **Leaving**: ask rules for `dangerouslyDisableSandbox` on `Bash` and `Monitor`. They hold in every mode of the agent.
- **Addresses in a command** (`allowed_domains`): an ask rule does not match a list, so a `PreToolUse` hook turns such a
  command into a request.
- Both are passed too when only the user's own settings turn the sandbox on (`sandbox.enabled` in their `settings.json`).
  Coris then adds `failIfUnavailable` and nothing about the network. With no sandbox wanted, nothing is passed.
- **"Use the network"**, after Coris's mode is applied: Allow is `allowedDomains: ["*"]`, Deny is `strictAllowlist`, Ask
  is neither.
- **Local servers**: `allowLocalBinding: true`, for the browser check (`088`). Commands then also reach what listens on
  this computer, such as a database; the page says so.

**The folder's own `sandbox` keys.** When a trusted folder brings any that loosen (the list of `091`), Coris adds
`allowUnsandboxedCommands: false`, and Claude Code ignores them. The price: no command there can ask to leave.

**The user's own `excludedCommands`** cannot be taken back, and nothing shows when they ran outside. Coris reads that
one list from the user's `settings.json`. While it is not empty, "Commands in the sandbox" does not count for Claude
Code, and the session names the commands.

**Weighed.** `allowUnsandboxedCommands: false` always: no way out for one command (US3), so users would turn everything
off. `autoAllowBashIfSandboxed`: Coris would not see the command, and its Deny rules would not count.

## R4. Codex

**Decision.** The session works in the mode `workspace-write`, where every command request means "outside the sandbox".
`CODEX_CONFIG`, which Coris passes already, gets a permission profile: folders with credentials denied, local servers
allowed, and the network open only when "Use the network" is Allow.

**Limits**, which the session and the page name:

- No question per address. The network is closed, and the agent asks to run the command outside. US2.3 covers it.
- A commit asks to run outside, in the folder and in a worktree.
- The network is set for the whole process, so for all its sessions: it is open only when every folder with a Codex
  session allows it. A change starts the process again, as a change of trust does (`091` R8).
- Rules the user gave Codex ("don't ask again for …", `~/.codex/rules`) run commands outside without asking. There is
  no setting to turn them off. Coris does not offer that answer while the sandbox is on, and says when such rules exist.

**Weighed.** Git's places in the main checkout (`objects`, `refs`, `logs`, `worktrees/<name>`) as added folders, so that
a commit in a worktree works. But `worktrees/<name>/commondir` says where git finds hooks and configuration. A command
that can write it chooses what runs, outside the sandbox, the next time the user or Coris calls git there.

A program of Coris's own in `CODEX_PATH` that adds profiles as arguments. It worked, and commits in the
folder too, but it puts a script between the adapter and Codex, and gave no question per address either.

## R5. What each request means

| Request | Meaning |
|---|---|
| Claude Code, `SandboxNetworkAccess` | An address. "Allow for This Session" and "Deny": the agent keeps a yes for the session, so "once" would be untrue |
| Claude Code, `allowed_domains` | A command in the sandbox with addresses, for this command |
| Claude Code, `dangerouslyDisableSandbox: true` | Leaves |
| Claude Code, any other command | In the sandbox, when the session was opened with it and R3's exceptions do not apply |
| Codex with the sandbox on, any command | Leaves; also one that a rule of the user's set to "prompt", which is the safe reading |

Only "once" and "deny" are offered for one that leaves, whatever the agent sends.

## R6. The order of decisions

**Decision.** In `Policy::decide`, after what `015` and `091` have:

1. Deny rules and actions at Deny. 2. Restricted folder. 3. **Leaves: ask.** 4. Guarded edits: ask. 5. Allow rules.
6. **In the sandbox and "Commands in the sandbox" at Allow.** 7. The mode.

Steps 5 to 7 answer for the command. An address in the call is decided by "Use the network" as well, and the stricter
one wins. In step 6 the other actions of the call (push, outside the workspace) keep their own levels.

**Why.** A yes given for work within the limit is none for work outside it (FR-008).

## R7. What a session shows

**Decision.** For Claude Code it is what the session was opened with: `failIfUnavailable` makes the agent end with an
error where it cannot keep to it. The `init` message would say so too, but the adapter hands it on over ACP v1 only, and
Coris speaks v2 with it. For Codex it follows from the mode.

**Modes.** Picking `agent` or `agent-full-access` in Codex asks first. A session that would open in one of them opens in
`workspace-write`. Claude Code's `bypassPermissions` keeps the sandbox and the question about leaving, but lets every
address through at Ask; the session says so.

**Off for this session** is kept in memory only. After a restart of Coris the switch counts again. For Claude Code it is
`enabled: false`; for Codex it is full access, its only mode without a sandbox, so the question says that nothing asks
then.

## R8. When it cannot start

**Decision.** `failIfUnavailable: true`, by the documentation an error instead of running without. Before that, on
Linux, Coris looks for `bwrap` and `socat` in the environment agents get, and runs `bwrap` once with `true` in it: some
systems (Ubuntu 24.04) install it but forbid what it needs. The same answer serves the switch in Settings. macOS needs
nothing; on Windows the section says "Not available on this system".

An adapter older than the ones tried reads as "No sandbox for this agent", since it might ignore the options in silence.

**Open until step 1 of the plan, on Linux**: that no command runs when either agent cannot start it; whether Codex's
bundled helper works where `bwrap` is missing; whether a server started in the sandbox can be reached from outside
(network namespaces suggest not; then a server for the browser check has to run outside, which asks).

## R9. Which folders stay open or closed

**Decision.** No cache in the home folder is opened. `~/.cargo`, `~/.npm` and Go's build cache hold code that other
projects run later. A build with everything there works; a fetch asks to run outside.

**Closed for reading**: Claude Code's own preset covers SSH, cloud tools, Vault, GnuPG and its login. For Codex, Coris
passes those of the same places that exist: `~/.ssh`, `~/.aws`, `~/.config/gcloud`, `~/.azure`, `~/.okta`,
`~/.vault-token`, `~/.terraform.d`, `~/.gnupg`, `~/.claude/.credentials.json`, `~/.codex/auth.json`. Everything else can
be read, and environment variables and the Keychain are not covered; the page says so.

## R10. "Stopped by the sandbox"

**Decision.** For a command in the sandbox: a `<sandbox_violations>` block, or Codex's sentence about the allowlist,
marks the line "Stopped by the sandbox", with the address when it is named. "Operation not permitted" or "Read-only file
system" alone marks it "Probably stopped by the sandbox", since a command can fail so for its own reasons.
