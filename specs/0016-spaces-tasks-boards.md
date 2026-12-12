# 0016 — Spaces: Tasks and Boards

| Status | Created | Depends on |
|--------|---------|------------|
| Accepted | 2026-12-12 | 0003 §5; 0004 §4, §7; 0007 §1; 0008 §4.4; 0009 §1.8 |

## Summary

The app shows one vault through three *spaces*: **Vault** (the password
manager as before), **Tasks** (a Kanban task tracker) and **Canvas**
(whiteboards). Tasks and boards are ordinary entries told apart by their
type hint, so the 1.0 formats do not change (0015): a task or a board is
encrypted, synced, trashed, versioned and restored like any item, and older
apps show it as an *Other* item.

The owner asked for the three spaces, a Kanban-like tracker and an
Excalidraw-like whiteboard and delegated every design decision (owner,
2026-12-12, plan 0080); the owner decided that a board is one record, so edits
of one board on two devices before a sync are a conflict resolved by keeping
one version, and that search covers the current space only.

## Specification

### 1. Spaces

1.1. An entry whose lowercased type hint (0003 §5.1) is `task` belongs to the
**Tasks** space, one whose hint is `board` to the **Canvas** space, and every
other entry to the **Vault** space. The type hint stays a UI hint: it changes
nothing about encryption, storage or sync (0003 §5.1).

1.2. Vault lists, the item-type counts, group counts, the vault's item
count and Vault search show Vault-space entries only. Tasks and boards
appear only in their own spaces, plus the vault-wide pages: Trash,
Conflicts, Recovered (entries whose group is missing, a repair list),
history, snapshots and archives cover every space, and the lock, the
inactivity timer and sync cover the whole vault. The CLI keeps listing
every entry.

1.3. Search covers the current space only (owner, 2026-12-12): the command
bar searches Vault items in the Vault space, task titles in Tasks and board
names in Canvas.

1.4. Tasks and boards are not filed in groups (owner, 2026-12-12: looking
through groups for tasks is confusing). A new task or board goes into the
root group, and the spaces offer no group filter or choice. A task or board
found in another group (written by an earlier version or another client) is
shown all the same. Deleting a group trashes every entry under it, tasks
and boards included, so a group holding any of them asks first like any
non-empty group, even when it looks empty in the Vault.

### 2. Navigation

2.1. Desktop: the title bar shows a **space button** next to the vault name,
with the current space's icon and name. It opens the space menu (Vault,
Tasks, Canvas, with their shortcuts); Ctrl+1, Ctrl+2 and Ctrl+3 switch
directly.

2.2. Phone: the first tab of the tab bar is the **space tab**; it shows the
current space's icon and name, with up-and-down chevrons beside the name
that say it opens the space menu, and the other tabs (Generator, Sync,
Settings) are unchanged.
- From another tab, a tap returns to the current space.
- On the space itself, a tap opens the space menu above the tab.
- Holding the tab (about half a second) opens the menu too; sliding the
  finger to a space and lifting it there chooses that space in one gesture.
  Lifting elsewhere leaves the menu open.
- The vault switcher stays on the vault tile at the top of the item list;
  holding the tab no longer opens it (it did before, 0009 §1.8).

2.3. Choosing a space opens its home: the Vault list the user last showed,
the task board, or the board list. The desktop sidebar belongs to the Vault
space; Tasks and Canvas use the full width.

2.4. The vault-wide pages (Generator, Sync, Trash, Conflicts, Settings and
the pages under it) belong to no space. While one is shown over a space:
- desktop: the space button and the page form one breadcrumb ("Tasks ›
  Trash"); the space in it leads straight back to that space's home (a back
  arrow shows on hover), and the space menu opens again once back;
- phone: the tab of that page is on, and a tap on the space tab returns;
- Escape and Back return to the screen before, as on any page.

2.5. Every space menu entry has a visible name; the menu is reachable by
keyboard (Enter or Space on the button, arrow keys, Escape) and by screen
readers, so the hold-and-slide gesture is a shortcut, never the only way.

### 3. Tasks

3.1. **Entry convention.** A task is an entry with type hint `task`:
- `title`: the task;
- `notes`: its details;
- `expires_at`: its due date, stored as 12:00 UTC of the chosen calendar
  date and shown as that date, so it reads the same in every time zone;
- a field named `Status` (kind text, not protected) whose value is `To do`,
  `Doing` or `Done`. The app matches the value ignoring case and surrounding
  spaces and writes exactly these three spellings; a missing field or any
  other value is shown as To do and kept until the user moves the task;
- optionally a field named `Item` (kind text, not protected) holding the
  record ID of a linked Vault entry as 32 lowercase hex digits. A malformed
  value, or one that names no live entry, links to nothing and is kept.

