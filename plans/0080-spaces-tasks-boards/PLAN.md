# Plan 0080 — Spaces: Kanban tasks and whiteboards

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented | 2026-12-12 | 2026-12-12 (owner: "Do whatever you think is best… Do as much of this as you can without having my input or my testing"; design owner-delegated) | 0016; 0003 §5.1; 0004 §7.1; 0009 §1.8 |

## Intent

The owner wants QuickVault to grow beyond passwords: a Kanban-like task
tracker, an Excalidraw-like whiteboard, and the UI/UX refinements that make
the app work as three *spaces* (Vault, Tasks, Canvas) on desktop and phone.
The owner explored the idea in a clickable prototype, chose "spaces"
(option B), asked for the phone's first tab to become a "space" button
(tap again or hold to switch), accepted whole-record board conflicts, chose
current-space search, and left everything else to this plan while away.

## Scope

**In scope:**
- Spec 0016 and its amendments (done in step 1).
- Core: a text-free space class per entry; Vault scopes, counts and the
  overview exclude tasks and boards; `task`/`board` type buckets.
- App backend: spaces navigation, the Tasks space (Kanban read, add, move,
  done, details form, delete, link from an entry), the Canvas space (board
  list, board editor state, bounded scene model, operations, undo/redo,
  debounced saving, external-change handling).
- Page: the space button (desktop title bar) and space tab (phone, with
  tap / hold / hold-and-slide), the Kanban page, the board list and the
  whiteboard editor (SVG), CSS for both layouts.
- Tests: core paging/counts, task conventions, scene parser/serializer and
  operations (including hostile input), workspace flows.

**Out of scope (0016 Open Questions or later):**
- Manual card order, custom columns, reminders/notifications, hiding
  spaces, board export, Vault-care listing of expiring items.
- CLI changes: `qv` keeps listing every entry (spaces are an app concept).
- Real-window (Xvfb) validation tours for the new pages and Android device
  runs: the owner tests when back.
- Item chips are implemented last (step 11) and only if everything before
  it is green; the scene format reserves kind `i` either way.

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| Spaces, classification, scoping | 0016 §1 | Accepted (owner-delegated) | new |
| Space button / tab, menu, shortcuts | 0016 §2, 0009 §1.8 | Accepted / Draft section amended with owner request | amended in step 1 |
| Task convention, Kanban, actions | 0016 §3 | Accepted | new |
| Board convention, scene v1, editing, saving | 0016 §4 | Accepted | new |
| Bounds, hostile input | 0016 §5, 0004 §4.1 | Accepted | |
| Type hint shown in its space | 0003 §5.1 | Accepted | amended |
| Text-free space class in the structural index | 0004 §7.1 | Accepted | amended |
| Entry history for board saves | 0007 §1 | Accepted | unchanged |
| Framework copies of board/task text | 0008 §4.4 | Draft (approved sections) | unchanged |

**Spec changes required:** 0016 (new), 0003 §5.1, 0004 §7.1, 0009 §1.8,
`specs/README.md` — step 1 (done before any code).

## Decisions needed

None open. Owner decisions (2026-12-12): spaces (prototype option B); the
phone's first tab becomes a space button with tap-again and hold; board
conflicts are whole-record (keep one version); search covers the current
space only; reminders: "I dont really care". Everything else is
owner-delegated and recorded here:

1. **Storage** — tasks/boards are entries with type hints `task`/`board` and
   named fields (no new record kind, no 0015 change). Due date reuses
   `expires_at` so the Kanban reads everything from `EntrySummary` (title,
   unprotected text fields, `expires_at`) without decrypting full entries.
2. **Scene format** — line-based text (0016 §4.2) in one multiline field,
   parsed with a hand-written bounded parser (no new dependency); unknown
   kinds kept verbatim; malformed or newer scenes read-only, never written.
3. **Board editing model** — the backend holds the scene (the page holds no
   vault state, ARCHITECTURE §3); the page sends small operations and shows
   pending ones until the frame acknowledges them (`ops` counter), so there
   is no flicker. Operations bypass the worker's busy check: they touch only
   workspace memory.
