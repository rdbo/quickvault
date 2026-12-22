# 0016 — Spaces: Tasks, Boards, Files and Notes

| Status | Created | Depends on |
|--------|---------|------------|
| Accepted | 2026-12-12 | 0003 §5, §6; 0004 §3.3, §4, §7; 0007 §1, §2.1; 0008 §4.4; 0009 §1.8 |

## Summary

The app shows one vault through five *spaces*: **Vault** (the password
manager as before), **Tasks** (a Kanban task tracker), **Canvas**
(whiteboards), **Files** (folders of encrypted files with thumbnails) and
**Notes** (notes with light formatting that save as you type).
Tasks, boards, folders, files and notes are ordinary entries told apart by their
type hint, so the 1.0 formats do not change (0015): each is encrypted,
synced, trashed, versioned and restored like any item, and older apps show
it as an *Other* item.

The owner asked for the three spaces, a Kanban-like tracker and an
Excalidraw-like whiteboard and delegated every design decision (owner,
2026-12-12, plan 0080); the owner decided that a board is one record, so edits
of one board on two devices before a sync are a conflict resolved by keeping
one version, and that search covers the current space only. The owner
asked for the Files space (2026-12-12): folders, files, thumbnails made
once when a file is added and kept small and compressed, and a device
setting that turns thumbnails off; its other decisions are owner-delegated
(plan 0082). The owner asked for the Notes space (2026-12-12: tracking many
notes as Vault items is harder); its design is owner-delegated (plan 0083).

## Specification

### 1. Spaces

1.1. An entry whose lowercased type hint (0003 §5.1) is `task` belongs to the
**Tasks** space, one whose hint is `board` to the **Canvas** space, one
whose hint is `folder` or `file` to the **Files** space, one whose hint is
`memo` to the **Notes** space, and every other entry to the **Vault**
space. Vault items hinted `note` (secure notes, which may hold protected
fields) stay in the Vault. The type hint stays a UI hint: it changes
nothing about encryption, storage or sync (0003 §5.1).

1.2. Vault lists, the item-type counts, group counts, the vault's item
count and Vault search show Vault-space entries only. Tasks, boards,
folders, files and notes appear only in their own spaces, plus the vault-wide pages: Trash,
Conflicts, Recovered (entries whose group is missing, a repair list),
history, snapshots and archives cover every space, and the lock, the
inactivity timer and sync cover the whole vault. The CLI keeps listing
every entry.

1.3. Search covers the current space only (owner, 2026-12-12): the command
bar searches Vault items in the Vault space, task titles in Tasks, board
names in Canvas, folder and file names in Files, and note titles and text
in Notes.

1.4. Tasks, boards, folders, files and notes are not filed in groups (owner,
2026-12-12: looking through groups for tasks is confusing; Files has its
own folders, §6.1). A new one goes into the root group, and the spaces offer no group filter or choice. A task or board
found in another group (written by an earlier version or another client) is
shown all the same. Deleting a group trashes every entry under it, tasks
and boards included, so a group holding any of them asks first like any
non-empty group, even when it looks empty in the Vault.

### 2. Navigation

2.1. Desktop: the title bar shows a **space button** next to the vault name,
with the current space's icon and name. It opens the space menu (Vault,
Tasks, Canvas, Files, Notes, with their shortcuts); Ctrl+1 to Ctrl+5 switch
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
the task board, the board list, the Files folder last shown in this
session (the top level at first), or the note list. The desktop sidebar
belongs to the Vault space; the other spaces use the full width.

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
  value, or one that names no live entry, links to nothing and is kept;
- optionally a field named `Since` (kind text, not protected): when the
  task entered its current column, and a field named `Started` (kind text,
  not protected): when it first entered Doing. Both hold a UTC time in
  whole seconds, exactly `YYYY-MM-DDTHH:MM:SSZ` (years 1970–9999); any
  other value means the time is unknown, and it is kept until §3.4
  replaces it.

