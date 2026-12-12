# Plan 0083 — Notes space: plain-text notes that save as you type

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — gates pass (focused tests); phone check and fresh-context review pending | 2026-12-12 | 2026-12-12 (owner: "add a notes space"; design owner-delegated) | 0016 §1, §2, §5.2, §7; 0003 §5.1; 0009 §1.8 |

## Intent

Owner request, 2026-12-12: a fifth space for notes, because tracking many
notes as Vault items is harder. The design is owner-delegated.

## Scope

**In scope:**
- Specs: 0016 §1, §2, §5.2 and new §7; 0003 §5.1; 0009 §1.8; index
  (step 1, before code).
- Core: `Space::Notes` (`memo` bucket), Vault counts excluding notes, an
  overview count, and a bounded visit of several entries' notes text.
- App backend: the note convention (title, text, colour, `Pinned`), the
  list (cards with starts, pinned first, search over title and text), the
  open note with autosave, reload when clean, read-only notes, flush on
  lock and vault switch, card actions (pin, colour, delete with Undo).
- Page: the space menu's fifth entry (Ctrl+5), the Notes list and the note
  page; Ctrl+N, Ctrl+K/F and Ctrl+S.
- Tests: convention, list order and search, autosave (new note created
  once, typing during a save, leaving saves, empty new note stores
  nothing), read-only notes, card actions.

**Out of scope:** 0016 Open Questions 9–10 (moving Vault secure notes,
formatting, other sort orders); real-window and Android device runs (the
owner tests).

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| Notes space, classification, scoping, search | 0016 §1 | Accepted | amended in step 1 |
| Menu entry, Ctrl+5, home | 0016 §2, 0009 §1.8 | Accepted / owner request | amended |
| Convention, list, actions, read-only, bounds | 0016 §7 | Accepted | new |
| History of saved versions | 0007 §1 | Accepted | unchanged |
| Trash and Undo | 0007 §2 | Accepted | unchanged |

## Decisions needed

None open. Owner-delegated, recorded here:

1. **Type hint `memo`, not `note`.** Vault secure notes (`note`) may hold
   protected fields the Notes page would hide, and importers map secure
   notes to `note`; a new hint keeps them in the Vault. Moving between the
   two stays open (0016 Open Question 9).
2. **Text in `notes`, not a field.** The entry's notes are the natural
   home, older apps show them as the item's notes, and notes never enter
   the searchable view cache (0004 §7.3). The list therefore decrypts each
   note's entry to show its start and search its text: a core visitor
   (`Session::visit_notes`) hands each text to the app without keeping it,
   bounded by `MAX_NOTE_READS` (8192) and the 2,000-note cap.
3. **Autosave** about one second after typing stops, on leave, Ctrl+S and
   lock, like boards (0016 §4.5) but without a "copy" on concurrent change:
   a dirty note is saved over a change from elsewhere, which stays in the
   entry's history (0007 §1); a clean shown note reloads.
4. **Typing during a save.** Note title and text inputs are accepted while
   the worker runs (they only change workspace state); an edit counter
   tells whether the save covered the latest text.
5. **Bounds**: text 32 KiB (the page's protected input bound,
   `MAX_SECRET`), title 1 KiB; longer notes open read-only.
6. **Order of spaces**: Notes is appended (Ctrl+5) so the existing
   shortcuts keep their keys.
7. **Pin** as a `Pinned` text field `Yes`, colour as the colour token with
   the Tasks labels (0016 §3.5).

## Design

- **Core** (`qv-core`): `TYPE_BUCKETS` gains `memo`; `Space::Notes`;
  `space_of("memo")`; `Overview.notes`; `Session::visit_notes(&[EntryHandle],
  FnMut(usize, &str))` decrypts each entry's shown version
  and passes its notes (`""` without), keeping nothing; at most
  `MAX_NOTE_READS`, else `LimitExceeded`.
- **App** `notes.rs`: `HINT`, `PINNED`, `MAX_NOTES = 2000`, `TEXT_MAX =
  MAX_SECRET`, `TITLE_MAX = LINE_MAX`, `SAVE_AFTER = 1 s`, `START_MAX =
  300`; `NoteRow`, `load(s, query, cancel)`, `pinned_of`, `set_pinned`,
  `display_title`. `NoteEdit` (open note: entry, edit counters, saving,
  failed, read-only, revision, colour, pinned, shown text for read-only),
  `NoteClosing`; `note_ops.rs`: actions `NoteNew`, `NotePin(h, bool)`,
  `NoteColour(h, Option<u8>)`, `NoteDelete(h)`, `NoteEditPin(bool)`,
  `NoteEditColour(Option<u8>)`, `NoteEditDelete`, `NoteSaveNow`;
  `Controller::pump_note` and `flush_note`.
- **Screens**: `Screen::Notes`, `Screen::Note(Option<EntryHandle>)` (`None`:
  a new note; after its first save the screen becomes `Note(Some(h))`).
  Leaving a note moves a dirty one to `note_closing` for the pump.
- **Protocol** (`qv-ui-api`): `Space::Notes`, `Screen::{Notes, Note}`,
  `WsField::{NoteQuery, NoteTitle, NoteText}`, the actions above,
  `PageBody::{Notes, Note}`.