4. **Saving** — debounced 1.5 s after the last change from the controller's
   pump, on leaving the board and on lock (synchronously, when no worker
   runs). External change while dirty (LAN sync wrote a newer version): our
   scene is saved as a new board "<name> (this device)" in the same group,
   the open board reloads, and a notice says so. No data is lost.
5. **Reminders** — in-app only (overdue/today marks), no notifications.
6. **Kanban drag** — pointer-event dragging (WebKitGTK and Android webviews
   handle HTML5 drag-and-drop unevenly); touch starts a drag after a 400 ms
   hold so scrolling still works; each card also has a menu.
7. **Desktop sidebar** — Vault space only; Tasks and Canvas use the full
   width (the board needs it).
8. **Vault switcher on phones** — stays on the vault tile; holding the first
   tab opens the space menu (amends 0009 §1.8).

## Design

**Components touched:**
- `qv-core` (trusted Rust, inside the unlocked session): `index.rs`
  (`EntryMeta.space`, counts), `paging.rs` (buckets, scopes), `views.rs`
  (overview), `lib.rs` (exports). No storage, crypto or model change.
- `qv-app` backend: new `spaces.rs`, `tasks.rs`, `board.rs` (pure scene
  model), `boards.rs` (board editor state, saving); `workspace.rs` (screens,
  actions, fields, state), `ops.rs` (action arms), `page_read.rs`
  (`Spec::Tasks`, `Spec::Boards`), `controller.rs` (pump, lock flush),
  `bridge/*` (conversions, frames).
- `qv-ui-api` (page/backend protocol): new frame and action types.
- `qv-ui` (page, renderer only): `shell.rs`, `lib.rs` (title bar, keys), new
  `tasks.rs`, `board.rs`; `qv-app/assets/app.css`.

**Interfaces:**

```rust
// qv-core
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Space { Vault, Tasks, Canvas }
/// 0016 §1.1: `task` → Tasks, `board` → Canvas, anything else → Vault.
pub fn space_of(lowercased_type_hint: &str) -> Space;
pub const TYPE_BUCKETS: [&str; 7] =
    ["login", "note", "card", "wifi", "other", "task", "board"];
// Overview gains `tasks` and `boards`; `entries` counts Vault entries only.
// group_counts and recovered_count count Vault entries only.
// Paging: Types, Children, GroupItems, Search and Items{kind: false} (also
// recovered) keep Vault entries only; Items{kind: true} matches the bucket
// name, so kind "task"/"board" lists that space.

// qv-app tasks.rs
pub(crate) enum TaskStatus { Todo, Doing, Done }      // parse / label
pub(crate) const STATUS: &str = "Status"; pub(crate) const ITEM: &str = "Item";
pub(crate) const MAX_TASKS: usize = 2000;
pub(crate) struct TaskRow { handle: EntryHandle, title: Z, status: TaskStatus,
    due: Option<String /* YYYY-MM-DD */>, link: Option<(EntryHandle, Z, Option<u8>)>,
    colour: Option<u8>, conflict: bool }
pub(crate) fn due_at(date: &str) -> Option<Timestamp>; // 12:00 UTC, strict YYYY-MM-DD, 1970..=9999
pub(crate) fn due_date(ts: Timestamp) -> String;
pub(crate) fn set_status(e: &mut Entry, s: TaskStatus) -> Result<(), CoreError>;
pub(crate) fn set_link(e: &mut Entry, id_hex: Option<&str>) -> Result<(), CoreError>;
pub(crate) fn order(rows: &mut [TaskRow]);            // due, title, id

// qv-app board.rs (pure; unit- and hostile-input-tested)
pub(crate) const MAX_SCENE: usize = 256 * 1024;  MAX_ELEMENTS 10_000;
pub(crate) const MAX_POINTS: usize = 4096; MAX_TEXT: usize = 2000; MAX_COORD: i32 = 1_000_000;
pub(crate) enum Kind { Pen, Rect, Ellipse, Diamond, Line, Arrow, Text, Item }
pub(crate) struct Element { id: u32, kind: Kind, stroke: u8, fill: u8, width: u8,
    x: i32, y: i32, w: i32, h: i32, points: Vec<(i32, i32)>, size: u8,
    text: Zeroizing<String>, link: Option<[u8; 16]> }
pub(crate) enum Line { Known(Element), Unknown { id: u32, raw: Zeroizing<String> } }
pub(crate) struct Scene { lines: Vec<Line>, bytes: usize }
pub(crate) enum Parsed { Ok(Scene), ReadOnly { partial: Scene, newer: bool } }
pub(crate) fn parse(text: &str) -> Parsed;
pub(crate) fn serialize(s: &Scene) -> Zeroizing<String>;
pub(crate) enum Op { Add(Element), Replace(Element), Move(Vec<u32>, i32, i32),
    Style(Vec<u32>, u8, u8, u8), Remove(Vec<u32>), Clear, Undo, Redo }
pub(crate) struct Editor { scene: Scene, undo: Vec<Change>, redo: Vec<Change> }
impl Editor { fn apply(&mut self, op: Op) -> Result<(), SceneError>; }

// qv-ui-api (page protocol)
pub enum Space { Vault, Tasks, Canvas }
Act::Space(Space)
Screen::{Tasks, Boards, Board(Ref)}
WsAct::{TaskAdd, TaskMove(Ref, TaskStatus), TaskToggle(Ref), TaskOpen(Ref),
    TaskSetStatus(TaskStatus), TaskUnlink, TaskSave, TaskFilter(Option<Ref>),
    TaskForEntry(Ref), BoardNew, BoardOpen(Ref), BoardRename, Board(BoardOp)}
WsField::{TaskNew, TaskTitle, TaskNotes, TaskDue, BoardName}
PageBody::{Tasks(Box<Tasks>), Boards(Boards), Board(Box<Board>)}
Shell.space: Space
```