When it changes a task, the app edits only the parts it shows (the icon
only through its colour token, §3.5) and keeps every other field, unknown
keys and conflicts' rules (0003 §2.2)
as they are. The first field named `Status` (or `Item`, `Since`,
`Started`) counts; later ones are kept untouched.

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
- *Duplicate*: the card's menu duplicates the task into any of the three
  columns (owner request, 2026-12-13). The copy is a new task at the root
  with the original's title, details, due date, colour, linked item and
  other fields (values copied as they are; a protected field stays
  protected), the chosen status and new times (§3.4: `Since` now,
  `Started` only when the chosen column is Doing; it is created now). It
  takes none of the original's attachments, history or unknown keys. A
  task with conflicting versions is not duplicated until it is resolved. A
  notice confirms the copy; it is deleted like any task, so there is no
  Undo.
- *Open*: a card opens the task's details: title, details, due date (or
  none), status, the linked item (open it, or unlink it) and delete. Saving
  is explicit; Escape or Back cancels.
- *Delete* moves the task to the trash with Undo (0007 §2).
- *Clear done*: the Done column's button moves the Done tasks it shows
  (those the search and colour filter leave in it) to the trash in one
  transaction, with one Undo for all (owner request, 2026-12-12; Open
  Question 6). It asks first, naming how many tasks it moves (owner
  request, 2026-12-15); with none shown it neither asks nor changes
  anything. The tasks moved are those shown when the answer is given.
- *From an item*: an entry's page offers "Add a task", which creates a task
  linked to that entry and opens its details.
- Filters: All, or one colour label (§3.5); a new task gets the colour
  shown.

3.4. **Time** (owner request, 2026-12-13; the design is owner-delegated).
- A task's creation time is its entry's `created_at` (0003 §5).
- The app sets `Since` to the device clock whenever it adds a task or
  changes a task's status: a move, the check box, a details save whose
  status differs from the saved one, a duplicate. When a task enters Doing
  without a well-formed `Started`, it sets `Started` too; moving the task
  on keeps `Started`. Editing anything else changes neither.
- A Done task's completion time is its `Since`; how long it took runs from
  `Started` (or the creation time, when it never started) to completion.
- Cards show, in the device's time zone and refreshed at least once a
  minute: To do and Doing cards how long the task has been in its column,
  as a clock and the time (`<1m`, `5m`, `3h`, `2d`; the full sentence as
  its tooltip and accessible name), Done cards the day it was completed ("Done today", "Done
  Dec 12"). A due date says so ("Due today", "Due Dec 20", "Overdue ·
  Dec 1"), so the two never read alike. An unknown time
  shows nothing; a time after the device's clock (clocks differ between
  devices) counts as now.
- The details of a saved task list its creation, start and completion
  times, how long it took, and how long it has been in its column.
- Tasks saved before these fields existed have none: they show their
  times from their next move, and no time is guessed for them. An app
  without §3.4 that moves a task keeps its `Since` (§3.1), so its age counts
  from the last move made by an app with §3.4 until the next one.
- There is no total of time across several stints in Doing and no log of
  past moves (Open Question 11).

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

5.2. Board, task and note text are vault content shown in the page like
titles (0008 §4.4): framework and engine copies have best-effort cleanup.
Nothing in a task, board or note is a protected value; the app never puts a
protected field's value on a board or a card.

### 6. Files

6.1. **Entry convention.** A *folder* is an entry with type hint `folder`
and a *file* an entry with type hint `file`; `title` is the name shown.
- A file's content is its attachment (0003 §6) other than its thumbnail;
  when it has several, the one with the lowest record ID is shown and the
  others are kept untouched. A file without content is shown as empty.
- A file's thumbnail is the attachment named by its first field `Thumbnail`
  (kind text, not protected): the attachment's record ID as 32 lowercase
  hex digits. A malformed value, or one that names no attachment of that
  entry, means no thumbnail and is kept.
- A folder or file is inside the folder named by its first field `Folder`
  (kind text, not protected), the folder entry's record ID as 32 lowercase
  hex digits, and at the top level without one. A value that names no live
  folder puts it at the top level. Where `Folder` values form a cycle, the
  folder with the lexicographically smallest record ID in it is shown at
  the top level. This display repair, like 0003 §4.1, writes nothing.
- When it changes a folder or file, the app edits only the parts it shows
  (title, `Folder`, `Thumbnail`) and keeps every other field, notes,
  unknown keys and conflicts' rules as they are.

