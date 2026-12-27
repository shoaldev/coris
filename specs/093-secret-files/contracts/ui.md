# Contract: texts and behaviour on screen (093)

Drawn in `SecretFiles.dc.html` and `SettingsPermissions.dc.html`.

## The request

| Part | Text |
|---|---|
| Title | "Read the secret file .env?"; with several, "Read 2 secret files?" |
| Path | whole, one on a line, in the code font |
| Line | "Its contents then go to the agent and its provider." |
| Buttons | "Allow once", "Allow for this session", "Deny" |

No button is filled and Enter allows nothing, as for a command that leaves the sandbox. It is allowed on the card only:
not from a notification, nor from the dialog of another session.

## In the chat

- "Read .env" with "contents not kept", and on it "Coris does not keep what is in secret files."
- A changed secret file: the diff while the session is open; once restored, "contents not kept".
- A command: "Could not read .env" under its line, with "Let Commands Read It…" where that is possible.

## Questions

| When | Title | Text | Buttons |
|---|---|---|---|
| Let Commands Read It… | "Let commands read .env?" | "Commands of this session can then read it from your next message on, and the agent through them. What they print is saved with the chat." | Cancel, Let Them Read It |
| Sending | "Send .env.local to Claude Code?" | "Its contents go to the agent and its provider. Coris does not keep them." | Remove It and Send, Cancel, Send |
| Sending several | "Send 2 secret files to Claude Code?" | the names, "are sent whole to the agent and its provider. Coris does not keep them." | Remove Them and Send, Cancel, Send |

"Cancel" is the default. For several attempts at once the title says "to the agents".

## The popover of the sandbox (`092`)

"Cannot read secret files, such as .env". Under it, for each one that was opened: "Can read .env" and "Close Again".

## Settings › Permissions

- ACTIONS, after "Read files in the workspace": "Read secret files", hint "in every mode"; no Allow.
- SECRET FILES, after ACTIONS: Coris's own patterns in one row, "Coris" beside it; then those of each scope with its name,
  "×" on those of the scope that is edited; a field with "+ Add". A pattern that cannot count shows why in a toast.
- Below: "In shop: .env, api/.env.local", six of a folder at most, then "and 3 more"; or "None in the open folders".
- Under it: "Agents ask before they open these." or, at Deny, "Agents cannot open these."; then "Commands in the sandbox
  cannot read them.", or with the sandbox off "Commands can read them: turn on Sandbox to keep them out."
