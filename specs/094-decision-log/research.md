# Research: A log of what agents were allowed to do (094)

Each entry: the decision, why, and what else was weighed. All of it was read in the code at `191db1d`.

## R1. What decided, as a value

**Decision**: `Decision::Allow` and `Decision::Deny` get `by: By` beside `reason`. `PermissionValues` remembers for the
mode, each action and each rule in which layer it is written.

**Why**: FR-001 wants what the decision itself knew. `reason` is a sentence for the chat, without the scope, and its
wording changes. The scope is known only while the layers are merged.

**Else weighed**: parsing `reason`; looking the rule up again when the entry is shown, which is wrong once it changed.

## R2. Where entries are made

**Decision**: in the driver, from the changes it applies to a conversation (`Recorder::changed`). The driver tells the
recorder before a request changes what decides it (`Recorder::decided`).

**Why**: all requests and calls go through `Driver::apply`, also those a side chat or an off tool refuses. The driver
thread has the policy and the values the traffic log hides, so an entry is masked before anyone else sees it.

- A request that ends without word of what decided was answered by a button: "You", with how long the button holds, or
  cancelled.
- A call that ends and had no request is "Not asked", if it is a command, an edit or a fetch. It is logged when it ends,
  since many agents name the command only in a later update.
- What a replay or a restored chat brings was logged when it happened, and is left out.
- Plans and questions are talk and are left out.

**Else weighed**: in the window, from saved chats. It would be late, would see a chat only when it is saved, and could
not tell a rule's scope.

## R3. Coris closes in the middle

**Decision**: `AgentProcess::left_open` gives the requests that wait ("Cancelled") and the calls that run ("Not asked").
The window writes them before it closes.

**Why**: the processes are stopped after the window's last events, so the driver cannot send them. If Coris is killed they
are missing; the chat is as incomplete then.

## R4. Calls between sessions

**Decision**: steps of `089` and `090` are entries of kind Session, placed by `SessionStep::at`. Listing and reading that
Settings allow are not.

**Why**: they are decided in the window, not by `Policy::decide`, but shown as steps in the conversation, so the recorder
sees them as well. Reading without a question is left out for agents' own tools too.

## R5. Where it is kept

**Decision**: two tables in the state database: `decision` with the entry as JSON, and `decision_since`. `DecisionLog` has
a queue and a connection of its own, and is run on the background executor.

**Why**: the database goes with the workspace: saving it under another name copies the log, forgetting it removes it.
JSON lets later specs add fields without a new schema. The connection of the window cannot be used on another thread.

- A failed write drops its entries and remembers a gap with its time and number. The gap is written with the next entry
  that can be.
- The removal of a deleted session's entries is tried again with the next run: words that should be gone must go.
- Entries over 90 days are removed at most once a day, and never shown.

**Else weighed**: a file of lines; it would need its own locking between two Coris processes and a way to delete.

## R6. Finding and folding

**Decision**: the tab reads all entries of the workspace once and filters in memory. Later reads ask only for rows after
the last one it has.

**Why**: *tried*: 50,000 entries are decoded, filtered and folded well under half a second (tests in both crates). The
text filter looks in the command and in the rule, both in JSON, which SQL would search badly.

## R7. Changes to permissions

**Decision**: each time the settings are taken over, the window compares the permission layers with those it saw last
and makes one entry for each value that differs (`layer_changes`). A layer seen for the first time is not a change.

**Why**: one place for the page, "Always allow", a pull and an agent's edit. Whether it was Coris is known from whether
the settings were read again because of the disk; another window of the same Coris is told apart by the layer it wrote
last (`WrittenHere`).

Trust, a folder's contents (`091`) and the sandbox of a session (`092`) are not in a settings layer and have a call each.

## R8. The way back

**Decision**: "Open in Chat" uses the way of a search result: open the session, archived or not, and scroll to the call.
"Show Rule" opens the page at the scope and marks the row. "Removed since" is worked out when the entry is drawn.

**Why**: an entry stays as it was; whether its rule is still there is a question about now.

## R9. The Deny rule

**Decision**: the suggested pattern is that of "Always allow" for the same command. The field says when the pattern does
not match the entry's command. Written like a rule added on the page.

**Why**: one meaning of a pattern everywhere. The scope is that of the rule that let it through, as the user is about to
correct it, otherwise the session's folder, otherwise User.