When it changes a task, the app edits only the parts it shows (the icon
only through its colour token, §3.5) and keeps every other field, unknown
keys and conflicts' rules (0003 §2.2)
as they are. The first field named `Status` (or `Item`) counts; later ones
are kept untouched.

3.2. **Board.** The Tasks space shows the tasks as three columns, To do,
Doing and Done. Within a column tasks are ordered by due date (earliest
first, tasks without a date last), then by title, then by record ID. A due
date before today is marked overdue, today's is marked today; Done tasks are
not marked. The space reads at most 2,000 tasks; when there are more it says
that it shows the first 2,000 by that order.

3.3. **Actions.**
- *Add*: one line at the top adds a task with that title to To do.
- *Move*: dragging a card to another column (a long press starts the drag on
  touch screens and never opens the menu), or the card's menu, sets its
  status. A drag near the edge of the columns or of a column's list scrolls
  it, faster nearer the edge; on phones the columns snap again on the drop.
- *Menu*: the card's ⋯ button, or a right-click, opens the card's menu.
- *Done*: a card's check box moves it to Done, and back to To do.
- *Open*: a card opens the task's details: title, details, due date (or
  none), status, the linked item (open it, or unlink it) and delete. Saving
  is explicit; Escape or Back cancels.
- *Delete* moves the task to the trash with Undo (0007 §2).
- *From an item*: an entry's page offers "Add a task", which creates a task
  linked to that entry and opens its details.
- Filters: All, or one colour label (§3.5); a new task gets the colour
  shown.

3.5. **Colour labels.** A task's colour is the entry's colour token (`icon`
`hue:<0–11>`, 0003 §5.5); no colour is "Automatic", shown as no label. The
details form and the card's menu offer "No color" and eight labels (Red,
Orange, Yellow, Green, Teal, Blue, Violet, Pink: hues 0, 1, 2, 4, 6, 8, 9,
11); a task coloured with another hue elsewhere keeps it and shows it. A
labelled card has a bar in its colour on its edge. The filter row lists
All and each colour in use, with counts, and appears once a task has a
colour (owner request, 2026-12-12; the label set is owner-delegated).

3.6. Reminders appear only inside the app: there are no notifications
(owner had no preference, 2026-12-12; nothing about a task reaches the lock
screen).

### 4. Boards

4.1. **Entry convention.** A board is an entry with type hint `board`:
`title` is its name, and a field named `Drawing` (kind multiline, not
protected) holds its scene (§4.2). A board without that field is empty. The
first `Drawing` field counts; other fields, notes and unknown keys are kept.

4.2. **Scene text, version 1.** The scene is UTF-8 text of at most 256 KiB
(the field limit, 0004 §4.1) made of lines ending in LF:
- The first line is exactly `qvboard 1`.
- Every other line is one element; elements are drawn in line order, later
  ones on top. Tokens are separated by one space. Every element line starts
  with `<kind> <id> <stroke> <fill> <width>`:
  - `kind`: one lowercase ASCII letter;
  - `id`: a decimal integer from 1 to 4,294,967,295, unique in the scene;
  - `stroke`: colour 0–7; `fill`: 0 (none) or 1–8 (colour `fill − 1`, as a
    light tint); `width`: 1–3 (thin, medium, bold).
- Coordinates are integers in board units with absolute value at most
  1,000,000. The known kinds and their remaining tokens:

| Kind | Element | Tokens after the common five |
|------|---------|------------------------------|
| `p` | freehand stroke | `x y` then 1–4,095 pairs `dx dy` (each point relative to the previous one) |
| `r` | rectangle | `x y w h` (`w`, `h` ≥ 0) |
| `e` | ellipse in that box | `x y w h` |
| `d` | diamond in that box | `x y w h` |
| `l` | line | `x1 y1 x2 y2` |
| `a` | arrow (head at the second point) | `x1 y1 x2 y2` |
| `t` | text | `x y size` (`size` 1–3), then one space and the text: 1–2,000 bytes with `%` written `%25`, LF `%0A` and CR `%0D` |
| `i` | vault item chip | `x y` and the item's record ID (32 lowercase hex digits) |

- A line whose kind is another lowercase letter, with a valid id, is an
  element from a later app: it is kept verbatim in its place, never drawn
  and never changed.
- A scene holds at most 10,000 elements.

4.3. **Reading.** The scene is parsed with these bounds checked before any
allocation they size. A missing field is an empty scene. Any other text that
does not follow §4.2 (wrong header, malformed line, duplicate id, a limit
exceeded) makes the board **read-only**: it is shown as far as it parsed,
with a notice, and the app never writes it. A first line `qvboard N` with
N > 1 is shown read-only with "made by a newer QuickVault". A board whose
entry has conflicting versions is read-only until the conflict is resolved
by keeping one version (owner, 2026-12-12; 0005 §2.5).

