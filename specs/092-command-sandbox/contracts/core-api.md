# Contract: core API and what agents are told (092)

## `coris_agent::sandbox`

| Function | Does |
|---|---|
| `wish(values, off, locked) -> Wish` | Pure |
| `state(agent, wish, mode, said, notes) -> Sandbox` | Pure; `said` is the word of `init` |
| `missing(agent, env) -> Option<Missing>` | Linux: looks for the programs, starts `bwrap` once. Blocks: for a background thread |
| `excluded(env) -> Vec<String>` | `sandbox.excludedCommands` of the user's Claude Code settings (`CLAUDE_CONFIG_DIR`), nothing else of the file |
| `codex_rules(env) -> bool` | Whether `~/.codex/rules` has one that allows |
| `git_places(dir) -> Vec<PathBuf>` | For a linked worktree, those of R4 that exist |

`McpLaunch` gains `sandbox: Wish`, `Spawn` gains `sandbox: Option<CodexSandbox>` (the network, the closed folders). The
driver keeps the state and sends `AgentEvent::Sandbox(session, Sandbox)`.

## `Policy::decide`

Order in [research R6](../research.md#r6-the-order-of-decisions). New reason: "Allowed: in the sandbox".

## Claude Code

`_meta.claudeCode.options` with the sandbox on, beside what `091` passes:

```json
{ "sandbox": { "enabled": true, "failIfUnavailable": true,
    "network": { "allowLocalBinding": true } },
  "settings": {
    "permissions": { "ask": [ "Bash(dangerouslyDisableSandbox:true)", "Monitor(dangerouslyDisableSandbox:true)" ] },
    "hooks": { "PreToolUse": [ { "matcher": "Bash|Monitor", "hooks": [ { "type": "command", "command":
      "grep -q '\"allowed_domains\"' && printf '%s' '{\"hookSpecificOutput\":{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"ask\"}}' || true" } ] } ] } } }
```

| When | Also |
|---|---|
| Network Allow | `network.allowedDomains: ["*"]` |
| Network Deny | `network.strictAllowlist: true` |
| Locked | `allowUnsandboxedCommands: false` |
| Off for this session | `sandbox: {"enabled": false}` only |
| The switch is off | no `sandbox`; the rules and the hook stay |

In a restricted folder they are passed too: they come from Coris, not from the folder.

## Codex

`CODEX_CONFIG`, beside `projects` of `091` and the user's own keys:

```json
{ "features": { "network_proxy": true }, "default_permissions": "coris",
  "permissions": { "coris": { "extends": ":workspace", "filesystem": { "/home/u/.ssh": "deny" },
    "network": { "enabled": true, "allow_local_binding": true } } } }
```

Network Allow adds `"domains": {"*": "allow"}`. The mode `workspace-write` is set once the session is open, before its
first message. `additionalDirectories` holds the added folders and `git_places`.

## `AgentSessions` (`coris_ui`)

| Function | Does |
|---|---|
| `sandbox(id) -> &Sandbox` | For the mark |
| `turn_off_sandbox(id)`, `turn_on_sandbox(id)` | From the next message on |
| `try_sandbox_again(id)` | After `Missing` |

`Opened` (`091`) gains the wish; `told` (Codex) what its process was started with.