**Data and control flow:**
- Kanban read: `Spec::Tasks { group }` loads `items_page(kind "task")` page
  by page (fresh cursors) up to `MAX_TASKS`, maps summaries to `TaskRow`s
  (status from the first `Status` field, link from the first `Item`, due
  from `expires_at`), resolves linked titles with `find_id`/`entry`, sorts;
  not windowed. Reads re-run on vault revision like every list.
- Task writes: each action runs one worker op: `edit_entry` → change only
  the shown part → `save_entry` (one transaction, 0004 §5). New tasks use
  `new_entry(group, "task", title)` plus the `Status` field. Delete reuses
  `WsAction::Delete` (trash with Undo).
- Board open: `session.entry(handle)` (single head required, else
  read-only) → first `Drawing` field → `board::parse`. Ops mutate the
  editor in `with_ws` without the worker; each op increments `ops` (also
  when refused). The pump saves when dirty for ≥1.5 s and no op runs:
  re-read the entry; if its `Drawing` text differs from the last loaded or
  saved text, save our scene as a copy, reload, notice; else `edit_entry` →
  replace the first `Drawing` value (or add the field) → `save_entry`. While
  clean, a new vault revision reloads the scene. Leaving the board moves a
  dirty editor to `board_closing`, saved by the pump. `Controller::lock`
  saves a dirty board synchronously when no worker runs, then invalidates.
- Space switching: `Act::Space` → controller `go()`es to the space's home
  (Vault: `ws.vault_home`, the last list screen; Tasks: `Screen::Tasks`;
  Canvas: `Screen::Boards`).

**Secrets and hostile input:**
- No protected values are involved. Board and task text cross to the page
  as `Z` (zeroizing) like titles; element text arrives from the page inside
  an op (`Z`, ≤ 2,000 bytes) rather than per keystroke: it is unprotected
  vault content (0016 §5.2).
- `board::parse` checks every count and length before allocating from it
  (lines ≤ 10,001, points per element ≤ 4,096, text ≤ 2,000 bytes, total
  ≤ 256 KiB), uses checked arithmetic for deltas, rejects duplicate ids and
  out-of-range values, never panics (no `unwrap`/`expect`/indexing on
  untrusted data), and fails to read-only. Page ops are bounded by the
  64 KiB request limit and re-validated by the same checks.
- `Item` field values and chip links are parsed as exactly 32 lowercase hex
  digits; chips display only title and colour.

**Errors:** fixed `AppError` messages; refused board ops show "That change
would make the board too large." or similar fixed text; read-only boards
show a fixed notice. Nothing echoes vault text into errors or logs.

**Dependencies:** None.

## Steps

### Step 1 — Spec 0016 and amendments

