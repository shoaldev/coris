# Contract: texts and places (092)

Not drawn yet. This is the brief for `shoal-design`; where the drawing differs, the drawing decides on layout and
labels, and this file follows.

## Settings › Permissions › SANDBOX

Between the mode and the actions.

| Row | Text |
|---|---|
| Sandbox | "Commands can write only in the session's folders, and reach only addresses you allow." Switch |
| Commands in the sandbox | "As Run terminal commands" / "Allow". Dim while the switch is off |
| Cannot start | "Needs bubblewrap and socat. Install them with `sudo apt install bubblewrap socat`" / "Not available on this system" |
| What it does not cover | "Files agents open with their own tools, hooks, MCP servers, and most files outside that commands only read." |

At the Workspace and Folder scopes "off" is disabled when it is on above, with the tooltip "A project can turn the
sandbox on, not off". While it is off, "Use the network" has the hint "commands reach it without asking".

## The mark beside the mode

| State | Mark | Popover |
|---|---|---|
| On | "Sandbox" | "Claude Code's sandbox": where commands write, what they reach, what is not covered, the notes; "Turn Off for This Session…" |
| Own | "Codex's sandbox" | "Codex can let commands out of it by itself." |
| Off | "Sandbox off", in yellow | "Turn On" |
| Missing | "No sandbox", in red | As the bar |
| None | "No sandbox for this agent", dim | Why: none, too old, or this system |
| NotAsked | none | |

Notes, one line each:

- "Your Claude Code settings run these outside: `docker *`."
- "In this mode addresses are not asked about."
- "This folder's own sandbox settings are not used. No command here can ask to run outside."
- "Codex asks for the network as a whole, not for an address." "Commits in this folder ask to run outside."
- "Codex has rules of yours that run commands outside without asking."
- "Holds from your next message on."

## Requests

| Request | Title | Body | Buttons |
|---|---|---|---|
| Address | "Connect to registry.npmjs.org?" | The command, when exactly one runs | Deny, Allow for This Session |
| Command with addresses | "Run and connect to example.com?" | The command, every address | Deny, Allow Once |
| Leaves | "Run outside the sandbox?" | The command, the agent's reason. "It can then change any of your files and reach any address." | Deny, Allow Once |

None has "Allow always". A long address is not cut: its end decides who owns it.

## Lines in the chat

"Allowed: in the sandbox" · "Outside the sandbox" · "Stopped by the sandbox" · "Stopped by the sandbox: example.com" ·
"Probably stopped by the sandbox".

## Questions

| When | Title | Text | Buttons |
|---|---|---|---|
| Turn off, Claude Code | "Turn the sandbox off for this session?" | "Commands can then change any of your files and reach any address. Your permissions still ask." | Cancel, Turn Off |
| Turn off, or Full access, Codex | the same | "Codex then runs every command without asking." | Cancel, Turn Off |
| Auto review, Codex | "Let Codex decide what leaves the sandbox?" | "In this mode Codex runs commands outside without asking you." | Cancel, Use Auto Review |

## The bar when it cannot start

"The sandbox cannot start: `bwrap` is missing" with the line to install it, "Try Again" and "Turn Off for This
Session…". The session counts in "need you", and its message waits.
