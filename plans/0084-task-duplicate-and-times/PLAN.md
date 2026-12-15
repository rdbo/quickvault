# Plan 0084 — Tasks: duplicate into any column, and task times

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — focused gates pass; full workspace tests, phone check and fresh-context review pending | 2026-12-13 | 2026-12-13 (owner request; design owner-delegated, standing delegation) | 0016 §3.1, §3.3, §3.4; 0003 §5; 0008 |

## Intent

Owner request, 2026-12-13: (1) duplicate tasks into other columns; (2)
track time: when a task was created, when it was completed, how long it
has been in its column, and similar. The design is owner-delegated.

## Scope

**In scope:**
- Spec 0016 §3.1 (`Since`, `Started`), §3.3 (*Duplicate*), new §3.4
  (times), Security Considerations, Open Question 11 (step 1, done before
  code).
- App backend (`qv-app`): time stamp parse/format, stamping on every status
  change, the duplicate action, card and form times in the frame.
- Protocol (`qv-ui-api`): `WsAct::TaskDuplicate(Ref, TaskStatus)`,
  `TaskCard.since`, `TaskForm.{created, started, since, saved_status}`.
- Page (`qv-ui`): a "Duplicate to" row in the card menu, a time chip on
  cards, a timeline in the details sheet, a one-minute clock signal.
- Tests: stamping rules (add, move, toggle, form save with and without a
  status change, from an item), duplicate (fields, protected flag, link,
  colour, due date, status, times, conflict refused), parser bounds.

**Out of scope:** totals across several Doing stints and a move log (Open
Question 11); real-window and phone runs (the owner tests).

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| `Since`, `Started` fields | 0016 §3.1 | Accepted | amended in step 1 |
| Duplicate | 0016 §3.3 | Accepted | amended |
| Times on cards and details | 0016 §3.4 | Accepted | new |
| Created time | 0003 §5 `created_at` | Accepted | unchanged |
| Protected copies | 0008, 0003 §5.3 | Accepted | unchanged |

## Decisions needed

None open. Owner-delegated, recorded here:

1. **Two fields, not three.** `Since` (entered the current column) and
   `Started` (first entered Doing). Completion is `Since` while Done, so a
   separate `Completed` field could only disagree with it.
2. **Fields, not entry metadata.** The formats are frozen (0015); text
   fields need no format change, sync and version with the task, show in
   older apps as readable fields, and reach cards through the view cache
   (`EntrySummary.fields`) without decrypting each task. `created_at` is
   not in summaries, so it is shown in the details only (the form holds the
   decrypted draft).
3. **Value form** `YYYY-MM-DDTHH:MM:SSZ`, UTC, whole seconds: readable in
   other apps, one exact form to parse (20 bytes), no time zone guesses.
   The page converts to local time.
4. **Stamp at write time.** Moves, the check box and duplicates stamp in
   the worker op; the details form stamps at Save only when the status
   differs from the status it opened with (switching back and forth in
   the form stamps nothing). A new task stamps `Since` at its save.
5. **Existing tasks** without `Since` show no age until their next move;
   guessing from `modified_at` would be wrong after any edit.
6. **Duplicate** copies the title unchanged (as Kanban tools do), to the
   root (0016 §1.4), with all fields copied container to container
   (`FieldValue::text`/`bytes` from `expose_secret`, the `protected` flag
   kept), minus the original's `Since`/`Started`, which are stamped anew.
   No attachments, unknown keys (`ext`) or history. Offered for all three
   columns (the current one too: a second copy beside it). No Undo: the
   copy is visible and deletes like any task.
7. **Card age format**: `<1m` → `now`, minutes `5m`, hours `3h`, days
   `2d`; Done cards `Done Dec 12` (year when not this year).

## Design

- `tasks.rs`: `SINCE`, `STARTED`; `fn stamp_text(Timestamp) -> String`;
  `fn parse_stamp(&str) -> Option<Timestamp>` (exact form, years
  1970–9999, valid month/day, `HH<24`, `MM<60`, `SS<60`); `fn time_of(draft,
  name) -> Option<Timestamp>`; `fn set_text_field(draft, name, &str)`
  (first field of that name, or a new text field) shared with
  `set_status`; `fn moved(draft, to, now)` sets `Status` and `Since`, and
  `Started` when `to == Doing` and none is well formed; `new_task` takes
  `now` and stamps `Since`; `fn duplicate(s, source: &EntryDraft, to, now)
  -> EntryDraft`. `TaskRow.since: Option<Timestamp>` from the summary.
- `task_ops.rs`: `TaskMove`, `TaskToggle` use `moved`; `TaskSave` compares
  the status with `TaskForm.opened: Option<TaskStatus>` (`None` for new);
  `TaskDuplicate(EntryHandle, TaskStatus)` runs `edit` (refuses conflicts
  and non-tasks), `duplicate`, `save_entry`, notice "Duplicated to Doing.".
  The clock: `crate::views::now()` (made `pub(crate)`).