- [x] **Do:** write `specs/0016-spaces-tasks-boards.md`; amend 0003 §5.1,
  0004 §7.1, 0009 §1.8 with Changelog lines; add the index row and note in
  `specs/README.md`.
- **Files:** `specs/0016-spaces-tasks-boards.md`, `specs/0003-data-model.md`,
  `specs/0004-local-storage.md`, `specs/0009-clients-and-platforms.md`,
  `specs/README.md`.
- **Done when:** the four specs cite each other and the index lists 0016.
- **Verify:** `sh scripts/check-spdx.sh` (unaffected; docs only).

### Step 2 — Core space class

- [x] **Do:** add `Space`, `space_of`; extend `TYPE_BUCKETS`/`type_bucket`;
  `EntryMeta.space` from `Data::of`; Vault-only `group_counts`,
  `recovered_count`, overview `entries` plus `tasks`/`boards`; Vault-only
  scopes in `paging::key` as listed above; export from `lib.rs`.
- **Files:** `crates/qv-core/src/{index.rs,paging.rs,views.rs,lib.rs}`,
  `crates/qv-core/src/paging_tests.rs`.
- **Done when:** tests show tasks/boards absent from Children, GroupItems,
  Items (all, kind other, recovered), Search, Types and counts, and present
  in `items_page(kind "task"/"board")`; overview counts split.
- **Verify:** `cargo test --locked -p qv-core paging`, `cargo test --locked -p qv-core`.

### Step 3 — Task conventions and Kanban read

- [x] **Do:** `tasks.rs` (status, due, link, order, row mapping, unit
  tests); `Spec::Tasks { group }` / `Rows::Tasks`; `Screen::Tasks`,
  `Screen::TaskEdit`; `ws.task_filter`, `ws.task_form`, `ws.vault_home`.
- **Files:** `crates/qv-app/src/{tasks.rs,page_read.rs,workspace.rs,lib.rs}`.
- **Done when:** unit tests cover parsing (case, spaces, unknown → To do),
  due dates (valid, invalid, bounds, round trip), ordering and the read.
- **Verify:** `cargo test --locked -p qv-app tasks`.

### Step 4 — Task actions

- [x] **Do:** `WsAction::{TaskAdd, TaskMove, TaskToggle, TaskOpen,
  TaskSetStatus, TaskUnlink, TaskSave, TaskFilter, TaskForEntry}` and
  `WsField::{TaskNew, TaskTitle, TaskNotes, TaskDue}` with bounds; arms in
  `ops.rs`; `apply_input` for the task fields.
- **Files:** `crates/qv-app/src/{workspace.rs,ops.rs,tasks.rs}`,
  `crates/qv-app/src/tasks_tests.rs`.
- **Done when:** workspace tests add, move, toggle, edit (title, notes, due,
  status), unlink, filter, link from an entry and delete with Undo; other
  fields and unknown values survive every edit; tasks never appear in the
  Vault list.
- **Verify:** `cargo test --locked -p qv-app --features desktop tasks`.

### Step 5 — Spaces navigation backend and protocol

- [x] **Do:** `spaces.rs` (screen → space, homes); `Act::Space`; api
  `Space`, `Screen::{Tasks, Boards, Board}`, task `WsAct`/`WsField`,
  `PageBody::Tasks`, `Shell.space`; conversions in `bridge/{convert,
  dispatch}.rs`; Tasks frame in `bridge/frame/pages.rs`; `Ctrl+1/2/3`.
- **Files:** `crates/qv-ui-api/src/{act.rs,frame.rs}`,
  `crates/qv-app/src/{spaces.rs,workspace.rs,controller.rs}`,
  `crates/qv-app/src/bridge/{convert.rs,dispatch.rs}`,
  `crates/qv-app/src/bridge/frame/{shell.rs,pages.rs,mod.rs}`.
- **Done when:** decode tests accept the new acts and refuse malformed ones;
  frames for Tasks build; switching spaces lands on each home.
- **Verify:** `cargo test --locked -p qv-ui-api`, `cargo test --locked -p qv-app --features desktop spaces`.

### Step 6 — Page: space button, space tab, Kanban