6.2. **Browsing.** The Files space shows one folder at a time, with a
path from the top level ("Files › Photos › 2026") whose parts lead back.
Folders come first, then files, each by name (ignoring case), then record
ID. A folder tile shows its name and how many items it holds; a file tile
shows its thumbnail (§6.4) or an icon for its kind, its name and size. The
kind icon follows the name's extension and is only a hint; what the viewer
shows is decided from the content (0003 §6.4). The space reads at most
2,000 folders and 5,000 files; when there are more it says so. "Find a
file" searches folder and file names in every folder and lists the matches
with the folder each is in.

6.3. **Actions.**
- *New folder*: in the shown folder, with a name.
- *Add*: files chosen in the system file picker, several at once (at most
  100; Windows' dialog chooses one), or dropped onto the window on the
  desktop, which shows where they will go while they are dragged. Each is
  stored as a new file entry in the shown folder, entry and content in one
  transaction, named as the chosen file, under the 0009 §1.8 file rules; one
  that cannot be read is skipped and the others are added. Together over
  256 MiB, they ask first, as attachments do (owner request, 2026-12-12).
- *New text file*: a name (`Untitled.txt` to start; a name without an
  extension gets `.txt`) and up to 32 KiB of UTF-8 text, stored as
  `text/plain`. A file named as text whose content is at most 32 KiB of
  valid UTF-8 can be edited the same way; the edited text replaces the
  content in one transaction, and the entry's history keeps the name
  change (owner request, 2026-12-12).
- *Take a photo, record a video or record audio*: the in-app capture of
  0003 §6.5, saved as a new file in the shown folder (owner request,
  2026-12-12).
- *Open*: a file opens in the viewer (0003 §6.4) with Save a copy; a folder
  opens it. The viewer shows images, PDFs (page by page, owner request
  2026-12-17), audio, video and text. On Android, Save a copy asks where with the system's document
  picker, suggesting the file's name, and then saves there. An archive
  (0003 §6.4; owner request 2026-12-19) opens as a folder in the viewer:
  one archive folder at a time, folders first, then files, by name
  ignoring case, with a path from the archive's name whose parts lead
  back. A file in it opens in the viewer as a file would, with Back to
  the listing; ← and → step between the files of that archive folder;
  Save a copy saves that one file, and each readable file's row in the
  listing has a save button that does the same without opening it (owner
  request, 2026-12-19), where the platform has a save dialog or document
  picker.
- *Add to Files* (owner request, 2026-12-19): from an open archive, its
  folders and files become a new folder named after the archive without
  its archive extension (`photos.tar.gz` → `photos`, `Archive` when
  nothing is left), in the shown Files folder, or at the top level of
  Files when the archive is a Vault item's attachment. Each folder and
  each file is its own transaction, as *Add* stores files: a file that
  cannot be read, is password-protected, uses an unsupported method or is
  over 256 MiB is skipped and the others are added (each file is read
  whole into protected memory before it is stored, since the vault
  cannot read the archive while it stores a file; larger files are saved
  with Save a copy, and the notice names that case); a
  cancel or a failure keeps what was added, and the notice says so. It
  takes at most 5,000 files and 2,000 folders, and over 256 MiB in total
  it asks first, as *Add* does.
- *Rename* and *Move to…* (a chooser of folders; a folder cannot move into
  itself or below itself), from a tile's menu (the ⋯ button, a right-click
  or a long press).
- *Delete*: a file moves to the trash with Undo; a folder moves to the
  trash together with every folder and file below it, in one transaction
  with one deletion operation (0007 §2.1). A folder holding anything asks
  first, naming how many items go with it; Undo restores them all, and so
  does restoring the folder from the Trash later: every entry trashed in
  that operation comes back with it (owner request, 2026-12-12).
- *Make thumbnails*: in a folder's view, makes the missing thumbnails of
  its image and video files (§6.4), one at a time.

