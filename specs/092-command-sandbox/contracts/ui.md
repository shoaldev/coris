# Contract: texts and places (092)

Drawn in `shoaldev/shoal-design` @ `3bd741b`: `Sandbox.dc.html` (cards 1 to 12) and the section in
`SettingsPermissions.dc.html`. The drawing decides on layout and labels; this file says when each thing shows. The icon is
the codicon `terminal-secure`, new in `assets/icons/codicons`.

## Settings › Permissions › SANDBOX (card 11)

Between the mode and the actions.

| Row | Text |
|---|---|
| Sandbox | "Commands can write only in the session's folders, and reach only addresses you allow." Switch |
| Commands in the sandbox | "As “Run terminal commands”" / "Allow". Dim while the switch is off |
| Cannot start | "Needs bubblewrap and socat. `sudo apt install bubblewrap socat`", "Try Again" / "Not available on this system" |
| What it does not cover | Under the rows: "Not in it: files agents open with their own tools, hooks and MCP servers. Commands can read most of your files." |

At the Workspace and Folder scopes the switch is dim when it is on above, with the text "On in User. A project can turn
it on, not off." While it is off, "Use the network" has the hint "commands reach it without asking".

## The mark, before the mode (cards 1 to 3)

| State | Mark | A click opens |
|---|---|---|
| On | "Sandbox" | "Claude Code's sandbox" or "Codex's sandbox, set by Coris": writes, reaches, can read, what is not covered, the notes; "Settings", "Turn Off for This Session…" |
| Own | "Codex's sandbox" | "Codex's sandbox": "Codex can let commands out of it by itself." |
| Off | "Sandbox off", yellow | "Sandbox off": what that means; "Turn On" |
| Missing | "Sandbox failed", red | The text of the bar |
| Absent | "No sandbox", dim | "No sandbox for this agent", or this system |
| NotAsked | none | |

In a chat under 480 px only the icon stays, in its color.

Notes, one line each:

- "Your Claude Code settings run these outside: `docker *`."
- "In this mode addresses are not asked about."
- "This folder's own sandbox settings are not used. No command here can ask to run outside."
- "Codex asks for the network as a whole, not for an address." "Commits ask to run outside."
- "Codex has rules of yours that run commands outside without asking."
- "Holds from your next message on."

## Requests (cards 4 to 6)

| Request | Title | Body | Buttons |
|---|---|---|---|
| Address | "Connect to registry.npmjs.org?" | The command when exactly one runs, else "3 commands are running" | Allow for this session, Deny |
| Command with addresses | "Run and connect to 2 addresses?", with one its name | The command, every address | Allow once, Deny |
| Leaves | "Run outside the sandbox?" | The command, "Claude Code says: …" where it gives a reason, "It can then change any of your files and reach any address." | Allow once, Deny |

None has "Always allow". For one that leaves, and for an address with a character that cannot be seen, no button is
filled. A long address is not cut: its end decides who owns it.

## Lines in the chat (card 7)

"Allowed: in the sandbox" · "Outside the sandbox" · "Stopped by the sandbox" · "Stopped by the sandbox: example.com" ·
"Probably stopped by the sandbox".

"Allowed: in the sandbox" is the outcome line of the request, where every other reason stands; the others belong to the
command's row.

## Questions (cards 8 and 9)

| When | Title | Text | Buttons |
|---|---|---|---|
| Turn off, Claude Code | "Turn the sandbox off for this session?" | "Commands can then change any of your files and reach any address. Your permissions still ask." | Cancel, Turn Off |
| Turn off, or Full access, Codex | the same | "Codex then runs every command without asking." | Cancel, Turn Off |
| Auto review, Codex | "Let Codex decide what leaves the sandbox?" | "In this mode Codex runs commands outside without asking you." | Cancel, Use Auto Review |

While a turn runs, a line over the message box says "Sandbox off from your next message on" with "Undo". The names of
Codex's modes are its own: `workspace-write` is "Workspace access". A session that would open in "Auto review" or "Full
access" opens in that one and says so in a line.

## The bar when it cannot start (card 10)

"The sandbox cannot start: bubblewrap and socat are missing" with the line to install it and "Copy", "Try Again" and "Turn Off for This
Session…". The session counts in "need you", and its message waits.