- [x] **Do:** desktop space button + menu; phone space tab (tap, tap-again,
  400 ms hold, hold-and-slide, keyboard); hide the sidebar outside Vault;
  `tasks.rs` page (quick add, columns, cards, check box, drag, card menu,
  details sheet, group chips); CSS for desktop and phone (one DOM).
- **Files:** `crates/qv-ui/src/{lib.rs,shell.rs,tasks.rs}`,
  `crates/qv-app/assets/app.css`.
- **Done when:** the page builds for wasm32 with Clippy clean; `build.sh`
  produces the bundle.
- **Verify:** `cargo clippy --locked -p qv-ui --target wasm32-unknown-unknown -- -D warnings`; `sh crates/qv-ui/build.sh`.

### Step 7 — Scene model

- [x] **Do:** `board.rs`: parse, serialize, ops, undo/redo (100 changes,
  ≤ 8 MiB of retained elements), byte accounting.
- **Files:** `crates/qv-app/src/board.rs`.
- **Done when:** round trips are exact; unknown kinds are kept in place;
  every limit and malformation is rejected (header, version, ids,
  duplicates, counts, coordinates, overflowing deltas, bad escapes, CR,
  trailing spaces, empty lines, oversize); refused ops change nothing;
  undo/redo restore exact scenes.
- **Verify:** `cargo test --locked -p qv-app board::`.

### Step 8 — Board backend

- [x] **Do:** `Spec::Boards`/`Rows::Boards`; `Screen::{Boards, Board}`;
  `boards.rs` editor state (`ws.board`, `ws.board_closing`), open, ops,
  pump saving, external-change copy, lock flush; actions `BoardNew`,
  `BoardOpen`, `BoardRename`, `Board(op)`; `WsField::BoardName`.
- **Files:** `crates/qv-app/src/{boards.rs,workspace.rs,ops.rs,controller.rs,page_read.rs}`,
  `crates/qv-app/src/boards_tests.rs`.
- **Done when:** tests: new board, draw ops, debounced save writes one
  version, reopen shows the scene, leaving saves, lock saves, read-only for
  malformed/newer/conflicted scenes (nothing written), external change while
  dirty saves a copy, ops during a running worker are applied.
- **Verify:** `cargo test --locked -p qv-app --features desktop boards`.

### Step 9 — Board protocol and frames

- [x] **Do:** api `BoardElement`, `BoardOp`, `Boards`, `Board`; conversions
  with bounds; frames.
- **Files:** `crates/qv-ui-api/src/{act.rs,frame.rs}`,
  `crates/qv-app/src/bridge/{convert.rs,dispatch.rs,frame/pages.rs}`.
- **Done when:** decode tests for ops (sizes, kinds, refusal); frame built.
- **Verify:** `cargo test --locked -p qv-ui-api`, `cargo test --locked -p qv-app --features desktop`.

### Step 10 — Page: board list and whiteboard

- [x] **Do:** `board.rs` page: board grid (new, open, rename via sheet),
  editor (SVG layer, tools per 0016 §4.6, colours, fill, width, pending ops
  until acknowledged, pan/zoom incl. two-finger pinch, text overlay,
  undo/redo, keys, read-only state); CSS.
- **Files:** `crates/qv-ui/src/{board.rs,pages.rs,lib.rs}`,
  `crates/qv-app/assets/app.css`.
- **Done when:** wasm32 Clippy clean; bundle builds.
- **Verify:** as step 6.

### Step 11 — Item chips (only if steps 2–10 are green)

- [x] **Do:** "Item" tool opening a picker over Vault entries (search page in
  the overlay lane); chip rendering with title/colour; open in Vault.
- **Files:** `crates/qv-app/src/{boards.rs,…}`, `crates/qv-ui/src/board.rs`.
- **Done when:** a chip can be placed, survives save/reopen, shows "Missing
  item" for a trashed entry.
- **Verify:** as steps 8–10.

### Step 12 — Documentation and final gates

- [x] **Do:** `ARCHITECTURE.md` §3 (qv-app spaces, scene model), `CHANGELOG.md`,
  `plans/README.md` row, execution log; run all gates.
- **Files:** as named.
- **Done when:** gates pass on the final tree (or failures are logged).
- **Verify:** see Test plan.

## Test plan

