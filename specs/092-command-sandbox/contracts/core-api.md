# Contract: core API and what agents are told (092)

## `coris_agent::sandbox`

| Function | Does |
|---|---|
| `Wish::reach(agent, asked) -> Reach` | Pure: what a request means (R5) |
| `state(agent, wish, mode, missing) -> Sandbox` | Pure |
| `missing(agent, env) -> Option<String>` | Linux: looks for the programs, starts `bwrap` once. Blocks: for a background thread |
| `own_settings(env) -> OwnSettings` | `sandbox.enabled` and `sandbox.excludedCommands` of the user's Claude Code settings (`CLAUDE_CONFIG_DIR`), nothing else of the file |
| `codex_rules(env) -> bool` | Whether `~/.codex/rules` has one that allows |
| `closed_places(env) -> Vec<PathBuf>` | Those of R9 for Codex that exist |
| `stopped(output) -> Option<Stopped>` | Pure (R10); called when the line is drawn |

`McpLaunch` gains `sandbox: Wish`, `Spawn` gains `sandbox: Option<bool>`: with a sandbox, and whether the network is open.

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
| Only the user's own settings turn it on | `enabled`, `failIfUnavailable`, the rules and the hook; no `network` |
| No sandbox is wanted | nothing |

In a restricted folder they are passed too: they come from Coris, not from the folder.

## Codex

`CODEX_CONFIG`, beside `projects` of `091` and the user's own keys:

```json
{ "features": { "network_proxy": true }, "default_permissions": "coris",
  "permissions": { "coris": { "extends": ":workspace", "filesystem": { "/home/u/.ssh": "deny" },
    "network": { "enabled": true, "allow_local_binding": true } } } }
```

Network Allow adds `"domains": {"*": "allow"}`. The mode `workspace-write` is set once the session is open, before its
first message.

## `AgentSessions` (`coris_ui`)

| Function | Does |
|---|---|
| `sandbox(id) -> Sandbox` | For the mark |
| `set_sandbox_off(id, off)` | From the next message on |
| `sandbox_missing(agent) -> Option<&str>` | For the settings and the bar |
| `check_sandboxes()` | At the start, and for "Try Again" |

`Opened` (`091`) gains the wish; `told` (Codex) what its process was started with.
