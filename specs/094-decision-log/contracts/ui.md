# Contract: screens and texts (094)

Drawn in `coris/screens/Decisions.dc.html` (cards 1 to 11) and `SettingsPermissions.dc.html`. Texts are exact.

## The tab (card 1)

- Name "Decisions" with the icon `history`. One in a window; it can be closed and split like any other.
- Field "Filter", then "Any time", "Session", "Folder", "Agent", "Kind", "Outcome", "Decided by", the count, "⋯".
- The count: "312 entries", "1 entry"; with a filter "41 of 312" and "Clear".
- Under a line for each day ("Today", "Yesterday", "24 December 2026") rows of time, outcome, what, what decided, session. "× 6" on equal ones.
- The last line: "Not in this list: reading and searching without a question, and what hooks, MCP servers and the
  scripts behind a command did. Kept for 90 days on this computer, or until their session is deleted."

| Outcome | Icon | Color |
|---|---|---|
| Allowed | `check` | green |
| Denied | `circle-slash` | red, what decided too |
| Cancelled | `close` | muted |
| Not asked | `remove`, a line | dim, what decided too |
| Changed | `shield` | blue; "Changed outside Coris" in yellow |

## An opened entry (cards 2, 3, 7)

| Line | Text |
|---|---|
| The command, path or address | whole, up to twelve lines, then it scrolls |
| Decided by | "Rule `npm *`, allowed · web", and "Removed since" in yellow; "You, for this session. Later ones like it read “Not asked”." of an address; "Nobody. Claude Code ran this by its own rules, without asking Coris." |
| Session | "Fix flaky cart test · Codex · subagent Find flaky tests" |
| Folder, Time | "web"; "26 December 2026, 16:31:07" |
| Of a change | Before, After, File, Changed by: "Not in Coris’s settings: an editor, a pull or an agent", Time |

Buttons: "Open in Chat" while the session exists; "Show Rule" or "Show Setting" while it is there; "Deny Such Commands…" for a
command. Never one that allows. The sentence about "Not asked" is also the tooltip of these words in the row.

A folded row opens into its entries.

## Filters (card 5)

| Filter | Choices |
|---|---|
| Any time | Any time, Last hour, Today, Last 7 days |
| Session, Folder, Agent | All sessions, All folders, All agents, and what the log has |
| Kind | Any kind, Commands, Edits, Fetches and addresses, Sessions, Other, Changes to permissions |
| Outcome | Any outcome, Allowed, Denied, Cancelled, Not asked, Changed |
| Decided by | Anything, You, A rule, An action, A mode, Something else, Nobody |

One that is chosen has a blue border and shows its choice. Without a match: "No entry matches", "Clear Filters".

## Deny such commands (card 6)

"Deny such commands?" · "From the next request on, in every session the scope covers. What was done stays done." ·
PATTERN, a field, "`*` stands for anything." · WRITTEN IN, with the scopes there are · "Cancel", "Add Deny Rule".

- "This pattern does not match `npm publish --dry-run`." while it does not; the button works all the same.
- After it: "Deny rule `npm publish *` added · web" with "Show Rule".

## Nothing, a gap, clearing (cards 8, 9)

- "No decisions yet" · "Coris keeps them since 26 December 2026. Every request that you or Coris answer, and every command,
  edit and fetch an agent runs without asking, will be here."
- Once, as a message: "Decisions are not logged since 16:44: <reason>. Agents go on as before."
- In the list: "16:44 to 16:51: 12 entries are missing".
- "Clear the decision log?" · "All 312 entries of this workspace are deleted. Rules, settings, trust and chats stay as they
  are." · "Cancel" has the focus, "Clear Log".

## New ones, narrow (card 10)

- At the top and with nothing open they come in. Otherwise "3 new" over the list; it goes to the top.
- Under 640 px: no session, two lines in a row, the filters behind one button with their number.

## Keys and names (card 11)

| Key | Does |
|---|---|
| ↑ ↓, Home End | The entry before and after, the newest and the oldest |
| Enter | Opens or closes it |
| Ctrl F / ⌘ F | To the text |
| Esc | Closes the entry; in the field: empties it |
| Ctrl C / ⌘ C | Copies the command or path |

A row's name: "16:31, allowed, npm publish --dry-run, Rule npm *, web, Fix flaky cart test, Codex". The list's: "Decisions, 41 of
312".

## The ways in

- Palette: "Show Decisions", "Clear Decision Log…".
- Settings › Permissions: the link "Show Decisions" under the description. A row opened from an entry has a blue border until
  the next click.
- A session's "⋯" menu: "Show Decisions", with the filter Session set.