- Final verification: all `AGENTS.md` gates (`sh scripts/check-spdx.sh`,
  `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`,
  `cargo test --locked`), plus the app job's checks: page Clippy (wasm32),
  `sh crates/qv-ui/build.sh`, `cargo clippy --locked -p qv-app --all-targets
  --features validation -- -D warnings`, `cargo test --locked -p qv-app
  --features validation` (real-window tests with `RUST_TEST_THREADS=1`), and
  `sh scripts/check-matrix.sh`. Heavy runs under `nice -n 19 ionice -c3`,
  `-j 2`.
- Unit and property tests: scene round trips over generated scenes; task
  status/due parsing.
- Rejection, malformed-input and crash-path tests: every 0016 §4.2/§4.3
  rejection; oversize ops; refused op leaves scene unchanged; save failure
  keeps the change; lock during a dirty board.
- Vectors: a fixed scene text and its parsed elements (golden in test code).
- 0012 §1 matrix rows addressed: none new (hostile-input tests are named
  for 0016 §5; no matrix row covers app-side scene text).

## Risks and stop conditions

- A change to a registered 0015 value, key or layout: stop (none planned).
- If excluding tasks/boards from Vault scopes breaks an existing paging
  invariant or a frozen golden test, stop and record it rather than
  weakening the test.
- WebKitGTK pointer/SVG limits found while building the board: record in
  `crates/qv-app/WEBKIT.md`; no engine workarounds (owner rule).
- Owner testing is pending throughout: real-window tours, Android device and
  Windows were not run for the new pages unless the log says so.

## Documentation

- [x] Specs — 0016 new; 0003 §5.1, 0004 §7.1, 0009 §1.8 amended; index.
- [x] `CHANGELOG.md` — Unreleased entry.
- [x] `ARCHITECTURE.md` — §3 qv-app: spaces, Kanban read, board editor state
  and scene model; §6 no change.
- [x] `AGENTS.md` — no change.
- [x] `plans/README.md` — index row.
- [x] `crates/qv-app/WEBKIT.md` W17; `crates/qv-app/README.md` shortcuts
  and module map.

## Revisions