- `workspace.rs`: `TaskForm.opened`; `WsAction::TaskDuplicate`.
- Frame: `TaskCard.since: Option<i64>` (ms); `TaskForm.created`,
  `started`, `since: Option<i64>` and `saved: Option<TaskStatus>` (the
  saved status; `None` for a new task).
- Page: `now` signal ticked by a 60 s interval (text-only updates, no
  remount); `age(ms, now)`; local date/time formatting through
  `js_sys::Date`; menu row "DUPLICATE TO" with three buttons; a `.task-time`
  chip; details "Timeline" list for saved tasks.

## Steps

- [x] 1. Spec amendment: 0016 §3.1, §3.3, §3.4, Security, Open Question
  11, Changelog.
- [x] 2. Backend: time helpers with unit tests, stamping in every status
  path, duplicate, frame fields; flow tests in `task_tests.rs`.
- [x] 3. Protocol and page: act, frame fields, card menu, time chip,
  timeline, CSS; `crates/qv-ui/build.sh`.
- [x] 4. Docs (CHANGELOG, plans index) and gates.

**Verify:** `sh scripts/check-spdx.sh`, `cargo fmt --check`, Clippy `-D
warnings` for qv-ui-api, qv-app (`desktop`, `validation`) and qv-ui
(wasm32); `cargo test --locked -p qv-app --features desktop tasks` and
`task_`, `-p qv-ui-api`; `crates/qv-ui/build.sh`.

## Risks

- A clock far off on one device writes odd times; shown times clamp a
  future time to now and never fail.
- Entry field limits: a source at the field count limit plus new stamps
  could exceed it; save fails with the usual error, nothing is written.
- Flicker: the minute tick must change text only (owner: no flicker).

## Documentation

`CHANGELOG.md` (Unreleased), spec 0016 (step 1), `plans/README.md`.
No component or trust-boundary change (ARCHITECTURE §3 unchanged).

## Revisions

None.

## Execution log

- 2026-12-13: Step 1 done.
- 2026-12-13: Step 2 done: `tasks.rs` (`SINCE`, `STARTED`, `stamp_text`,
  `parse_stamp`, `time_of`, `moved`, `duplicate`, `TaskRow.since`;
  `new_task` takes the time), `task_ops.rs` (stamps in add, move, toggle,
  form save on a changed status; `TaskDuplicate`), `TaskForm.opened`,
  frame fields; `views::now` made `pub(crate)`. Tests: parser bounds, the
  stamping rules, duplicate (fields, protected flag, link, colour, due
  date, root group, original untouched, non-tasks refused). The conflict
  refusal goes through the shared `edit()` check every task action uses;
  no separate conflict test (it needs a second vault and its key
  derivation).
- 2026-12-13: Step 3 done: `TaskDuplicate` act; page minute clock
  (`set_interval_with_handle`, cleared on unmount), card time chip,
  "Duplicate to" row in the card menu, the details sheet's Time list;
  CSS; `build.sh` run.
- 2026-12-13: Step 4: CHANGELOG, plans index. Gates run at low priority
  (owner asked to keep the PC responsive, one job): SPDX, `cargo fmt
  --check`, Clippy `-D warnings` for qv-ui-api and qv-app (`desktop`,
  `validation`, all targets) and qv-ui (wasm32) pass; `cargo test -p
  qv-app --features desktop --lib task` (7 passed) and `-p qv-ui-api`
  pass. Not run: the full workspace `cargo test --locked`, Windows GNU and
  Android Clippy.
- 2026-12-14: Spec 0016 §3.4 wording: tasks from before the time fields and
  moves by older apps (owner question; behaviour unchanged).
- 2026-12-14: Owner feedback (screenshot: "🕐 now" beside "📅 Today" did
  not say what either meant): card times are worded ("In Doing for 3h",
  `<1m` under a minute; Done cards "Done today"/"Done Dec 12" with a check
  icon), due chips say "Due today"/"Due tomorrow"/"Due Dec 20"; spec 0016
  §3.4 amended. wasm Clippy and `build.sh` pass (one job).
- 2026-12-14: Owner feedback ("In Doing for X" too wordy): the card says
  "for 3h" (the column header names the column; the tooltip keeps the
  full sentence). Spec 0016 §3.4 and CHANGELOG follow.
- 2026-12-14: Owner request: the card's time in a column is just the
  clock and the time ("3h", as other tools show it); Done and due chips
  keep their words. Spec 0016 §3.4 and CHANGELOG follow.
- 2026-12-14: Owner feedback: the card clock sat too far from its time; `.task-time` gap 4 px → 2 px (the clock icon has room inside its box).
- 2026-12-15: Owner request: *Clear done* asks first ("Move the 3 done
  tasks shown to the trash?"; `ConfirmKind::ClearDone`,
  counted by `task_ops::confirm` with the same search and colour filter as
  the action; no prompt when nothing is shown). Spec 0016 §3.3, the
  `task_tests.rs` Clear done test (No keeps the tasks) and CHANGELOG
  follow.
- 2026-12-15: Owner feedback ("You can undo this" reads at a glance as
  "You can't undo this"): the Clear done and folder delete confirmations
  drop that sentence; the trash and Undo after the move are unchanged.