- **Page**: `notes.rs` (list and note page), space wiring, CSS.

## Steps

- [x] 1. Spec amendment: 0016, 0003 §5.1, 0009 §1.8, specs index.
- [x] 2. Core: space, bucket, overview, `visit_notes` with tests.
- [x] 3. App backend: convention, list, open note, autosave, actions,
  frame, with tests.
- [x] 4. Page: Notes list and note page, space menu, shortcuts, CSS;
  `build.sh`.
- [x] 5. Docs: CHANGELOG, READMEs, ARCHITECTURE §3 line; gates.

**Verify:** SPDX, `cargo fmt --check`, Clippy `-D warnings` for qv-core,
qv-ui-api, qv-app (desktop, validation, Windows GNU, Android `mobile`) and
qv-ui (wasm32); focused tests for qv-core (`paging`, `views`), qv-app (notes,
spaces, workspace), qv-ui-api; `crates/qv-ui/build.sh`; Xvfb check of the
list and note page.

## Risks

- Lost typing: inputs during a save, a new note's first save racing a
  leave (the closing note learns its entry from the save), lock while a
  save runs (skipped like boards; at most the last second).
- Flicker: the note page must not rebuild while typing (keyed on the
  note, controlled inputs).

## Documentation

`CHANGELOG.md`, `README.md` (Spaces row), `crates/qv-app/README.md`,
`ARCHITECTURE.md` §3 line, specs as in step 1, `plans/README.md`.

## Revisions

None.

## Execution log

- 2026-12-12: Step 1 done (0016 §1, §2, §5.2, §7, Security, Open
  Questions 9–10, Changelog; 0003 §5.1; 0009 §1.8; index).
- 2026-12-12: Step 2 done. `Session::visit_notes` takes no cancel token:
  like `attachments_of` it checks the session's lock request per entry.
  `qv-core` paging test extended (memo bucket, Notes space, visit order,
  empty notes, the bound, overview count): passes.
- 2026-12-12: Step 3 done: `notes.rs`, `note_ops.rs`, `note_tests.rs`;
  screens `Notes`, `Note(Option<EntryHandle>)`; note inputs accepted while
  a save runs, and a refused note value keeps the last good one (never
  saved emptied); left notes queue for the pump (at most 8); a new note's
  first save names its entry for a queued closing save and the back stack;
  `flush_note` on lock and vault switch; trashed notes neither open nor
  save. Found while checking in a real window and fixed: Ctrl+N on a note
  pushed it on the back stack (a note opened from a note now replaces it);
  a card's menu click also opened the note (the menu now keeps its
  clicks).
- 2026-12-12: Step 4 done: page `notes.rs` (cards, menus, the note page
  with a byte counter near the bound), Ctrl+5, Ctrl+N, Ctrl+K/F, `Icon::Pin`,
  CSS. A card without a title shows its text alone (0016 §7.2 adjusted
  before release). Checked under Xvfb (scratch home, synthetic vault):
  typing, autosave, pin, color, card menu, trash with Undo, search over
  text, phone width; README screenshots `docs/images/{desktop,phone}-notes.png`.
- 2026-12-12: Step 5 done. Gates: SPDX, `cargo fmt --check`,
  `check-matrix.sh`; Clippy `-D warnings` for the whole workspace (all
  targets), qv-app `desktop` and `validation` (all targets), Windows GNU
  (qv-app desktop), Android (qv-app `mobile` lib), qv-ui (wasm32); tests:
  qv-app lib (desktop) 171 passed, 1 ignored; qv-core paging, views,
  attachment and edit 49 passed; qv-ui-api and qv-ui pass; `build.sh`.
  Not run: the full workspace `cargo test` (owner asked earlier not to
  rerun the whole suite), validation real-window tests, Android
  instrumentation. Found and fixed: the plain workspace Clippy (qv-app
  without UI features) failed on five Files items from plan 0082 used only
  by the page bridge; they now carry the same `cfg_attr(not(feature =
  "ui"), allow(dead_code))` as `page_read`.
- 2026-12-12: Owner feedback round, owner-delegated details:
  phone alignment (Notes' root class renamed `nspace`: `.notes` is the item
  page's notes block; Tasks' 14 px header margins scoped to Tasks; every
  space's phone page uses 20 px top and 16 px sides, search 44 px, so
  titles and search boxes match the Vault list, measured under Xvfb);
  the input echo rule (`crates/qv-ui/src/input.rs`: pending typed values
  instead of the last one, no writes during IME composition; unit test);
  Tasks *Clear done* (0016 §3.3 amended, Open Question 6 narrowed;
  `WsAction::TaskClearDone`, test in `task_tests.rs`); Canvas tool
  highlight on touch (hover styles only under `(hover:hover)`) and the
  style panel (moved out of the toolbar, close button, backdrop, bottom
  sheet; WEBKIT.md W19). Checks: fmt, SPDX, matrix; Clippy workspace,
  qv-app desktop and validation, Windows GNU, Android `mobile`, qv-ui
  wasm32; qv-app lib tests 171 passed, 1 ignored; qv-ui and qv-ui-api
  tests pass; Xvfb checks of alignment, Clear and Undo, the panel's close
  paths and fast typing mid-line. The Dev APK was not rebuilt after this
  round.