- 2026-12-12: Owner feedback after first use: each drawing tool shows its
  own cursor (SVG files in `crates/qv-app/assets/cursors`, copied by
  `build.sh`; served from the app's origin, so the CSP is unchanged), and
  pen strokes are smoothed (coalesced pointer events where the engine has
  them, easing toward the pointer, a finer simplification) and drawn as a
  filled, tapered outline. Rendering only: the scene format is unchanged.
  Clearing Done tasks became 0016 Open Question 6.
- 2026-12-12: Owner feedback, second round (spec 0016 amended): tasks and
  boards leave groups (§1.4: root group, no group filter; a group holding
  any asks before deletion); colour labels replace group filters (§3.5:
  the entry's colour token, eight offered hues, filter chips for colours in
  use, a bar on labelled cards); every whiteboard tool has its own cursor
  (select, move, hand, grabbing, text added); vault-wide pages show beside
  the space button, which leads back (§2.4, "Tasks › Trash"). The label
  set and the navigation design are owner-delegated. Named labels became
  Open Question 7.
- 2026-12-12: Owner feedback, third round (phone testing; 0016 §2.2, §3.3,
  §4.8, 0009 §1.8, 0002 §3.3 wording amended): the space tab shows
  up-and-down chevrons; a touch long press on a task drags it and never
  opens the menu (⋯ and right-click do); a drag near an edge of the columns
  or a column's list scrolls it each frame, columns snap again on the drop,
  and a drop in the board's margin goes to the nearest column; on phones
  the task and board search takes its own row; a board opens at the view
  it was last left at on this device. The view is kept in a new app-local
  `board-views` file of `device-view`-sealed notes (no new key, label or
  AAD; outside the 1.0 format registry, 0015), at most 32 boards per vault
  and 64 lines. Design owner-delegated.

## Execution log

- 2026-12-12: Plan written and approved under the owner's explicit
  instruction (see table). Step 1 done.
- 2026-12-12: Step 2 done. `Space`/`space_of`, `task`/`board` buckets,
  `EntryMeta.space`, Vault-only scopes and group counts, overview
  `tasks`/`boards`. Deviation: Recovered stays a repair list over every
  space and `Overview.entries` keeps counting every entry, so the CLI's
  output does not change; the app subtracts tasks/boards for "All items".
  0016 §1.2 amended to say so. Added `Session::linked_entries` (bounded by
  `MAX_LINKS`, index lookups) because `find_id` scans every record and
  2,000 card links would be quadratic. `cargo test --locked -p qv-core`:
  163 passed, 1 ignored (new `tasks_and_boards_stay_out_of_vault_scopes_and_counts`).
- 2026-12-12: Steps 3–4 done: `tasks.rs` (convention, due dates, ordering,
  load), `task_ops.rs` (actions; task actions refuse non-task entries),
  `Spec::Tasks`; a card deleted on the board stays on the board. Flow test
  `tasks_are_added_moved_edited_linked_filtered_and_deleted` plus unit tests
  pass (`cargo test --locked -p qv-app --features desktop task`).
- 2026-12-12: Step 5 done: `spaces.rs` (`of` is `None` for vault-wide
  pages; the frame keeps the last space in `UiState` so the space tab shows
  where the user came from), `Act::Space`, api `Space`, `TaskStatus`,
  task acts/fields, `PageBody::Tasks`, `Shell.space`/`editing`; Ctrl+S
  saves a task; Vault shortcuts are left to the page in other spaces;
  `Screen::Kind` refuses task/board kinds from the page.
- 2026-12-12: Steps 6–11 done: page space button/tab/menu, Kanban (drag,
  optimistic moves, details sheet), scene model (`board.rs`, 6 tests incl.
  hostile input), board backend (`boards.rs`, flow test: debounce, save on
  leave/lock, read-only, external change → copy), protocol + frames, the
  SVG whiteboard (tools, pan/zoom/pinch, select/move, text, undo/redo,
  eraser) and item chips with a picker. Entry pages list open linked tasks.
  Checked by hand in the real desktop app under Xvfb (scratch home only).
  Passing so far: `cargo test -p qv-core` (all), `-p qv-app --features
  desktop` task/board tests, `-p qv-ui-api`, qv-ui wasm32 Clippy, build.sh.
  NOT YET RUN on the final tree: step 12 — full gates (spdx, fmt, workspace
  clippy/test, `--features validation` clippy/test, check-matrix), CHANGELOG
  and ARCHITECTURE §3 updates. Android flows.js now uses `#tab-space`
  (instrumentation not run). Fresh-context review pending.
- 2026-12-12: Step 12 done. Found in review and fixed: switching vaults
  dropped a board's unsaved changes (the switch now saves them first, like
  a lock). Docs: CHANGELOG, ARCHITECTURE §3, WEBKIT.md W17 (pointer
  capture retargeting, `autofocus` on inserted fields, typed date digits),
  qv-app README. Final-tree gates, all passing: `sh scripts/check-spdx.sh`;
  `cargo fmt --check`; `cargo clippy --all-targets --locked -- -D warnings`;
  `cargo test --locked` (1,149 passed, 0 failed); qv-ui wasm32 Clippy;
  `sh crates/qv-ui/build.sh`; `cargo clippy -p qv-app --all-targets
  --features validation -- -D warnings`; `RUST_TEST_THREADS=1 cargo test
  -p qv-app --features validation` (158 passed, real-window tests
  included); `sh scripts/check-matrix.sh`. No dependency change (only
  web-sys features of the pinned crate), so deny/vet were not rerun.
  Not run: Android build/instrumentation (flows.js now taps
  `#tab-space`), Windows, phone touch gestures (hold-and-slide, card
  long-press drag, pinch). Spec 0016 stays Accepted, not Implemented,
  until device validation and the fresh-context review.
- 2026-12-12: Feedback revision (see *Revisions*): `qv-ui` `board.rs`
  (`sample_curve`, `ink_outline`, `ink_size`, input easing, cursor classes
  `panning`/`pan-ready`), `app.css`, `assets/cursors/*.svg`, `build.sh`,
  0016 Open Question 6, CHANGELOG. Checked in the real desktop app under
  Xvfb: strokes at 100% and 281%; each cursor read back from the X server
  (pen, eraser, rect, ellipse, arrow, grab, grabbing, Space held). Select
  over an element asks for `move`, which the Adwaita theme draws as the
  default arrow. Gates: see the next entry.