6.4. **Thumbnails.** A thumbnail is a small compressed image stored with
the file so that a folder shows quickly (owner, 2026-12-12).
- *Making one.* The device that adds a file makes its thumbnail right after
  storing it, when thumbnails are on (§6.5) and the content, identified
  from its bytes as in 0003 §6.4, is a PNG, JPEG, GIF or WebP image or an
  MP4 or WebM video. The page decodes the content in renderer memory from
  the media scheme's individually authenticated ranges (owner, 2026-12-12:
  every 64 KiB chunk is authenticated with its position, 0004 §3.3, so no
  whole-file hash pass comes first), draws the image or the video's first
  frame at most 320 pixels on its longest side and encodes it as JPEG. An
  image whose decoded size would exceed 256 MiB (RGBA), or whose dimensions
  bounded headers cannot establish, or over 64 MiB, gets none. Failure
  leaves the kind icon and is not retried by itself.
- *Storing it.* The backend accepts it only when its bytes are a JPEG, PNG
  or WebP image of at most 32 KiB whose dimensions, read from its headers,
  are at most 512 pixels each way. It is stored as an attachment named
  `thumbnail.jpg` and named in the `Thumbnail` field in one transaction; an
  older thumbnail is replaced. It syncs, is versioned and removed with its
  file like any attachment.
- *Showing it.* A tile reads the thumbnail whole (it is at most 32 KiB),
  verifies its complete hash and checks it as when storing; anything else
  shows the kind icon. Tiles load their thumbnails as they come into view,
  without a further action: opening the folder is the action (0003 §6.4).
- Plaintext stays in memory: no temporary or cache file, no external app.
  The renderer drops its copies of the content and the thumbnail when the
  thumbnail is made, and when the folder is left, the app locks or the page
  is hidden; framework and decoder copies follow 0008's best-effort limits.

6.5. **Device setting.** Settings offer "Show thumbnails" for Files, on by
default. Off, this device neither reads, decodes nor makes thumbnails, and
tiles show kind icons (owner request, 2026-12-12: for slow devices). The
choice lives in the app's preferences file on this device, never in the
vault.

6.6. **Bounds.** Names are entry titles (0004 §4.1); the content limit is
0003 §6.3's. A page request carrying a thumbnail stays within the request
limit (64 KiB). Thumbnails come from the vault, so a peer that knows the
vault key can send any bytes: they are checked by §6.4's rules before the
webview decodes them, and the webview's decoders remain hostile-input
surface (0003 §6.4).

### 7. Notes

7.1. **Entry convention.** A note is an entry with type hint `memo`:
- `title`: the note's title, which may be empty;
- `notes`: its text: plain UTF-8, or marked text (§7.6) when the note has
  formatting;
- a field named `Format` (kind text, not protected) whose value is
  `Markdown` says that the text is marked. Without it, or with any other
  value, the text is plain and nothing in it is read as formatting. The app
  writes the field when it saves a note with formatting and removes it when
  it saves one without;
- its colour: the entry's colour token, with the labels of §3.5;
- a field named `Pinned` (kind text, not protected) whose value is `Yes`
  pins it. The app matches the value ignoring case and surrounding spaces,
  writes exactly `Yes`, and removes the first `Pinned` field on unpin; any
  other value is shown as not pinned and kept.

When it changes a note, the app edits only the title, text, colour token,
`Pinned` and `Format`, and keeps every other field (a protected one included),
unknown keys and conflicts' rules as they are. The first `Pinned`
and the first `Format` field count; later ones are kept untouched.

7.2. **List.** The Notes space shows the notes as cards: the title, when
there is one, the start of the text (at most 300 bytes, cut at a
character; marked text without its marks, list items with a bullet, number
or box), the colour, a pin mark and the date of the last change; a note
with neither title nor text shows "Untitled note". Pinned notes come first, under "Pinned",
then the others; each part is ordered by last change (newest first), then
title (ignoring case), then record ID. Search matches titles and text
as the card would show it, ignoring case. The space reads at most 2,000 notes (by title order) and
says so when there are more. Reading a note's text decrypts its entry
inside the unlocked session; the text never enters the view cache's
searchable views (0004 §7.3) and only the cards' starts are kept.

7.3. **Actions.**
- *New note* opens an empty note. Nothing is stored until it has a title or
  text; leaving an empty new note stores nothing.
- *Open*: a card opens the note's page: its title and text, a pin toggle,
  the colour labels, delete, and whether it is saved.
- *Saving*: changes are saved as an ordinary entry version (0007 §1
  history applies) about one second after typing stops, when the note is
  left, at once with Ctrl+S, and on lock when no other vault operation is
  running. A save that fails keeps the change, says so and is tried again
  on the next change or when the note is left. While a save runs, typing
  goes on.