4.4. **Editing.** The backend holds the open board's scene; the page draws
it and sends one operation per change: add an element, replace elements
(move, restyle, edit text), remove elements, clear, undo and redo. Each is
checked against §4.2 and refused whole when it would break a limit; a
refused operation changes nothing. The page shows its own change until the
backend's scene includes it, so nothing flickers. Undo and redo keep the
last 100 changes of the open board in memory only.

4.5. **Saving.** A changed board is saved as an ordinary entry version
(0007 §1 history applies) about 1.5 seconds after the last change, when the
board is left, and on lock when no other vault operation is running. The
scene is serialized from the backend's model in element order, keeping
unknown lines in place. A save that fails keeps the change in memory, shows
the error and retries on the next change or when leaving the board.

4.6. **Tools.** Select (click, drag to move, Delete to remove), freehand
pen, rectangle, ellipse, diamond, line, arrow, text, eraser (click an element
to remove it), and a hand to pan; on touch screens one finger uses the tool
and two fingers pan and pinch to zoom; on desktop the middle button or Space
held pans and Ctrl with the wheel zooms. Colour (8), fill (none or tint) and
width (3) apply to new elements and to the selection. Ctrl+Z undoes, Ctrl+Y
and Ctrl+Shift+Z redo.

4.7. **Item chips.** A chip shows the linked entry's title and colour only,
never a field value, and opens the entry in the Vault space. A chip whose
entry is missing or in the trash says "Missing item".

4.8. **Remembered view.** A board opens at the zoom and position it was
last left at on this device; a board never viewed here opens at 100% at the
origin. The app keeps the last 32 boards' views per vault (64 in all, the
least recently viewed dropped) in its own data directory, sealed under the
vault's `device-view` key like the last group (0009 §1.8): never in the vault
or sync, and a key rotation forgets them. The page reports a view once it
has stayed still for a moment; a view outside the zoom range (10%–800%) or
the position bounds is ignored.

### 5. Bounds and hostile input

5.1. Scene text from sync is authenticated before it is parsed (0004 §3),
and is still parsed under §4.2–4.3's bounds. Page operations are bounded by
the request limit (64 KiB) and by §4.2. A task's `Status`, `Item` and title
are bounded by the entry limits (0004 §4.1).

5.2. Board text and task text are vault content shown in the page like
titles (0008 §4.4): framework and engine copies have best-effort cleanup.
Nothing in a task or board is a protected value; the app never puts a
protected field's value on a board or a card.

## Security Considerations

Tasks and boards are encrypted entries: nothing new leaves the vault, and
LAN sync, archives and snapshots carry them as they carry any item. Their
fields are not protected, so they show without a reveal; the view cache
retains the text fields (`Status`, `Item`) like any unprotected text field,
not the `Drawing` scene. Classifying an entry's space uses only its
decrypted type hint, inside the unlocked session. The scene parser is new
hostile-input surface (a synced scene from a compromised peer that knows the
vault key): §4.3's bounds, the read-only fallback and the tests in plan 0080
cover it. Chips never display linked fields, so a board cannot be used to
show a password on screen.

## Open Questions

1. Manual order of cards within a column (a `Position` field with a
   fractional key) and custom columns.
2. Showing expiring Vault items (cards, documents) among tasks.
3. Hiding a space the user does not use (a device preference).
4. Exporting a board as an image.
5. Remembering each space's last screen across switches, beyond §2.3.
6. Clearing Done tasks: today they stay until deleted. Options: a "Clear
   done" action that moves them to the Trash with Undo, or moving tasks
   Done for some days to the Trash automatically.
7. Naming colour labels (for example Red as "Work"): the names would need a
   vault-wide place to live, which entries alone do not give.

## Changelog

- 2026-12-12: Created (owner request; design owner-delegated; owner decisions
  on board conflicts and search scope; plan 0080).
- 2026-12-12: Open Question 6 (clearing Done tasks), from owner feedback.
- 2026-12-12: Owner feedback: §1.4 tasks and boards leave groups (root
  group, no group filters; group deletion asks when it holds any); §3.5
  colour labels and colour filters replace group filters; §2.4 vault-wide
  pages show as a breadcrumb after the space, which leads back. Open Question 7.
- 2026-12-12: Owner feedback: §2.2 the space tab shows chevrons; §3.3 a
  long press drags (never the menu), drags scroll at edges; §4.8 boards
  remember their view per device.