- 2026-12-12: Gates on the revised tree: `check-spdx`, `cargo fmt --check`,
  workspace `cargo clippy --all-targets --locked -D warnings`, qv-ui wasm32
  Clippy, `cargo test -p qv-ui` (3 passed, 2 new), qv-app Clippy with
  `--features validation`, `build.sh`: all pass. Not rerun after this
  revision: workspace `cargo test --locked` and the validation tests
  (deferred while the owner is using the machine).
- 2026-12-12: Found and fixed: deleting a group that held only tasks or
  boards skipped the "delete with contents" confirmation (the emptiness
  check used the Vault-only `list_page`; core deletion trashes every entry
  in the subtree). `workspace.rs` now also checks the group's tasks and
  boards; `task_tests.rs` covers it (`cargo test -p qv-app --features
  desktop task_tests`: passed). Owner is weighing whether groups stay
  shared across spaces (0016 §1.4); undecided.
- 2026-12-12: Second feedback round implemented: `tasks.rs`
  (`colour_of`, `set_colour`; `load` without a group), `task_ops.rs`
  (`TaskColour`, `TaskSetColour`, colour filter, new tasks in the root),
  `page_read.rs`, bridge `pages.rs` (colour chips, filtering), `shell.rs`
  (`away`), qv-ui-api (`TaskChip`/`TaskCard`/`TaskForm` colour,
  `Shell.away`, acts), qv-ui `tasks.rs` (swatches, chips, card bar),
  `lib.rs` (back button and crumb), `board.rs` (`moving` cursor class),
  cursors, `app.css`. Checked under Xvfb: colouring from the card menu and
  the details sheet, chips with counts, filtering, Tasks → Trash → back,
  each new cursor read back from the X server. Gates: `check-spdx`, `cargo
  fmt --check`, workspace Clippy, qv-app Clippy `--features validation`,
  qv-ui wasm32 Clippy, `build.sh`, `cargo test -p qv-ui -p qv-ui-api`,
  `cargo test -p qv-app --features desktop -- task_ boards_
  workspace_tests` (37 passed), `check-matrix`: all pass. Not rerun: the
  full workspace `cargo test` and the validation tests (owner asked not to
  run full tests now).
- 2026-12-12: Owner feedback (screenshot): the "← Tasks" pill beside a bold
  "› Trash" looked awkward. The away bar is now one breadcrumb capsule,
  "Tasks › Trash", with equal weights; the space segment highlights on
  hover and its icon turns into a back arrow (0016 §2.4 wording updated).
  Checked under Xvfb: rest, hover and click back to Tasks. `build.sh` ok.
- 2026-12-12: Third feedback round implemented: `qv-ui` `shell.rs` (space
  tab chevrons, `Icon::ChevronUpDown`), `tasks.rs` (`edge_scroll` frame
  loop, `column_at` margin fallback, touch `contextmenu` ignored), app.css
  (phone search row, no snap while dragging), `board.rs` (view restored
  from the frame, reported after 500 ms still); `qv-app` `board_views.rs`
  (new: bounded `board-views` file, strict note parser, `restore`),
  `WsAction::BoardView` (bypasses the busy check like drawing; ignored once
  the board is left), `Controller::record_board_views` in the pump,
  `Board.view` in the frame, `WsAct::BoardView([i32; 3])`. Found and fixed
  while testing: the view report first called `ui()` from a timer, outside
  the component's context, and was never sent; the handle is now taken at
  creation. Checks: Clippy `-D warnings` for qv-app (desktop, all targets),
  qv-ui (wasm32) and qv-ui-api; `cargo test -p qv-app --features desktop
  -- boards_ board_views last_group task_` (6 passed, including the view
  kept across a lock and an app restart, the sealed file, and the strict
  parser and bounds), `cargo test -p qv-ui-api -p qv-ui`; under Xvfb: the
  chevrons, the phone search row, a mouse drag that edge-scrolled to Done
  and dropped there, and a board reopened at 195% after leaving it and
  after an app restart. Not run: full workspace tests, validation and
  Android instrumentation tests (owner asked not to rerun everything); the
  touch long press and edge scroll need the owner's phone.