- A shown note that has no unsaved change follows changes from elsewhere
  (sync); one with unsaved changes is saved over them, and the version it
  replaces stays in the note's history.
- *Format*: bold, italic, strikethrough, two larger text sizes, and
  bulleted, numbered and check lists, from a toolbar over the text, with
  Ctrl+B, Ctrl+I and Ctrl+Shift+X, or by starting a line with `# `, `## `,
  `- `, `1. ` or `[] `. A click on an item's box, or Ctrl+Enter, checks it.
  Undo and redo cover typing and formatting while the note is open. Copy
  puts plain text only on the clipboard; pasted back while the same page is
  open, it keeps its formatting.
- *Pin* or *Unpin*, a *colour*, and *Delete* (to the trash, with Undo), also
  from a card's menu (the ⋯ button, a right-click or a long press).

7.4. **Read-only notes.** A note whose entry has conflicting versions opens
read-only until the conflict is resolved by keeping one version (0005
§2.5), and one whose text is over 32 KiB opens read-only ("too long to
edit here"); both say why. Neither is ever saved from the Notes space.

7.5. **Bounds.** A title is at most 1 KiB and a text at most 32 KiB, the
page's input limits (for the text, in the marked form of §7.6, in which a
plain text's literal `*`, `~` and `\` take one more byte); longer ones from elsewhere are shown, never cut by a
save (§7.4). A note is bounded otherwise by the entry limits (0004 §4.1).

7.6. **Marked text.** A small part of Markdown, line by line:
- `# ` starts a heading and `## ` a subheading; `- ` a bulleted item;
  digits (at most nine) and `. ` a numbered item; `- [ ] ` and `- [x] ` an
  open and a checked item. Any other line is text. Items do not nest, and
  numbers are shown and written counting from 1.
- Within a line, `**` turns bold on or off, `*` italic and `~~`
  strikethrough; each ends with its line. Headings carry no bold.
- `\` before an ASCII punctuation character makes it literal.
Reading never fails: whatever is not a mark is text. The page builds the
formatted view from elements and text nodes, never from markup (0008 §4.2).
Links, images and HTML are not formatting; they show as typed. Versions
before 2.3 show and edit marked text as it is stored.

## Security Considerations

Tasks and boards are encrypted entries: nothing new leaves the vault, and
LAN sync, archives and snapshots carry them as they carry any item. Their
fields are not protected, so they show without a reveal; the view cache
retains the text fields (`Status`, `Item`) like any unprotected text field,
not the `Drawing` scene. Task times (`Since`, `Started`) are unprotected
text fields too: they tell anyone who can read the vault when its owner
worked on a task, as entry timestamps already do. A duplicate copies a
task's field values from one protected container into another (0008). Classifying an entry's space uses only its
decrypted type hint, inside the unlocked session. Files keeps file content
as attachments under 0003 §6; what is new is that thumbnails are decoded
without a per-file action and that a thumbnail is made from authenticated
ranges before the whole file's hash is checked (§6.4). Thumbnails are
bounded and checked before decoding, can be turned off per device, and
reveal nothing beyond what the vault already holds. The scene parser is new
hostile-input surface (a synced scene from a compromised peer that knows the
vault key): §4.3's bounds, the read-only fallback and the tests in plan 0080
cover it. Chips never display linked fields, so a board cannot be used to
show a password on screen. Notes are encrypted entries too; their text is
decrypted for the note list and its search only while the vault is
unlocked, and it is not kept in the searchable view cache (§7.2).

## Open Questions

1. Manual order of cards within a column (a `Position` field with a
   fractional key) and custom columns.
2. Showing expiring Vault items (cards, documents) among tasks.
3. Hiding a space the user does not use (a device preference).
4. Exporting a board as an image.
5. Remembering each space's last screen across switches, beyond §2.3.
6. Clearing Done tasks automatically after some days (the button is §3.3,
   owner request 2026-12-12).
7. Naming colour labels (for example Red as "Work"): the names would need a
   vault-wide place to live, which entries alone do not give.
8. Files: PDF thumbnails (PDFs open in the viewer since plan 0086, 0003
   §6.4, but thumbnails stay images and videos, §6.4).
9. Notes: moving a Vault secure note (`note`) into Notes, and back. The
   Notes page shows only the title and text, so a protected field would be
   out of sight; a recommendation is to offer the move only for secure
   notes without protected fields.
10. Notes: sorting the list by title; nested lists and links in the text
    (formatting itself is §7.6, plan 0090).
11. Tasks: the total time spent in Doing across several stints, and a log
    of a task's past moves (each move would grow the entry, which syncs
    and versions whole).
12. PDFs: opening password-protected PDFs (a password prompt, and keeping
    that password in protected memory), and text selection, copying and
    links inside the viewer (Find is 0003 §6.4, plan 0087).
13. PDFs: rendering in a separate, sandboxed process that holds no vault
    key (a re-executed helper with resource limits on Linux, an isolated
    service on Android), so a renderer bug cannot reach the unlocked
    session and a hostile PDF cannot exhaust the app's memory (0003 §6.4
    limits). Recommendation: do it before the next outside audit. The
    same applies to archive decompression (0003 §6.4, plan 0089).
14. Archives: 7z (with password-protected 7z), the next format to open
    (owner-approved order, 2026-12-19).
15. Exporting a folder as an archive, with or without a password (owner
    idea, 2026-12-19): ZIP and `.tar.gz` without one; with one, 7z with
    encrypted names is recommended over ZIP's AES method (names stay
    visible, weak password stretching), and ZIP's legacy encryption is
    never offered.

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
- 2026-12-12: The Files space (owner request; design owner-delegated; plan
  0082): §1 and §2 name four spaces, new §6 (folders, files, thumbnails,
  the device setting), Open Questions 8–10.
- 2026-12-12: Owner feedback on Files: §6.3 adds several files at once and
  by dropping them, new and edited text files, capture into a folder, a
  folder restored from the Trash with its contents, and Android's Save a
  copy through the document picker. Open Questions 8 and 9 resolved; PDF
  previews stay open (now 8).
- 2026-12-12: The Notes space (owner request; design owner-delegated; plan
  0083): §1 and §2 name five spaces (Ctrl+5), §5.2 covers note text, new §7
  (notes hinted `memo`, cards, autosave, read-only notes, bounds), Open
  Questions 9–10.
- 2026-12-12: Owner feedback: §3.3 *Clear done* moves the shown Done tasks
  to the trash with one Undo; Open Question 6 keeps only automatic
  clearing.
- 2026-12-13: Owner request (design owner-delegated; plan 0084): §3.1
  `Since` and `Started` fields, §3.3 *Duplicate* into any column, new §3.4
  task times on cards and in the details, Security Considerations, Open
  Question 11.
- 2026-12-14: §3.4 states how tasks from before the time fields, and moves
  by apps without §3.4, show their times.
- 2026-12-14: Owner feedback: §3.4 card times and due dates are worded
  ("Done today", "Due today"); the time in a column is a clock and the
  time ("3h").
- 2026-12-15: Owner request: §3.3 *Clear done* asks first, naming how
  many Done tasks it moves to the trash.
- 2026-12-17: §6.3 *Open* shows PDFs (owner request, design delegated; 0003
  §6.4, plan 0086). Open Question 8 now covers PDF thumbnails; new Open
  Questions 12 (protected PDFs, search, links) and 13 (renderer process
  isolation).
- 2026-12-17: Open Question 12 no longer covers search: PDFs have Find
  (0003 §6.4, plan 0087).
- 2026-12-19: §6.3 *Open* shows archives as folders and a new *Add to
  Files* action (owner request, design delegated; 0003 §6.4, plan 0089).
  Open Question 13 covers archive decompression; new Open Questions 14
  (7z) and 15 (exporting a folder as an archive).
- 2026-12-19 (later): §6.3 archive rows save a file to disk directly
  (owner request); *Add to Files* takes files up to 256 MiB, each read
  into protected memory first (fixes a freeze on archives over 64 KiB,
  plan 0089).
- 2026-12-22: Notes have light formatting (owner request, design delegated;
  plan 0090): §7.1 the `Format` field, §7.2 cards and search without marks,
  §7.3 *Format*, §7.5, new §7.6 (marked text). Open Question 10 keeps
  sorting, nested lists and links.
