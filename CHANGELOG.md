# Changelog

Repository-level changes: code, tooling, docs and spec milestones. Normative
spec amendments are also recorded in each spec's own *Changelog* section; this
file summarizes them. Loosely follows [Keep a Changelog](https://keepachangelog.com/).
Dates are ISO 8601. Newest first within each section.

## Unreleased

- 2026-12-30: Fixed: the Windows desktop app no longer opens a console window
  beside its own window in release builds. The `qv` command-line tool is
  unchanged.

## 2.3.0 — 2026-12-22

- 2026-12-22: Version 2.3.0 (release notes: `docs/release-notes/2.3.0.md`):
  PDFs open in the viewer (plans 0086–0088), archives open as folders
  (0089), formatted notes (0090), and the fixes below. The vault, archive
  and snapshot formats are unchanged (spec 0015). Android version code
  20300.
- 2026-12-22: Dependencies (plan 0091): `serde_json` 1.0.157, `url` 2.5.9
  and `cookie` 0.18.4 fix published advisories; `serde` 1.0.230 and
  `pin-project-lite` 0.2.19 replace yanked versions. `deny.toml` ignores
  RUSTSEC-2026-0620 (`curve25519-dalek`'s AVX-512 backend) with its reason:
  only nightly compilers build that backend, and QuickVault ships stable
  builds.
- 2026-12-22: Added (owner request, design delegated, 0016 §7.6, plan
  0090): formatted notes. The Notes page shows bold, italic,
  strikethrough, two larger text sizes, and bulleted, numbered and check
  lists as you type, from a toolbar, Ctrl+B, Ctrl+I and Ctrl+Shift+X, or
  by starting a line with `# `, `## `, `- `, `1. ` or `[] `. A click on a
  checklist box ticks it. Undo and Redo cover formatting too. Formatted
  text is stored as light Markdown in the note's text, marked by a
  `Format` field; storage formats are unchanged, notes without formatting
  stay plain text, and existing notes keep their exact text. Versions up
  to 2.2 show a formatted note as its Markdown text.
- 2026-12-19: Fixed: saving a file from the viewer (Save a copy, or an
  archive row's save button) seemed to do nothing. Its confirmation was
  drawn beneath the viewer, so the save waited on a question that could
  not be seen. Confirmations now show above the viewer and the capture
  sheet, and the "Working…" notice shows above the viewer too.
- 2026-12-19: Fixed (plan 0089): Add to Files from an archive over
  64 KiB froze the app (the worker deadlocked on the session lock). Each
  file is now read into protected memory before it is stored; files over
  256 MiB are left out, and the notice says to use Save a copy. Added
  (owner request, 0016 §6.3): a save button on each file row of an archive
  listing saves that file to disk without opening it.
- 2026-12-19: Added (owner request, design delegated, 0003 §6.4, 0016
  §6.3, plan 0089): archives open as folders in the viewer. ZIP and TAR
  archives (plain, or compressed with gzip, xz, bzip2 or zstd) and single
  compressed files list one folder at a time with a path back; a file
  inside opens in the viewer (images, PDFs, audio, video and text, up to
  64 MB), with Back and ←/→ between the files of its folder; Save a copy
  saves one file; Add to Files turns the archive into a Files folder.
  Password-protected ZIP entries, split archives and archives inside
  archives are listed but not opened; RAR is not supported (owner
  decision). New key-free crate `qv-archive` with QuickVault's own ZIP and
  TAR readers, bounded and fuzzed.
- 2026-12-18: Fixed and added (owner feedback, design delegated, spec 0009
  §1.8, plan 0088): PDF viewer. Ctrl+scroll now zooms, keeping the spot
  under the pointer in place; pinch zoom's result now reaches the page.
  Escape and the close button now close only Find (the document stays
  open), and Ctrl+F in the viewer no longer also opens the command bar
  behind it. New: a page bar over the pages with previous/next page, a page
  number field (type a page, Enter), zoom, Fit page and Rotate (R). The
  indicators keep a fixed width. Zoom keeps the middle of the view in
  place. In Fit page, Page Up/Down and Space move by whole pages. Find shows
  "Searching…" while a query is pending; F3 and Ctrl+G step through
  matches. Pages show their number while they load. Fixed: pages near the
  view could stay blank after their images were cleared outside the page
  loader; such a page now loads its image again.
- 2026-12-17: Fixed and added (owner feedback, design delegated, spec 0003
  §6.4, plan 0087): PDF zoom now works. The app's content security policy
  drops inline `style` attributes, so the zoom level and each page box's
  shape never applied; they are now set through the CSSOM. Zoom also goes
  below Fit, to 75 % and 50 %. New: Find in a PDF (the search button or
  Ctrl+F). Matches ignore case, can span line breaks, include the invisible
  text of scanned PDFs that were OCR'd, and are highlighted on the pages
  with "N of M" and next/previous (Enter, Shift+Enter). The text is
  extracted in Rust and stays there; the page receives only the match
  boxes. At most 1,000 matches per search.

- 2026-12-17: Added (owner request, design delegated, specs 0003 §6.4,
  0016 §6 and 0012 §1, plan 0086): PDFs open in the viewer. QuickVault's
  own Rust renderer (`hayro`, in the new key-free `qv-pdf` crate) draws each
  page to an image in memory as it scrolls into view; there is no script
  engine, plugin or temporary file. Pages scroll in one column with zoom
  (buttons, `+`/`-`/`0`, pinch on touch screens) and a page indicator. PDFs
  up to 64 MB open, showing the first 2,000 pages; larger, password-protected
  and unreadable PDFs say so and offer Save a copy. The renderer runs in the
  app process with bounds (0003 §6.4 lists its limits); a sandboxed renderer
  process is 0016 Open Question 13. New fuzz target `pdf_render`; `deny.toml`
  allows the exact versions of `brotli`, `alloc-no-stdlib`, `alloc-stdlib`
  (BSD-3-Clause) and `zlib-rs` (Zlib) that hayro needs.

## 2.2.0 — 2026-12-17

- 2026-12-17: Version 2.2.0 (release notes: `docs/release-notes/2.2.0.md`):
  an Android setting to allow screenshots (plan 0085), *Clear done* asks
  first, and the release and CI fixes below. The vault, archive and
  snapshot formats are unchanged (spec 0015). Android version code 20200.
- 2026-12-15: Added (owner request, design delegated, specs 0008 §3 and
  0009 §1.8, plan 0085): on Android, Settings → Security has "Allow
  screenshots". Turning it on asks first, since screenshots and screen
  recordings then show whatever the app shows. The recent-apps preview
  stays hidden on Android 13 and later, and the QR scan window stays
  protected. Turning it off restores the protection without asking. The
  choice is a device preference (off by default).
- 2026-12-15: Changed (owner request, spec 0016 §3.3): Tasks' *Clear
  done* asks before moving the Done tasks shown to the trash, naming how
  many it moves; nothing asks when no Done task is shown.
- 2026-12-14: Release. The Alpine Edge package failed to sign
  ("mktemp: : No such file or directory", busybox's message for a missing
  temporary directory, with abuild 3.19.0_rc1).
  `crates/qv-app/scripts/package-alpine.sh` now gives abuild a temporary
  directory of its own (`TMPDIR`) and logs the container's `/tmp`.
- 2026-12-14: CI. `deny.toml` drops the RUSTSEC-2026-0543 (`chrono`)
  ignore: `cargo deny` now reports it unmatched, which fails the
  advisories check (the entry said to remove it then). The engine tests
  (`crates/qv-app/tests/engine.rs`) now print the harness's own report
  lines when it fails ("synthetic flow stage N failed"); before, its
  stderr went to `/dev/null` and CI showed only "synthetic engine checks
  failed".

## 2.1.0 — 2026-12-14

- 2026-12-14: Version 2.1.0 (release notes: `docs/release-notes/2.1.0.md`):
  tasks duplicate into any column and track time (plan 0084). The vault,
  archive and snapshot formats are unchanged (spec 0015). Android version
  code 20100.
- 2026-12-13: Added (owner request, design delegated, spec 0016 §3.3–3.4,
  plan 0084): a task's menu duplicates it into any column (the copy keeps
  the title, details, due date, color, linked item and other fields, and
  starts its times anew). Tasks track time: `Since` (when the task entered
  its column) and `Started` (when it first entered Doing) are kept as task
  fields; cards show how long a task has been in its column, or the day it
  was done, and the details list when it was created, started and
  completed, how long it took and how long it has been in its column.
  Tasks from before this change show their times after their next move.
  Cards show the time in a column as a clock and the time ("3h"), Done
  cards "Done today" or "Done Dec 12", and due dates "Due today" or "Due
  Dec 20" (a due date was shown as a bare date or "Today").

## 2.0.0 — 2026-12-12

- 2026-12-12: Version 2.0.0 (release notes: `docs/release-notes/2.0.0.md`):
  spaces (Tasks, Canvas, Files and Notes beside the Vault), 30-day quick
  unlock, the Android autofill fix and the fixes below since 1.3.0. The
  vault, archive and snapshot formats are unchanged (spec 0015); the major
  version marks the new app shape. Android version code 20000.
- 2026-12-12: Owner feedback (plan 0083). Added: Tasks' Done column has a
  **Clear** button that moves the Done tasks shown to the trash, with one
  Undo (spec 0016 §3.3). Fixed: typing in a field could jump the caret to
  the end, and phone keyboards could repeat the word being typed, when a
  late frame echoed an older value; the page now ignores echoes of
  anything still being typed and never rewrites a field while a keyboard
  composes. On phones every space keeps the Vault's 16 px gutter, title
  height and search box (the Notes page had inherited the item page's
  notes padding from a shared class name). Canvas: the chosen tool shows
  as chosen at once on touch screens (a tapped button kept a hover look),
  and the color and line panel has a close button and a backdrop, sits
  outside the scrolling toolbar (it was clipped there in WebKitGTK,
  WEBKIT.md W19), and is a bottom sheet on narrow screens.

- 2026-12-12: Added (owner request, design delegated, spec 0016 §7, plan
  0083): a fifth space, **Notes**. Notes show as cards (title, the start
  of the text, color, pin, date), pinned first, newest change first;
  search matches titles and text. A note opens on its own page and saves
  itself about a second after typing stops, when it is left, on Ctrl+S
  and on lock; typing goes on while a save runs, and a clean open note
  follows changes synced from elsewhere. Pin, color and Move to the trash
  (with Undo) from the note or a card's menu. Notes over 32 KB or with
  conflicting versions open read-only. Notes are ordinary entries (the
  `memo` type hint, text in the entry's notes), so the 1.0 formats do not
  change; Vault secure notes stay in the Vault. Ctrl+5 opens Notes. Core:
  `Session::visit_notes` reads several entries' notes without caching
  them, and the overview counts notes.

- 2026-12-12: Changed (owner feedback, spec 0016 §6.3, plan 0082): Files
  adds several files at once (the desktop picker, Android's document
  picker) or by dropping them onto the window; writes new text files and
  edits small ones; takes photos and records video or audio straight into
  a folder; restores a trashed folder from the Trash with what was inside;
  and on Android saves a copy through the document picker. Fixed: the
  Files page picked up the attachments panel's border and clipping (a CSS
  class name shared by both), and its dialogs lost focus while typing.

- 2026-12-12: Added (owner request, design delegated, spec 0016 §6, plan
  0082): a fourth space, **Files**. Folders and files with names, sizes
  and icons; new folder, add a file, open in the in-app viewer, save a
  copy, rename, move to another folder and move to the trash (a folder
  with everything below it, with Undo); search across folders. A photo or
  video gets a small JPEG thumbnail (at most 320 px, 32 KiB) when it is
  added, made in renderer memory from the file's authenticated ranges and
  stored in the vault with it, so it syncs; "Make thumbnails" fills in the
  missing ones. Settings › Show thumbnails turns them off on a slow device.
  Folders and files are ordinary entries (`folder`, `file` type hints)
  with the content as an attachment, so the 1.0 formats do not change.
  Ctrl+4 opens Files. Core: an attachment and its entry can be saved in one
  transaction, and a folder's attachments listed in one pass. Specs 0003
  §5.1 and §6.4 and 0009 §1.8 amended. The README shows the Tasks, Canvas
  and Files spaces. The whiteboard's style menu says "Color".

- 2026-12-12: Changed (owner request, 0002 §5.4, plan 0081): quick unlock
  (fingerprint) now lasts up to 30 days since it was turned on, up from
  seven. A phone restart, three failed attempts or a password change still
  ask for the master password. Existing enrollments get the longer limit.
- 2026-12-12: Added (owner request, design delegated, spec 0016, plan
  0080): the app shows the vault as three spaces. **Vault** is the password
  manager as before; **Tasks** is a Kanban board (To do, Doing, Done; quick
  add, drag between columns, due dates, colour labels with colour
  filters (tasks and boards are not filed in groups), a details sheet,
  tasks linked to Vault items and listed on their pages); **Canvas** holds
  whiteboards (pen, shapes, lines, arrows, text, eraser, select and move,
  pan and zoom, colours, undo/redo, and Vault item chips that show only a
  title and colour). Pen strokes are smoothed and drawn as tapered ink, and
  every whiteboard tool has its own cursor. On the desktop, a vault-wide
  page (Trash, Settings…) shows as a breadcrumb after the space, which
  leads back ("Tasks › Trash"). Tasks and boards are ordinary entries with the `task`
  and `board` type hints, so the 1.0 formats do not change and older
  versions show them as Other items. A board is saved 1.5 s after the last
  change, when it is left and on lock; a board changed on another device
  meanwhile keeps both versions. Desktop: a space button in the title bar
  and Ctrl+1/2/3. Phones: the first tab is the space tab (tap, hold, or
  hold and slide; chevrons beside its name show it opens the space menu);
  the vault switcher stays on the vault tile. On touch screens a long press
  on a task drags it (the menu is on its ⋯ button), and a drag near the
  screen edge scrolls the board. A board opens at the zoom and position it
  was left at on this device (kept sealed like the last group). Core: Vault
  lists, counts and search leave tasks and boards out; the CLI is
  unchanged. Specs 0002 §3.3 (wording), 0003 §5.1, 0004 §7.1 and 0009
  §1.8 amended.
- 2026-12-06: Added `docs/SECURITY-AUDITS.md`, the record of every
  security audit: the outside AI-run audit (32 findings, fixed or answered
  in plans 0046, 0047 and 0050) and the LAN/2 review (2 findings, fixed in
  0065), with each finding's outcome and the code no audit has covered yet.
  The README's security notes now point to it instead of saying there was
  no independent audit, and say that CI fuzzes the decoders on every push
  (the weekly schedule was turned off on 2026-11-16). AGENTS.md and the
  release procedure now require an entry there for every audit.
- 2026-12-03: Fixed (owner report, plan 0079): on Android, the system
  autofill service (such as Google Password Manager) no longer sees
  QuickVault's own window, so it stops offering to save or fill the
  passwords typed into the app. The activity's window and the webview are
  marked not important for autofill; an autofill request the user starts
  explicitly may still reach that service (Android limit). Windows and
  Linux needed no change. Spec 0008 §3; the Android platform test checks
  the flags.

## 1.3.0 — 2026-12-01

- 2026-12-01: Changed (owner feedback, plan 0078): protected values are
  edited in place. Every protected field in the item editor is one input
  (masked, except a card number), with Show and the generator together on
  the right; the "Saved" and "Generated" displays, "Change" and "keep the
  saved value" are gone. A saved value shows as dots until the user focuses
  the field or presses Show, which puts it into the input; editing other
  fields loads nothing. "Use it" and a start-box card number put the value
  into the input too. Rust sends such a value once (a fill, confirmed by
  the page and then dropped from later frames; typing wins over a fill not
  yet drawn), and Save leaves a loaded value nobody typed into as it was.
  A protected value the editor cannot hold (over 8 KiB, not text) shows as
  too large, like plain ones. The same fill redraws a row whose position
  changed, which fixes the open case of plan 0077 (a removal, move or type
  change no longer shows a kept value as empty). The frame no longer sends
  a revealed replacement (`FormRow.shown`). Specs 0008 §4.4 and 0009 §1.8;
  the engine flow edits a saved card's security code in place.
- 2026-12-01: Version 1.3.0 (release notes: `docs/release-notes/1.3.0.md`):
  in-app photo, video and audio capture, file menus, the Android dev app
  and the fixes below since 1.2.1. Android version code 10300. The fuzz
  lockfile now follows the workspace's `zxcvbn` 3.1.2 pin.
- 2026-12-01: Fixed (owner report, plan 0077): in the item editor, showing
  a typed protected value (a card's security code, a typed password, a
  PIN, any protected field) emptied the field, and so did Hide and the
  30-second expiry, while the typed value was still what Save stored. Show
  now only unmasks the same input. Adding a field no longer empties what is
  typed in the other rows either: rows are keyed by their field (a frame
  reference, not the field ID). Rows whose position changes (after a
  removal, a move or a type change) were still drawn again empty while the
  app kept their value; plan 0078 fixes that.
- 2026-12-01: Fixed (owner report, plan 0077): a revealed field went blank
  after the window was hidden and shown again. A timed reveal now ends
  when the window hides: the page reports the hide to Rust (a new `hidden`
  bridge request, not counted as activity, accepted during an operation),
  so the field comes back masked with its Show button. The same blanking
  hit the recovery phrase, passphrase suggestions, the generator's output,
  LAN codes and two-factor codes; the page now draws such text only while
  the window is visible and draws it again on return. Typed inputs keep
  their value when the window hides (Rust kept it anyway, so an emptied
  field still saved or unlocked with the old value); a shown input is
  masked. Specs 0008 §4.3–§4.4 and 0009 §1.8. The engine flow now covers
  both reports (a simulated window hide), and its `openItem` helper waits
  for the new form epoch before clicking a row, since Rust drops a click
  from the epoch the navigation replaced.
- 2026-11-30: Fixed: Android Back did nothing in the capture sheet once a
  tapped button had re-rendered (focus fell to the page body, where the
  Back's Escape reached nothing). An Escape outside the open dialog now
  goes to that dialog, or to the app with none open, so Back works wherever
  focus is; in the capture sheet it acts as the close button, asking before
  a recording or review is discarded (plan 0075 D20; 0009 §1.8).
- 2026-11-30: Fixed: taking a photo looked like a short video recording (the
  red timer at 0:00 and a stop-shaped shutter) while it was handed to the
  app, and the viewfinder kept moving after the tap until the photo was
  encoded. The frame now holds on screen at once with the flash, and photos
  show no recording badge (plan 0075 D19; 0009 §1.9).
- 2026-11-30: Android debug builds are now a separate dev app,
  `org.quickvault.app.dev` ("QuickVault Dev", an amber DEV band on the
  icon), installed beside the release app with its own data, keys and
  autofill registration (plan 0076; 0009 §2). `build-android.sh` checks each
  build type's package and name, `test-android.sh` targets the dev pair, the
  instrumentation tests launch the app in their target package, and the
  isolated packager keeps its own IDs. The build script's permission check
  now allows the capture sheet's `RECORD_AUDIO` and `MODIFY_AUDIO_SETTINGS`
  and requires the microphone to stay optional (plan 0075). Desktop is
  unchanged.
- 2026-11-30: The audio review in the capture sheet fills its stage: a
  large Play button over level bars that follow the sound, the seek row
  under them, and the length and size in a corner, on a soft panel instead
  of a small card on the camera's black (plan 0075 D18; 0009 §1.9). Reviews
  now show the length with the size.
- 2026-11-30: Fixed: a long, patternless master password never rated above
  64 bits or reached Very strong, because `zxcvbn` 3.1.1 counted guesses in
  a saturating 64-bit integer. `zxcvbn` 3.1.2 (with `fancy-regex` 0.20.2 and
  `itertools` 0.15.0) keeps the real magnitude, so the meter can reach its
  top; "N+ bits" now marks only a password longer than the 100 characters
  `zxcvbn` rates (0010 §3.2, §4.2; plan 0075 D17). Spec 0010 OQ1 keeps the
  question of the estimator library open for the owner.
- 2026-11-29: Removed the plan 0070 phase A prototype
  (`prototypes/tauri-leptos/`, Tauri 2 + Leptos; git history keeps it),
  its workspace exclusion and navigation entry, and stale comments that
  still named the Dioxus renderer.
- 2026-11-29: Files on an item are easier to manage (plan 0075 D13/D14;
  0009 §1.8). Each FILES shelf tile has its own menu button (also a
  right-click or long press): its name and size, Open, Save a copy… and
  Remove…, whose confirmation names the file and says "Remove". The
  shelf shows the count; the hidden "Manage" link is gone. Where there is
  a system file dialog, "Choose a file…" and "Save a copy…" open it at
  once. The Attachments screen is now "Files": each file with its icon,
  type and readable size and labeled Open, Save a copy… and Remove
  buttons, beside it on a wide pane, under its name on a narrow one and
  three across on a phone. Images, audio and video tiles get their own
  icons; notices say "File added/saved/removed."
- 2026-11-29: Fixed: a popover menu near the window's foot (such as the
  FILES "Add" menu) was cut off. Menus now open above their control when
  there is no room below, align to its right edge near the pane's right
  edge, and scroll inside when neither side fits.
- 2026-11-29: A recording plays in the capture sheet's review before it is
  saved (plan 0075 D12; 0003 §6.5, 0009 §1.9): video over the stage, audio
  as a card, both with the viewer's controls. It plays from Rust's sealed
  memory through its own random route on the media scheme, like a preview,
  revoked when the review ends.
- 2026-11-29: In-app photo, video and audio capture (plan 0075; owner
  request; specs 0003 §6.5, 0008 §1.2/§4, 0009 §1.9). An item's FILES
  shelf "Add" menu and its Files screen open the app's own camera
  sheet (the same on desktop and phone): live viewfinder, Photo · Video ·
  Audio, shutter, camera switch, timer and levels, review with Retake or
  Save and an editable name. Nothing touches a file before it is encrypted
  into the vault: recordings are encoded with WebCodecs in the page and
  sent to Rust as they are produced (no `MediaRecorder`, no blobs), Rust
  keeps them sealed in memory (new `qv_crypto::SealedBuffer`:
  XChaCha20-Poly1305 blocks under a key in locked memory) and writes a
  progressive MP4/M4A (or the JPEG) as an ordinary attachment. The webview
  gets the camera or microphone only while a sheet is open for that kind
  (Linux WebKit permission handler, WebView2 permission event, Android
  activity with its runtime permission). Capture data reaches Rust as a
  bounded binary body of the one command (`QVC1`). Bounds: photo 32 MiB,
  recording 512 MiB. With WebKitGTK's compositing turned off, video is not
  offered (the engine can freeze; WEBKIT.md W14–W16 record the findings).
  Android asks for RECORD_AUDIO (and has MODIFY_AUDIO_SETTINGS) only when
  a sheet needs it. Phone, real-webcam and Windows checks are pending.
- 2026-11-29: Fixed: the vault strength meter shown while creating a vault
  (and changing the master password) was drawn as a 6 px clipped bar with a
  colored block for its label: it shared the class `.meter` with the
  Generator page's bar. It now has its own classes, stays in place with an
  empty bar before typing, and updates without moving the fields below
  (0010 §4.2). The Generator's bar is back to its own spacing.
- 2026-11-29: Fixed: on the phone, a password field's extras
  ("Generated", reveal, "Change", card checks) overflowed the field and a
  revealed password spilled over the next row. The status now sits as a
  chip in the label line above the field on the phone; the value shrinks
  or wraps and the field grows instead of overlapping.
- 2026-11-22: README updated for the released state. It drops the pre-1.0
  warning and badge for an audit warning and a release badge, adds a
  release download table and the Android autofill re-selection note,
  describes 1.2's two-factor setup, fingerprint unlock for each vault and
  no-socket app, points to the release records for security status, and
  marks phases 1–3 as released.

## 1.2.1 — 2026-11-21

- 2026-11-21: Version 1.2.1 (release notes: `docs/release-notes/1.2.1.md`),
  the first published 1.2 release: 1.2.0 was tagged but its release build
  failed, so it was never published. 1.2.1 is 1.2.0 plus the fix below;
  its notes cover everything since 1.1.1. Android version code 10201.
- 2026-11-21: Fixed: the release APK build failed in Android lint's
  release pass (`lintVitalAnalyzeUniversalRelease`): lifecycle 2.10.0's
  `NullSafeMutableLiveData` check crashes under AGP 8.7.0's lint. That one
  check is disabled (the app uses no LiveData); debug builds never ran it.

## 1.2.0 — 2026-11-21 (tagged, not published)

- 2026-11-21: Version 1.2.0 (release notes: `docs/release-notes/1.2.0.md`),
  prepared on 2026-11-18 and not tagged then; it also carries plans
  0072–0074 and the fixes below. Its release build failed (see 1.2.1).
- 2026-11-21: Fixed (owner report): the "Copied · clears in …" notice,
  and other notices or the sync receipt, covered an open menu, such as a
  row's copy menu on the phone. While a menu is open it stays on top.
- 2026-11-20: Fixed (owner report, plan 0074): a correct master password
  could fail with an error right after switching vaults on the phone, until
  the app was restarted. The locked screen and the vault cards checked
  each vault's fingerprint unlock by opening its file on every refresh,
  which holds the file's lock; an unlock starting at that moment found the
  file taken. The vault ID and key generation are now read once per file
  version. The locked screen's button again says "Unlock with screen
  lock" for a vault set up with the screen lock.
- 2026-11-20: Fingerprint unlock per vault (plan 0074, owner report). Each
  vault on a phone can have its own fingerprint (or screen-lock) unlock, up
  to 16, instead of one per device: turning it on for one no longer turns
  it off for another. Each has its own key, seven-day limit and three
  failed attempts; turning it off, a password change or removing the vault
  from the list ends only that vault's. A restart of the phone still ends
  them all. Settings shows only this vault's state (the "on for another
  vault" banner and move button are gone), and "turned off" is remembered
  per vault in the vault list instead of the preferences file. The
  quick-unlock state file moves to version 2 and still reads version 1, so
  an existing enrollment survives the update. Specs 0002 §5.1, §5.4 and
  0009 §1.8 amended.
- 2026-11-20: Fixed (owner reports): a list row's menu (right click, or a
  card's copy menu) near the end of the list opened below the visible list;
  it now opens above the row when there is no room below, and scrolls when
  neither side fits. Revealing an empty protected value (an empty password)
  kept showing the mask as if still hidden; it now shows empty, in the
  entry view and the editor. The two-factor "More options" choices show the
  pointer cursor and a hover state.
- 2026-11-20: A list row's right-click menu, and a row's copy menu, copy
  the entry's current two-factor code ("Copy “Two-factor code”"); a code
  field that cannot make codes is not listed. Spec 0009 §1.8 amended
  (owner request).
- 2026-11-20: Two-factor codes you can find (plan 0073). Logins have a
  "Two-factor code" row with "Set up", which opens a sheet: scan the site's
  QR code (Android), or enter the setup key as the site prints it (spaces,
  dashes, any case) or paste an `otpauth://` link. Once the input is valid
  the sheet shows the current code, which sites ask for to finish setup;
  "More options" covers digits, period and algorithm. A pasted
  `otpauth://` link in "What are you saving?" starts a login named after the
  site, with the account as username. "Add a field" opens the same sheet for
  a code instead of an empty field. The entry view shows the current code
  without a reveal, grouped ("123 456"), with a ring for its own period;
  the setup key never shows. Codes are stored as before (a key becomes
  `otpauth://totp/?secret=KEY`; no format change). Specs 0003 §5.4, 0008
  §4.3 and 0009 §1.8 amended. Fixed: the live master-password strength
  (plan 0072) never updated in the app, because the page's typing-pause
  timer could not reach the bridge.
- 2026-11-19: Owner feedback batch (plan 0072). Lists (items, trash,
  conflicts) scroll as one list: the next page loads as the end comes into
  view, up to 1,024 rows at once; beyond that "Show more" and "Back to the
  start" replace Previous/Next, and an edit keeps the rows on screen. The
  new master password shows its strength (label, bits, bar) while you type,
  rated in Rust once typing pauses; the weak-password confirmation is
  unchanged, and the Settings password field no longer runs the estimate on
  every keystroke. The join and sync code fields have Show/Hide. Scanning a
  join code on a new install opens the protection review and joins once it
  is acknowledged. Toasts and the sync receipt fade out. The item editor's
  group chip shows the group's own color. Fixed: images over 64 KiB opened
  to an empty viewer (1.2.0; the media scheme answers 64 KiB per request and
  an image asks only once), so the viewer now reads images in ranges into a
  blob, up to 64 MB. Desktop video: a jump to an unbuffered position (for
  example the end, after a replay) appends there in the same stream instead
  of rebuilding it, so the picture no longer blanks. Specs 0003 §6.4, 0004
  §7.4, 0009, 0010 §4.2, 0014 §6.3–§6.4 amended; WEBKIT.md W4 and W5
  updated. Fixed: Settings said fingerprint unlock was on in every vault
  while the phone's one enrollment belongs to a single vault; another
  vault's Settings now names the vault that has it and offers to move it
  here (0009 §1.8 amended).

- 2026-11-18: The app moves from Dioxus to Tauri 2 with a Leptos page in
  WebAssembly (plan 0071), on Linux, Windows and Android. Nothing listens on
  a socket any more: Rust builds every screen as a frame, the page renders it
  and sends typed actions back through one bounded command (64 KiB, strict
  decoding), handles reach the page only as random references cleared on
  lock, and previews stream over the in-process `qvmedia` scheme (64 KiB per
  response). The screens, classes and ids are the same, so the look, the
  keyboard shortcuts and `app.css`/`app.js`/`player.js` carry over. New
  crates `qv-ui-api` (the protocol) and `qv-ui` (the page, built by
  `crates/qv-ui/build.sh`). The Linux webview keeps the old hardening
  (editing-only context menu, no permission/file/auth prompts, no web
  storage, page cache, developer extras or element full screen) and is
  incognito; previews, harnesses and tests keep the webview's folder out of
  the user's home. Android uses Tauri's project in `crates/qv-app/gen/android`
  with the same activity, autofill service, tests, signing and version-code
  rule; its classes moved from `dev.dioxus.main` to `org.quickvault.app`, so
  after updating from 1.1.1 select QuickVault as the autofill service again
  (Android turns it off because the service's name changed). The Windows build gets an `.ico` and swallows browser
  shortcuts (reload, find, print). The vendored `third-party/dioxus-desktop`,
  the Dioxus CLI and `Dioxus.toml` are gone; the SPDX checker now rejects any
  vendored source. Specs 0003 §6.4, 0008 §1.1/§4, 0009 (table, §1.8, §4,
  §6) and 0012 §1 were amended; see their changelogs. CI builds the page
  (pinned wasm-bindgen-cli 0.2.129), lints it for wasm32 and packages Android
  with tauri-cli 2.12.4. Dependency record:
  `plans/0071-tauri-leptos-migration/DEPENDENCIES.md` (exact licence
  exceptions, two unmaintained-crate advisories with reasons, 204 new vet
  exemptions as audit debt).
- 2026-11-17: Plan 0070 phase A prototype in `prototypes/tauri-leptos/`, a
  separate workspace outside the product (its own lockfile; the product
  workspace excludes `prototypes`). One bounded command, opaque references,
  lock generations and an in-process `qvmedia` media scheme; on Linux it
  passes its tests, the CSP probe and the no-listening-socket check, and
  plays every media sample through `player.js`. The Android APK awaits the
  owner's phone checklist (`plans/0070-tauri-leptos-ui/VALIDATION.md`).
  New WEBKIT.md entry W13: media elements cannot load a custom URI scheme.
- 2026-11-17: Owner decision to move the app UI from the Dioxus renderer
  (screen updates over a loopback websocket) to Tauri 2 with a Leptos
  frontend, fully in process with no listening sockets (0009 §6). Plan 0070
  starts with a prototype on the Android phone and Linux; Dioxus stays the
  shipped UI until the migration completes.

## 1.1.1 — 2026-11-17

- 2026-11-17: Version 1.1.1 (release notes: `docs/release-notes/1.1.1.md`).
- 2026-11-17: Owner phone report (plan 0069). Android APKs now carry an
  increasing version code from the workspace version (1.0.0 and 1.1.0 both
  shipped as code 1, so installers refused the update). Switching to
  another app no longer locks the vault: it locks once the inactivity time
  runs out, now 5 minutes instead of 1; screen lock, and a phone that slept
  meanwhile, still lock at once. Text fields accept paste again (Android's
  long-press Paste; on Linux a right-click menu with Paste, Delete and
  Select All), and plain fields being edited allow copy and cut. Groups are
  listed by name. Copying an empty field says "Nothing to copy" instead of
  claiming the clipboard is missing; a clipboard replaced by another copy
  is reported as such, and other copy failures say to try again. Fix the
  screen freezing (taps doing nothing) after leaving and quickly returning
  to the app: update batches are now numbered, so one resent after its
  connection dropped while the app was in the background is applied once
  and acknowledged on its own connection (vendored dioxus-desktop).

## 1.1.0 — 2026-11-17

- 2026-11-17: Version 1.1.0 (release notes: `docs/release-notes/1.1.0.md`).
- 2026-11-17: Phone UI polish (plan 0068). The quick-unlock settings show
  what is on, a real "Turn off" button and the other policy behind the
  master password, with no "turn on again"; phone buttons wrap instead of
  running off the screen. The vault sheet lists its actions one per row.
  The create wizard no longer shows Android's private folder (which made it
  wider than the screen), and the locked screen's glow no longer scrolls
  sideways. Settings name the screen-lock policy and hide Android's private
  paths. A scan panel now always closes with its scan, Cancel closes it at
  once, and a redraw lost while the screen was still is retried.
  Second owner batch: notices such as "Saved" go away by themselves (4–12 s
  by length, 8 s with Undo; errors stay); the hide button shows a crossed
  eye inside its countdown ring; the weak-password choices stack aligned on
  phones; the move dialog says which group has no subgroups.
- 2026-11-17: Fix Windows desktop startup rejecting WebView2's mapped app
  URL and leaving the window hidden. Navigation, IPC and media requests now
  use the exact platform origin; add Windows CI boundary regressions (plan 0067).
- 2026-11-16: Add a separate Alpine Edge release APK and label the stable
  package for Alpine 3.22 (plan 0066). Each Alpine matrix build must install
  its package and pass CLI/loader checks in a clean matching container before
  upload. Correct the 1.0.0 record's overbroad Alpine compatibility claim.

## 1.0.0 — 2026-11-16

- 2026-11-16: Fix Alpine release packaging: install the throwaway public
  signing key inside the disposable build container before abuild indexes
  the package. Downloads still install with `--allow-untrusted`.
- 2026-11-16: Fix Debian release packaging: include the required Architecture
  field when resolving runtime dependencies, show dependency-tool diagnostics
  and stop immediately if resolution fails.
- 2026-11-16: Fix a race in the clipboard replacement test: wait for the
  first background hold before copying its replacement, retaining the value,
  replacement-cancellation and lock-cancellation checks.
- 2026-11-16: Make extended fuzz campaigns manual-only, removing the weekly
  schedule. Run `fuzz-extended` through GitHub Actions when needed; the short
  fuzz checks on pushes and pull requests continue as before.
- 2026-11-16: Complete the remaining 1.0 review repairs (plan 0065): compare
  full compaction ciphertext, interrupt its copy on lock/cancel and retain
  both Windows process locks; reject unsuitable picked files at their SQLite
  header; isolate Android document streams by handle; serialize rotation's
  recovery copy with its source; keep biometric enrollment on transient storage
  errors; refresh remembered-view tags. Add snapshot replay/downgrade/crash and
  full-storage regressions, standalone golden-archive restore, frozen legacy
  and rotated vault fixtures, and Windows golden coverage.
- 2026-11-16: Finish older partial-review repairs: cancelled successful
  biometric prompts retain their attempt budget; Wayland pastes respect
  cancellation and the clipboard hold deadline and discard unused offers;
  Windows publishes clipboard history/cloud exclusion hints before plaintext.
  Windows compaction uses POSIX replacement while retaining both file locks.
- 2026-11-16: Review LAN/2 source and composition: share the initiator's
  deadline with local verification/commit, and make transfer progress
  accounting linear. Findings and review limits are in plan 0065's
  `LAN-REVIEW.md`; no independent security-audit claim.

The first release: offline vaults on Linux, Windows and Android, with
direct LAN sync. Release notes: `docs/release-notes/1.0.0.md`.

### Changed

- 2026-11-16: Fixes from the 1.0 fresh-context reviews of plans 0049, 0050,
  0059, 0060, 0063 and 0064:
  - on a nearly full disk, a save no longer deletes every snapshot without
    freeing anything; snapshots are pruned for room only when that can help
    (0007 §3.3);
  - a snapshot with a missing object no longer blocks every later save, or
    its own deletion;
  - automatic compaction gives way to a lock request;
  - one bad temporary file no longer stops the cleanup of the others;
  - after a failed import that discarded the staged file, the app no longer
    keeps it pending;
  - the per-device "last group" notes use canonical CBOR AAD and fixed-length
    sealing (0002 §3.3); the remembered group is forgotten once;
  - the golden tests also check what every record key means, and the hashes
    of the committed golden files;
  - spec 0015 now also registers the chunk, LAN-link and receipt layouts and
    the anchor, rotation and temporary file names.
- 2026-11-16: Version 1.0.0 (plan 0056 step 8): workspace and internal
  crate versions, both lockfiles.
- 2026-11-16: Vault formats frozen at 1.0 exactly as the development builds
  wrote them, so existing vaults open unchanged (owner decision, plan 0064).
  New spec 0015 registers every file constant, table and CBOR structure;
  golden vectors pin them: canonical encodings of every store structure and
  record kind, the worst-case manifest's length and hash, and a reference
  vault, anchor and archive that every later build must open unchanged
  (`crates/qv-store/tests/golden/`, `crates/qv-model/tests/golden/`). The
  crypto vectors are marked frozen and gain the `device-view` purpose key,
  checked against the independent Python derivation. Password-kdf/1 keeps
  Argon2id 256 MiB, t=3, p=4 without a measured phone run (0002 §1.3). `qv
  info` no longer labels the format "development".

- 2026-11-15: Releases (plan 0056): pushing a `v<version>` tag builds and
  publishes the Android APK, the Windows executables, a Debian package, an
  Alpine package and `SHA256SUMS` as a GitHub Release; pushes and pull
  requests only run tests and checks, with no artifacts. Artifacts are
  unsigned; the APK uses one stable project key kept as a CI secret, so each
  release installs over the last (0012 §3 amended).
- 2026-11-15: Groups on the phone, and the last group remembered (owner
  request, plan 0063). "All items" and every group show the vault's
  top-level groups as chips where the sidebar does not (phones, narrow
  windows); the current one is marked, and tapping it again shows all items.
  A "New group" chip creates a group there. Chips show each group's color,
  phones get the group actions menu (new subgroup, rename, color, move,
  delete), and Settings links to the trash, which phones could not reach. Unlocking a vault opens
  the group it last showed on this device. The app keeps that in a small
  `views` file, sealed under a new `device-view` key derived from the vault
  key, so the file names no vault and holds no readable vault data.
- 2026-11-15: Known WebKitGTK limits are tracked in `crates/qv-app/WEBKIT.md`
  (symptom, response, what to revisit on an engine or framework change),
  linked from the app README, `ARCHITECTURE.md` §6 and the AGENTS.md
  documentation duties (owner request).
- 2026-11-15: The audio preview's bars rest until you press Play and glide
  down when you pause, and the disc turns with the playback position: still
  while paused, easing after the slider while seeking (owner request, plan 0061). On Android they then follow the playing sound; on
  Linux and Windows they loop while playing. Known limit: WebKitGTK's Web
  Audio routing drops about a second of sound when it starts and adds
  silence after each pause, so Linux does not use it.
- 2026-11-15: Snapshots no longer have a fixed 1 GiB budget (owner request,
  plan 0060): they use whatever room the vault does not need, up to the
  16 GiB file cap. QuickVault keeps none of the disk in reserve; only when
  the disk is actually full do changes prune the oldest snapshots so their
  space inside the vault file is reused. When a change is saved without its
  snapshot for lack of room, the app says so and the CLI warning names the
  numbers; a save that fails because the disk is full now points to
  deleting snapshots and compacting. Age (30 days) and count (48) are
  unchanged.
- 2026-11-15: Snapshots can be deleted one at a time or all at once (app
  Snapshots page, `qv snapshot rm <id>… | --all`), after a confirmation.
- 2026-11-15: The vault file now gives disk space back (plan 0060). Deleting
  data used to leave free space inside the file that only later data could
  reuse; compaction rewrites the file without it. It runs by itself after a
  change leaves at least 32 MiB and a quarter of the file free, and on
  request (Settings → Storage → "Compact now", `qv compact`), which also show
  the file size, the space that can be freed, what snapshots use and the
  device's free space.
- 2026-11-15: Much larger vaults and files (owner request, plan 0059): one
  attachment can be up to 2 GiB (was 10 MiB) and a vault can hold up to
  8 GiB of data (was 1 GiB). Attachment chunks are counted apart from the
  250,000 record versions, the vault file may reach 16 GiB, and LAN sync
  accepts the larger totals. Attaching a file over 256 MiB asks first, and a
  LAN sync that receives over 256 MiB shows its size and progress.
- 2026-11-15: Snapshots now live inside the vault and share its data
  (plan 0059). A snapshot keeps only the vault's past manifest and whatever
  has changed since, instead of a full copy of the vault; at most one is
  taken per hour while you make changes (none when nothing changed, none on
  a read), plus one before archive merges and other automatic merges.
  Budgets are 48 snapshots, 30 days and 1 GiB of snapshot-only data.
  Snapshots no longer protect against losing the vault file itself, so an
  exported archive is the backup. Snapshot files written before stay listed
  and restorable until they age out. Vault files are upgraded to schema
  `0x7FFF0005` by their first commit that keeps a snapshot; update every
  device, because older builds refuse an upgraded file.
- 2026-11-15: Emptying the trash, deleting permanently, removing an
  attachment and purging history no longer copy the whole vault first (the
  trash is the safety net). They also delete the snapshots that still hold
  the deleted data, unless you choose "Keep in snapshots" (CLI
  `--keep-snapshots`); the confirmation says how many there are. `qv merge`
  loses `--allow-over-budget`, and accepting a recovery baseline no longer
  asks about snapshot space.
- 2026-11-15: On Linux, MP4 previews stream from the vault in pieces around
  the playback position instead of loading the whole file, so large videos
  use bounded memory. Other audio and video over 256 MiB is not previewed on
  Linux (save a copy instead).
- 2026-11-14: The optional remote server (roadmap milestone 4) is not
  planned (owner decision). Its phases, specs 0005 §3/§5.2–5.6 and 0006 and
  the remote 0012 rows stay as Draft design records; 1.0 is the offline
  vault plus direct LAN sync on Linux, Android and Windows. Roadmap 0002,
  `ARCHITECTURE.md` §3/§6/§7, `README.md`, 0006 and 0009 §1.4 say so.
- 2026-11-14: The test suite is much faster (plan 0056). Test builds
  memoize full-profile Argon2id results by password, salt and profile
  (qv-crypto `test-kdf-limit`, now also enabled by qv-store's tests), so
  copies of a fixture vault run the real KDF once per test binary instead
  of once per unlock. Every distinct input still runs the full 256 MiB
  profile, assertions are unchanged, and `QV_TEST_KDF_JOBS` still defaults
  to one KDF at a time. qv-store's unit tests went from 335 s to 52 s and
  qv-core's from 168 s to 37 s; all test execution from about 16 to 5.5
  minutes.
- 2026-11-14: Repository cleanup and layout (plan 0056). Removed the phase
  1.9 Dioxus spike (`spikes/ui-feasibility/`, superseded by qv-app; in git
  history) and plan-local one-off harnesses; the three Android isolated-UID
  packagers are now one, `crates/qv-app/scripts/package-isolated-android.py`
  (`--baseline`, `--uid`); the plan 0053 performance harness moved to
  `scripts/perf/`; the logo files moved from the root to `docs/logo/`
  (`logo.svg`, `logo-small.svg`, `logo.png`); the 0012 offline matrix list
  moved from `tests/` to `scripts/matrix-offline.txt`.
- 2026-11-14: Focused fresh reviews for 1.0 (plan 0056): 0053 and 0055
  Reviewed (no blocking findings); partial reviews of the 0052 qv-win
  clipboard, the 0045 quick-unlock policy and the 0049 store import path
  record low-severity findings only. Remaining reviews are listed in plan
  0056 step 3.

- 2026-11-13: Release builds of the desktop app now compile. The vendored
  dioxus-desktop called developer-tools methods that exist only in debug
  builds; the calls are now debug-only (`third-party/README.md`, plan 0052).
- 2026-11-13: Test vector files (`crates/*/tests/vectors/*.txt`) keep LF
  line endings on every checkout (`.gitattributes`), so the LAN vector test
  passes on Windows; a LAN admission test probes the closed listener in
  parallel to stay inside its window there (plan 0052).
- 2026-11-13: Copying works on Wayland (plan 0055). Linux used only the X11
  clipboard through XWayland, which some compositors (for example
  wlroots-based ones) do not pass on to Wayland apps, so nothing was pasted
  while QuickVault reported a copy. The desktop app on a Wayland display now
  owns the clipboard through GTK; the CLI uses the Wayland data-control
  protocol (wlroots compositors, KDE) through a small bounded client with no
  new crate, and still falls back to X11 elsewhere (GNOME). The 20-second
  clear-if-unchanged rule and replacement reporting are unchanged. Specs
  0008 §3 and 0011 §3.6 are amended.
- 2026-11-13: New logo (plan 0054): a vault door with two hinges whose
  cut-out combination dial forms a Q, on the same charcoal tile and mint.
  `LOGO-small.svg` is its heavier cut for 32 px and below (used in the
  title bar). The window icon, in-app logo and Android launcher icon use
  it.
- 2026-11-13: Tests run one Argon2id unlock at a time by default
  (`QV_TEST_KDF_JOBS` default 1, was half the CPUs up to 4), so a local
  test run no longer stalls the machine. Set the variable higher for speed.
- 2026-11-13: App polish (plan 0054). Choosing a sidebar item, tab, chip
  or segment now animates: the old highlight fades out, the new one fades
  in with an accent edge bar and a small icon pop; the selection tick pops
  in. List rows, the entry header and the command bar show the item's type
  glyph (login, note, card, Wi-Fi) instead of its initial; *Other* items
  keep the initial. Attachment cards use a soft corner glow instead of the
  large circle. Starting a selection no longer makes every row taller, or
  shifts the list down on desktop.
  The title bar's search label no longer wraps in a narrow window.
  List tiles grow on hover, so opening an item does not move its tile.
  Opening an image preview no longer zooms the dark backdrop (it fades in)
  or flashes the UI; item sub-pages (attachments, history) have a Back link
  on desktop; copying shows only the countdown toast.
  Quick actions no longer dim every button for a moment.
  The key icon is redrawn; its old outline was malformed.
- 2026-11-13: The app redraws as soon as a list page or an action finishes,
  instead of on its next 200 ms check. Choosing a group or an item type no
  longer waits up to 200 ms (about 100 ms on average) for rows that are
  already loaded (plan 0053 step 9).
- 2026-11-13: Large vaults are much faster (plan 0053). Host measurements on
  a 180-entry vault with 135 MiB of searchable text:
  - a complete search drops from 16.1 s to 0.40 s, and listing every item
    from 16.3 s to 0.35 s;
  - type counts drop from 180 ms to 2 ms;
  - unlock drops from 1.9 s to 1.3 s, and from 3.6 s to 1.7 s at 50,000
    records;
  - bulk changes (batch icon, move, trash and restore, deleting a group)
    grow memory by about 4 MiB instead of 146 MiB.

  How: unlock decodes each item once; paged views keep short labels
  resident and never evict for a scan; searches remember which records
  matched (record IDs only, in memory) so later pages and longer queries
  rescan less; bulk changes stage one item at a time in the same single
  transaction. Results, ordering, budgets and formats are unchanged; specs
  0004 §7.2/§7.3 and 0008 §2/§6 are amended. Phone measurements are pending.
- 2026-11-13: Tests build at `opt-level = 2` (`[profile.test]`), with
  debug assertions and overflow checks still on. The large-vault test drops
  from about 21 minutes to 33 seconds locally; CI test jobs had taken over
  an hour.
- 2026-11-12: Roadmap: Windows support (now milestone 3, phase 3.1) comes
  before the optional remote server (now milestone 4, phases 4.1–4.9).
- 2026-11-11: The app's item list no longer blanks and reloads when a type,
  group or filter is chosen: the previous rows stay until the new page is
  ready. The sidebar always lists Logins, Cards, Wi-Fi, Notes and Other;
  non-standard types count as Other, and "Something else" is now "Other"
  (plan 0051).
- 2026-11-11: Implement Android vault-file selection through the system picker
  with explicit private-copy/baseline consent, bounded ciphertext staging,
  complete authentication and verified fresh-local publication. Password retries
  retain the selected candidate; collisions never overwrite a vault, and lock
  cancellation cannot reopen a session. Shared vault switchers expose the open
  action; Linux continues opening selected files in place. Host large-text and
  >99%-ciphertext-budget imports pass. Device qualification and fresh review
  remain tracked in plan 0049.

- 2026-11-10: Enforce verified recovery copies inside core for destructive
  operations and protect recovery pins/temporary producers across processes.
  Preserve SQLite locks during cleanup and tolerate verified snapshot completion
  races. Stream authenticated audio/video/image previews through bounded protected
  buffers; defer expensive image decoding until explicitly loaded. Desktop
  playback/seeking/revocation pass; Android media packaging is ready but device
  qualification remains open. Align fuzz dependency resolution, document actual
  audit debt and remove the maintained desktop build's ambient Bun invocation.
  Plan0050 records all fifteen implementation dispositions and validation limits.

- 2026-11-09: Begin owner-authorized plan 0050 for all remaining assessment
  repairs, with correctness delegated, functional media and bounded/on-demand
  preview memory. Require non-mutating vault identification before SQLite
  journal-changing hardening, explicit saved/anchor-pending and capacity
  outcomes, independent-anchor warnings and damaged-anchor recovery guidance.
  Bound admitted clock unions including the local resolver; restore trash by
  deletion-operation IDs. Report clipboard replacement before confirmed
  delivery and show dangerous bidi/invisible controls without altering edited
  values. Other repairs and final validation remain in progress.

- 2026-11-09: Plan 0049 for Android's missing vault-file picker without a
  manual path box. Propose bounded, authenticated import to a fresh private
  local replica; copy versus in-place semantics and their spec amendments await
  owner approval after the current validation checkpoint is committed.

- 2026-11-09: Continue plan 0048 on the attended phone: isolated native
  input/lifecycle and QR boundary checks pass; a Class3 keystore repeat passes
  after an unresolved initial seal failure. Owner reports no fingerprint
  flicker during that repeat. Verify the exact regular Android UI omits the
  validation-only vault-path field; remove temporary test packages afterward.
  Record the missing Android external-vault picker flow. Retain incomplete
  device and independent-review gates.

- 2026-11-09: Execute the local validation work in plan 0048: prepare a pinned
  LAN/2 independent-review package and dependency-debt inventory; benchmark the
  final dependency tree on Linux and the connected Android test phone, including an
  actually populated near-1-GiB vault. Record paged-search and atomic-mutation
  memory costs with reproducible disposable harnesses. Retain the failed app UI
  run and owner-observed fingerprint flicker; prepare a separate-UID validation
  package after finding automatic unlock could race the ordinary test runner.
  Full app/device qualification, independent review and release remain open.

- 2026-11-09: Harden public password-slot serialization: newly installed slots
  and self-contained backup descriptors omit encrypted record extensions, while
  encrypted records preserve them. Restore and LAN staging compare public
  projections. Add authenticated move/copy regressions. Replace aggregate text
  eligibility with a bounded evictable cache, snapshot-bound pages and streamed
  app/CLI consumers; a stock67.5 MiB searchable-text fixture exercises normal
  open/edit/search/archive/restore/rotation, both LAN enrollment methods and
  synthetic quick unlock. Implement credential-authenticated
  LAN enrollment with password entry on both devices or independent recovery
  words, final-key confirmation before grant, one admitted connection, absolute
  deadlines and verified publication without retaining the typed password. Old
  LAN peers are incompatible; vault/archive formats stay unchanged. Clear spent
  codes, reject stale UI answers and report disclosure/publication after cancel
  or lock. Final local validation/review pass; D12 and physical device qualification
  remain release gates, tracked in follow-up0048. The cache ceiling is not a total
  memory ceiling; bulk mutation preparation retains separate decoded payloads.
  Upgrade the bundled SQLite engine to3.54.1 via rusqlite0.41.0 to repair
  RUSTSEC-2026-0459, retaining hardening flags and exact development audit debt.

- 2026-11-09: Begin owner-approved plan 0047; amend requirements for ephemeral
  lan/2 credential authentication, one admitted connection and absolute deadlines,
  public-slot projection, cache-independent large-vault pages and authenticated
  move/copy policy. Implementation and readiness verification are in progress.

- 2026-11-08: Plan the three discussed assessment follow-ups in 0047: large-vault
  views without an aggregate text cap, documented move/copy policy, and LAN
  credential authentication with owner-selected ephemeral v4. LAN work is first;
  password enrollment takes the password on both devices, with no new stored
  verifier or storage-format migration. Planning only; update audit dispositions
  to distinguish selected directions from implemented repairs.

- 2026-11-08: Add exploratory LAN enrollment candidate v4: the password is
  typed on both devices, so no password-authentication state is stored and no
  storage format changes. Documentation only.

- 2026-11-08: Propose solutions to the LAN v3 design-review findings: explicit
  incompatible storage migration, a concrete authentication-KDF candidate,
  atomic grant authorization and an explicit disclosure boundary, retaining
  both final-key confirmation messages. Exploratory documentation only.

- 2026-11-08: Review exploratory LAN v3 and its proposed simplifications;
  request old-reader migration gates, authentication-KDF cost assessment and
  atomic grant authorization, and distinguish final traffic-key confirmation.
  Documentation only; no protocol or implementation change.

- 2026-11-08: Add a product-specific exploratory LAN enrollment construction
  and editable v3 diagram. It describes separate public-slot/secret-state
  serialization, one accepted connection, credential-bound record keys and
  grant verification before bulk transfer. No implementation or accepted-spec
  change; cryptographic composition review remains required.

- 2026-11-08: Record follow-up review of the exploratory LAN v2 diagram and
  analysis, with changes requested; clarify the diagram README's v1/v2 scope.
  No production protocol or code changes.

- 2026-11-08: Add the exploratory LAN credential-authentication sequence
  diagram beside plan 0046, with editable Mermaid source and SVG/PNG exports.
  It records a proposal for discussion, not an implemented or accepted protocol.
- 2026-11-08: Add an analysis of that diagram and a revised exploratory LAN
  join flow (password-gated VK grant), also not an accepted protocol.

- 2026-11-08: Initial security-assessment repairs (plan 0046): enforce the
  committed SQLite build flags despite ambient overrides; fail the SPDX check
  when source listing fails and describe its vendor check as identity metadata,
  not source provenance; share LAN endpoint classification (including mapped
  IPv4 and link-local rejection); let typed addresses replace scanned hints;
  keep CLI terminal input un-echoed through command exit and flush type-ahead
  before returning to the shell. Correct the LAN key-schedule, X-Wing rejection,
  library memory-residual, `verify` anchor and healthy-source restore docs.
  The 64 MiB index budget, parent-directory policy and active LAN window policy
  remain unchanged pending owner discussion. Other assessment work is tracked
  in the plan's finding ledger; this batch does not close the whole assessment.

- 2026-11-07: Owner feedback (plan 0045; specs 0002 §5.4, 0009 §1.8):
  - Android: fingerprint unlock comes first. After you unlock with your
    master password, the app asks the system to turn it on; then the locked
    screen opens the fingerprint prompt by itself when the app starts or
    returns. Dismissing it leaves the password field ready. It now survives
    app restarts until the phone restarts (or seven days, three failed
    attempts, a password change). Dismissing the prompt no longer counts as
    a failed attempt or turns quick unlock off, and a finger that doesn't
    match lets you try again.
  - App: device protection is shown as a level (Maximum, High, Medium, Low,
    Very low) with what is not confirmed, instead of "Reduced". Android now
    reads the phone's encryption status, so a phone with file-based
    encryption that launched with Android 11 or later shows Maximum.
  - Android: hold an item to start selecting (no Select button there).
  - App: conflicted items link to the comparison ("Compare and resolve"),
    and item lists show how many items have conflicts with a Resolve link.
  - Android: Back no longer leaves the last opened item highlighted.
  - App: the item list fades in when you return from a tool page.
  - App: the Devices page has two clear choices, "Show a code" and "Scan a
    code" (or "Type a code").
  - App: Devices is now called Sync. The Sync page, the code window and a
    running sync show which vault is synced (with Change on the page).
    "Type a code instead" is a proper button.
  - Android: returning to the app never shows the vault from before it
    locked; the fingerprint prompt opens only once the locked screen is
    shown.
  - App: the screen no longer stops responding after the app was in the
    background (neither fingerprint nor password worked). The internal
    page link timed out while Android paused the page.
  - Tests: a qv-cli test no longer fails intermittently when another test
    is starting a `qv` process at the same moment.
  - Android: switch vaults without closing the app. Tap the vault's tile at
    the top right of the item list, or hold the Vault tab, for a sheet of vault cards:
    lock the open one, open another (its fingerprint prompt appears at
    once if it has one), create a new vault or join a device.
- 2026-11-07: Owner feedback batch (plan 0044; specs 0003 §6.4, 0009 §1.8):
  - Linux app: the system file chooser opens again. xdg-desktop-portal
    refused the hardened (non-dumpable) app process, so every pick failed
    and path fields appeared; picks now go through a short-lived helper
    process that holds no vault data.
  - App: the locked screen no longer shows a "Vault file (full path)" field;
    a desktop without a file-chooser portal says so instead. Android hides
    the internal vault folder line.
  - App: right-click an item in the list for its menu (copy, color, move,
    select, trash). Select several items (Ctrl/⌘-click, Shift-click or the
    Select button) and trash, move or recolor them at once; batch trash has
    Undo. Each batch is one transaction. Escape (or Android Back) leaves the selection.
  - App: the sync result is a receipt docked at the bottom instead of a
    modal: up to date, or what this device received (each item opens), the
    other device's confirmation, and "Resolve now" for conflicts. A clean
    result closes by itself after 6 seconds; it no longer says "Syncing"
    when finished.
  - App: conflict resolution compares versions side by side, showing equal
    values once and only the differences as choices (including color,
    group and expiry); protected values are compared on the device.
  - App: attachments show as a shelf on the item page and open in a
    full-window viewer: images, audio, video and text, decrypted only into
    memory and never written to disk unless you save a copy. A click on the dark area around the content closes it.
  - Android: fingerprint quick unlock and autofill are on wherever the
    device supports them, instead of off until a device was validated
    (specs 0012 §3, 0009 §4.4). Devices without the required secure hardware
    keep password unlock.
  - Android: the app no longer draws under the status bar; the system bars
    follow the theme. Back goes back one level and closes the app only after
    a second Back at the top level.
  - App: quick vault operations (such as changing an item's color) no
    longer flash the whole window as busy; the busy state appears only if
    an operation takes longer than 300 ms.
  - App: no white focus ring around the window after unlocking; the reduced
    protection acknowledgement no longer reappears because of a transient
    lifecycle reading on Android.
- 2026-11-06: Owner follow-ups (plan 0043):
  - The command-line client is now `qv` instead of `qvault` (spec 0011
    §1.1). `QVAULT_PATH`, the config file and the `.qvault` extension are
    unchanged.
  - App: every section page fades in when you switch to it, not only the
    Generator. Keys on lone elements are ignored by Dioxus, so the page
    wrapper, the locked form (rebuilt on each new form epoch) and the entry
    editor (fresh per draft) now use one-item keyed lists.
  - App: the title bar's lock icon uses the dark ink colour on the green
    tile instead of grey.
  - App: the locked screen shows the protection chip only while a reduced
    protection status awaits acknowledgement; Settings → Security still
    shows the mode (spec 0009 §1.8).
  - App: the group form's color picker is styled like the rest of the
    app (it showed browser-default controls); the group menu has "Change
    color", and the form is titled "Edit group". Visible app text uses
    American spelling ("color", "Recognized").
  - App: the title bar's vault name opens a vault switcher (other vaults,
    create, join), and Settings has "Switch vault". Switching locks the
    open vault first and waits until an open form is saved or canceled
    (spec 0009 §1.8).
  - App: while you type a card number, the card preview shows the digits
    in their places instead of pushing them into the last group; when the
    field loses focus it shows only the last four again (spec 0009 §1.8).
  - App: the official logo (`LOGO.svg`) is the desktop window icon, the
    Android launcher icon (adaptive, with a monochrome layer), the title-bar
    mark, the first-run welcome image and the Settings → About header.
  - App: creating or saving an item without a title no longer wipes the
    password (or other protected value) you typed; the form stays as it
    was so you only add the title.
  - App: selecting an item no longer crashes when another item has the
    same title and first field; list rows are keyed by record ID.
  - Android: QR camera scanning is on in every APK by default instead of
    being disabled until device validation (spec 0009 §1.7, owner
    decision). `QV_APP_QR_CAMERA=0` builds a package without it.
- 2026-11-06: LAN sync without device links (spec 0014, accepted by the
  owner; plan 0042):
  - One device shows a one-use code (QR, or the 26-character code and an
    address) for up to 10 minutes. The other device scans or types it and
    syncs once. Both prove they hold this vault and key generation with
    proofs tied to that session; no comparison code is needed and nothing
    about the other device is stored.
  - A new device still compares the six-digit code on both screens before
    the vault key is sent.
  - Removed: linked devices, link names and removal, receive windows, the
    address-only QR and the separate session handshake. The `lan_link`
    table stays in the file format but is cleared at each save, so existing
    vaults keep opening.
  - CLI: `qvault lan open | sync | join` replace `lan pair`, `receive`,
    `links` and `unlink`.
  - App: Devices has "Show a code", "Scan a code" and "Type a code". A
    scanned code that names its address starts the sync or join at once;
    one without an address shows "Code from the QR code" and asks for the
    address. A camera frame without a readable code, or with two codes, is
    skipped instead of ending the scan.
  - Specs 0013, 0002, 0004, 0005, 0009, 0011 and 0012 amended. The new
    composition still needs the independent review before any LAN release.
- 2026-11-06: The lock screen again confirms a scanned pairing code and a
  cancelled key rotation. The 2.10a redesign had stopped showing both
  messages (plan 0040).
- 2026-11-06: Vault list (plan 0041, owner follow-up to 2.10a):
  - Create a vault with just a name. It is saved as `<name>.qvault` in a
    default folder: `~/.local/share/quickvault/vaults` on Linux (changeable),
    or the app's private folder on Android.
  - The lock screen lists every vault by name, with its folder: the ones
    remembered and the ones found in the default folder. The most recent is
    selected.
  - "Open a vault file…" adds a vault where it is, without copying it.
  - A moved or deleted file is reported and can be removed from the list.
  - Settings shows the open vault's file and the folder for new vaults.
  - A vault has one name, the one stored and synced inside it; renaming it
    in Settings renames it everywhere. The lock screen shows a copy kept in
    a bounded private `vault-list` file. Files are never renamed; a vault
    not yet opened on this device shows its file name.
  - An existing vault in the old private folder stays listed in place. It
    shows as "main" until it is next unlocked, then by its name.
  - No vault, crypto, storage-format, protocol or sync change.

- 2026-11-05: New app UI (roadmap 2.10a, plan 0040), built from the
  prototype the owner approved after rejecting the 2026-11-04 restyle. One
  shared UI for desktop and phone:
  - the desktop window draws its own title bar (drag, double-click, window
    buttons, edge resize; no OS decorations);
  - dark by default, with an in-app theme switch (dark, light or system)
    stored in a small non-secret preferences file;
  - first-run welcome, vault menu, step-by-step creation and phrase
    confirmation;
  - "All items", type and group filters, quick copy from list rows,
    click-to-copy fields with reveal countdown rings, and in-place editing;
  - command bar (Ctrl K), Undo after moving an item to the trash;
  - generator with sliders and switches, pairing and sync dialogs, and grouped
    settings;
  - phone layout with large titles, bottom tabs, a floating New button and
    bottom sheets.

  Behaviour changes, specified in 0009 §1.8:
  - The reduced-protection acknowledgement is asked once per protection
    status and remembered, instead of a checkbox on every unlock.
  - Files are chosen through the system picker (Linux xdg-desktop-portal over
    the existing zbus; Android Storage Access Framework) instead of typed
    paths. A typed path remains only when no picker is available.

  Fixed during owner acceptance: the OS title bar was still shown; the shell
  could become unclickable after unlocking (`inert="false"`); fast typing
  dropped characters in edit forms; autofocus never applied; creating a
  second vault failed silently; accepting the protection notice did not
  continue; item and group colours changed while renaming (now from the
  record ID). The real-engine test driver now clicks only controls a real
  pointer could reach.

  New item editor, from a prototype the owner approved:
  - A new item starts from one box, "What are you saving?". It recognises a
    website, a card number or a Wi‑Fi name on the device. A pasted card number
    goes straight into the protected card-number field.
  - Forms follow the type: a live card face for cards, a join card and
    security buttons for Wi‑Fi, and a plain page for notes. Untitled items
    take their title from the website, network name or card.
  - Field tools sit behind ⋯ (rename, hide or show the value, move, remove
    with Undo). One "Add a field" infers the kind from the name.
  - Saved protected values show "Saved · Change". The generator popover moves
    its value into the field without passing it through the page.
  - Wi‑Fi items can show a join QR code for 30 seconds.
  - Items and groups can be given a colour, stored as `hue:<0–11>` in the
    existing `icon` text (0003 §5.5).

  Also from owner testing:
  - Screens switch without the earlier ~0.5 s lag: the UI redraws right
    after each click, input or key press instead of on a 200 ms poll, and
    the fade-in is shorter.
  - The permanent "Automatic locking … unavailable" banner is gone. Where
    screen lock and sleep are not detected, the lock button carries a mark
    and Settings shows "Auto-lock: Idle only" (0009 §1.8).
  - Settings no longer claims that screen lock or sleep lock the vault when
    they don't.
  - Opening a new item, an edit or a group form no longer jumps the sidebar
    and list to an earlier group. Forms now record where they were opened,
    so Cancel and Save return there. Sidebar dots and command-bar results now
    show chosen colours.
  - An item's ⋯ menu and a group's actions menu open under their button
    instead of at a fixed spot.
  - The card number is visible while typed, grouped in fours (Amex 4-6-5).
    It is only called invalid once it is long enough to be complete.
  - Moving the mouse, scrolling or touching the window now counts as
    activity, so the 60-second lock no longer fires while you look around.

  No vault, crypto, storage-format, protocol or sync change (the colour is a
  value convention in an existing field). The webview policy is
  unchanged: the UI uses no inline styles. The real-engine and Android test
  drivers were rewritten for the new screens with the same checks.

- 2026-11-04: Phase 2.10b (plan 0039) passed its fresh-context review, which
  added a test that non-byte-mode QR codes are refused and fixed an
  intermittent qv-sync LAN test-harness race (test-only). Its remaining attended
  pairing/sync, offline and interruption checks move to the milestone-2
  evidence phase 2.11. They have not passed, and the camera stays disabled in
  ordinary packages until then. Phase 2.10a (plan 0040) has started: a design
  brief and mockups for an application look on desktop and phone, waiting for
  the owner's approval.

- 2026-11-03: Android QR device validation uses a bounded vendor-ROM-compatible
  activity launcher. Explicit validation-only modes exercise live camera
  frames/lifecycle/timeout and optical Join form filling. The native camera
  and optical Join checks pass on the connected Android 15 phone; remaining
  live pairing and offline two-device evidence is tracked in plan 0039.

- 2026-11-03: Owner moved remaining attended phase 2.10 testing to the end of
  QR phase 2.10b (plan 0039), authorizing implementation now. Device evidence
  and release gates remain pending. Added the Android QR camera profile in
  0009 §1.7.

- 2026-11-03: Repair phase 2.10 review findings (plan 0038): active LAN
  transfers and CLI pairing prompts respect window expiry; app questions and
  initiated operations retain inactivity locking. Local acceptance reports
  survive a subsequent lock, and app results retain completion errors beside
  committed outcomes. Fresh-context review now approves the repairs; the
  WebKit flow completes pairing through the real approval control and checks
  the joining core peer. The pinned-tool debug APK builds. The attended
  offline Linux/phone test remains pending before phase 2.10b.

### Added

- 2026-11-14: Plan 0056, the 1.0 readiness checklist: what is done, what an
  agent can still do, and the owner-only items (D12 reviewer, freeze
  go-ahead, signing keys, Windows CI and device runs).
- 2026-11-14: `crates/qv-app/scripts/package-linux.sh` builds an unsigned
  Linux release tarball (app, `qv`, desktop entry, icons, licence,
  SHA256SUMS and the tarball checksum) under `target/dist/`.
- 2026-11-14: Android release builds: `QV_APP_RELEASE=1` makes
  `build-android.sh` produce a non-debuggable `quickvault-release.apk`
  signed with the owner's keystore (`QV_ANDROID_KEYSTORE`,
  `QV_ANDROID_KEY_ALIAS`; apksigner asks for the password). The development
  APK stays debuggable and must never be published. `docs/RELEASE.md`
  describes the release procedure.

- 2026-11-14: A repository `README.md`: overview, features, build
  instructions, CLI and LAN sync examples, security design summary, crate
  map and project status, with Mermaid diagrams. Screenshots of the release
  desktop app at desktop and phone widths, in dark and light themes, are in
  `docs/images/`. They show a throwaway demo vault filled with made-up data.

- 2026-11-12: Windows support (roadmap 3.1, plan 0052), not yet validated
  for release:
  - `qv` and the desktop app build and run on Windows 10 22H2 and Windows 11
    (x86_64, WebView2).
  - Vault files, anchors, snapshots and state use owner-only ACLs, refuse
    symlinks and junctions, and are locked against a second process.
  - The app locks on screen lock, sleep and session disconnect; on Windows
    this monitoring is required.
  - The clipboard keeps copied values out of clipboard history and the cloud
    clipboard, and clears them only while it still owns them.
  - The app uses the native open, save and folder dialogs.
  - `qv` prompts without echo in the console.
  - LAN sync windows listen on IPv4 as well as IPv6 on one port; Windows
    `[::]` sockets are IPv6-only (2026-11-13, found by the first CI run).
  - Quick unlock is not available on Windows.
  - Data lives in `%LOCALAPPDATA%\QuickVault`; the CLI config is
    `%APPDATA%\QuickVault\config.toml`.
  - A new `qv-win` crate holds every Win32 call. It is the only crate that
    uses `unsafe`.
  - CI gains a Windows job that runs the gates and builds an unsigned
    release zip with checksums.
  - Spec 0009 §5.1 describes the Windows profile.
  - The release checklist is in `plans/0052-windows-platform/WINDOWS-GATES.md`.

- 2026-11-03: LAN QR display and Android camera scanning (roadmap 2.10b,
  plan 0039). The shared app shows binary pairing and address-only Receive
  codes. Scans fill the appropriate current form through strict core
  validation; Join/Link/Sync and comparison-code approval remain explicit.
  Android Camera2 keeps a bounded preview in memory, with action-only camera
  permission and cleanup on cancellation/expiry/lock/pause. Manual entry works
  without a camera; ordinary packages keep scanning gated until device
  validation, with an explicitly marked validation APK available. Remaining
  2.10 and QR device testing is combined at the end of 0039, owner-deferred.
  Added decoder fuzzing, form/cleanup regressions, synthetic QR pairing/link/
  sync coverage, Android adapter instrumentation and package checks. New exact
  QR dependency pins and their unaudited supply-chain debt are recorded.

- 2026-11-03: LAN sync (roadmap 2.10, plan 0038; spec 0013 §5, §7, §8).
  - Linked devices sync directly on the local network, with no account,
    server or Internet access. One device opens a receive window; the other
    starts a round with the link the user chose. Both merge the other's
    state through the archive acceptance path and commit locally. Local
    acceptance, conflicts and the other device's receipt are reported
    separately. A round with nothing new commits nothing, and retries are
    idempotent. Link-mode pairing now ends with one sync round.
  - **CLI:** `qvault lan pair|join|receive|sync|links|unlink` (0011 *LAN
    command contracts*). The pairing code is typed at a hidden prompt and
    shown only on the alternate screen. New exit code 10: LAN peer
    unavailable.
  - **App:** a Devices screen (links, pairing, link an existing copy,
    receive, sync, remove) and a Join mode on the locked screen for new
    devices. Comparison codes, the vault name and the master password are
    asked while the operation waits. Cancel and lock end every window and
    prompt.
  - This device's addresses come from route probes, with no new
    dependency. DNS-SD discovery stays deferred. Rendering and camera
    scanning of the QR codes move to roadmap 2.10b; until then the code and
    address are typed.
  - Spec amendments: 0013 §8.5 (address-only receive-window code), §5.1
    (one link per attempt), §7.4 (`Want` bounds); 0011 LAN commands and
    exit code 10.
  - **Fixed during the phase:** a cancel or lock took effect only while
    socket I/O blocked, so a fast round could finish after it. It now
    applies before every frame.
  - Development vectors cover the session handshake and the address code.
    The fuzz targets cover the new decoders. No independent protocol review
    yet (D12); no LAN release.
  - The review of phase 2.9 (plan 0037) made new-device join apply the
    platform and anchor-location checks of vault creation before pairing.

- 2026-11-02: LAN pairing (roadmap 2.9, plan 0037; spec 0013 §4, §8–10, §12).
  - An unlocked vault can open a time-limited pairing window that shows a
    QR payload or a 26-character code. A second device then joins:
    - **new device:** receive, fully verify, confirm and password-check the
      vault, then create it at a new path;
    - **link mode:** an existing copy of the same vault.

    Both sides keep a pairwise link key bound to the vault's key generation,
    after comparing a six-digit code.
  - Links are local:
    - each one can be listed and removed;
    - no peer address is remembered (there is no device identity to
      remember it for); each pairing or sync gets the address from a QR or
      the user;
    - rotation, restore and archives carry none;
    - planted-back or modified link rows are detected on open.
  - Windows accept one session at a time and close after 16 failed attempts,
    a second valid hello (the code may have been observed), their time limit,
    a lock or a cancel. Nothing is sent to an unauthenticated peer.
  - Not yet: discovery (DNS-SD), sync sessions, the CLI and the app (roadmap
    2.10). No independent protocol review yet (D12); no LAN release.
  - **Development format change:** vault files move to schema/header
    `0x7FFF0004` (new `lan_link` table, local-head key 8).
    Older development vaults are refused, with no migration (pre-1.0).
  - Spec clarifications (0013 §1.3, §7.1, §8.3; 0004 §2.4), development
    interoperability vectors with an independent Python check, and the new
    `lan_oob` fuzz target. The `lan_message` target covers the typed
    decoders.
  - The review of phase 2.8 (plan 0036) made oversized frames close the
    connection without a wire error code.

- 2026-11-02: LAN protocol foundation (roadmap 2.8, plan 0036).
  - New `qv-protocol` crate: bounded `u32` frames (4096 bytes before the
    session keys, 1,052,672 after), checked before allocation and read without
    read-ahead. It also has the fail-closed `lan / 1` profile, feature and
    error-code registry, and an exact-shape canonical-CBOR message
    reader/writer for the 0013 wire labels.
  - `qv-crypto`: X-Wing draft-11 through `libcrux-kem` 0.0.10, checked against
    all draft-11 test vectors and with tests for missing halves, the ML-KEM
    key check and low-order X25519. It also has the 0013 §6 record layer:
    counter nonces, sequence AAD, poisoning on any failure and the 2³²
    limit.
  - New `lan_message` fuzz target in CI.
  - Supply chain:
    - two narrow `deny.toml` entries for libcrux verification-tooling crates
      that are never compiled (`bindgen` licence, `proc-macro-error2`
      advisory);
    - vet exemptions for the libcrux tree. No audit is claimed.
  - The hybrid signature moves to roadmap 3.3, its first consumer.
  - Review of phase 2.7 (plans 0034 and 0035) fixed four issues:
    - cold-start autofill handoffs were cancelled before the app's
      controller existed;
    - an empty login field failed the whole fill;
    - spec 0009 §4.4 now states the handoff lifetimes;
    - an Android-only Clippy cast lint in qv-store.

- 2026-11-02: Fixed an Android abort when QuickVault's activity was created a
  second time in a live process: after Back and reopen while the process was
  cached (likely with autofill), or on an in-place configuration change such
  as dark mode or font size (plan 0035). The Rust runtime starts once per
  process, so configuration changes are now handled in place. After the
  activity is destroyed, the app locks, Rust acknowledges and the process ends,
  so the next launch is fresh; this also means reopening needs the master
  password again. Android builds now reuse one `dist/android-project` copy
  instead of adding a new ~175 MB directory per build.

- 2026-11-02: Android autofill (roadmap 2.7, plan 0034), behind a device and
  browser validation gate (both allowlists empty). The thin service returns
  only a generic "Unlock QuickVault to fill" entry. A non-exported one-shot
  handoff opens the shared app, which requires unlock and an explicit choice
  (each conflicting version listed separately) and returns only the chosen
  login. Matching is exact: verified package plus full signer set (linked by an
  explicitly confirmed action), or an exact origin reported by an allowlisted
  browser. Titles, labels, URL substrings and custom schemes never match.
  Locking cancels a bound request. Spec 0009 §4.4 added (Draft, owner standing
  delegation); Digital Asset Links deferred. Quick unlock no longer holds its
  policy lock during the native prompt (0033 review finding). Device evidence
  is pending.

- 2026-11-02: Phase 2.6 implementation completed under the owner's closure
  decision (plan 0033). Remaining physical-device checks are recorded separately
  as prerequisites for device enablement; unvalidated hardware stays disabled.
  Fresh-context implementation review remains due.

- 2026-11-02: Physical Android testing found and repaired a CSP/bootstrap
  metadata read that could borrow the renderer's active edit RefCell and abort
  the app. Protocol connection metadata now uses its independent shared server
  location; a focused regression covers reads during rendering, and updated
  host engine tests pass. The earlier extended Android regression passed;
  authenticated Class 3 and device-credential adapter round trips and wrong-AAD
  rejection now pass on the connected phone. An explicit isolated validation
  build adds shared-app quick-unlock workflow tests. Enrollment-change
  invalidation and the remaining device matrix are still unverified.

- 2026-11-02: Android quick-unlock implementation (roadmap 2.6, plan 0033):
  bounded hardware keystore/prompt adapter, Class 3 policy and separate labelled
  device-credential opt-in, core reauthentication/binding and credential-change
  invalidation, process-local age/attempt policy, app enrollment/unlock/disable,
  host regressions and interactive hardware instrumentation. Unvalidated devices
  remain disabled; physical-device evidence is still required. No dependency,
  vault format, server or primitive change.
- 2026-11-02: Repaired phase-2.5 review findings: candidate-bound five-second
  weak-password consent, Fair warning and generated master-password suggestions,
  generator class-constraint preservation/strength warnings, Android Back and
  action-transition document cleanup and stale native picker-result rejection.
  Extended engine/device edit/history/file/lock-race checks; see the review log.

- 2026-11-02: Fresh phase-2.5 review records changes requested for credential
  strength safeguards, Android Back document-choice cleanup, generator
  option/warning parity and incomplete GUI validation. Phase 2.6 remains
  pending the prerequisite review fixes; see plan 0031 REVIEW.md.

- 2026-11-01: App vault workflows (roadmap 2.5, plan 0031). The shared
  Android/Linux app now reaches the CLI's offline feature set:
  - browsing, search, entry view and edit, groups and trash;
  - 30 s reveal and Rust→OS copy, TOTP codes and the generator;
  - history, conflicts, snapshot restore, archive export/merge, attachments;
  - settings, password change, phrase redisplay, key rotation with resume,
    verification and vault information.

  On Android, the system document picker no longer locks the vault when
  started in the foreground (only background expiry is deferred; screen-off
  and inactivity still lock), and a chosen document is forgotten on
  navigation and after a save. Archive import on Android now works: the
  descriptor-pinned source walk opens ancestors with `O_PATH`, because apps
  have only search permission on `/data`. Verified on a physical phone.

  Layouts are responsive (desktop sidebar, touch bottom bar). Every operation
  is epoch-checked; results arriving after a lock are discarded. Destructive
  operations take the mandatory recovery snapshot and ask before it exceeds
  its budget.

  Android adds a clipboard backend (sensitive clips, cleared only when still
  owned) and document-picker streaming with no plaintext temporary files. A
  foreground copy defers Android's background lock until the 20 s hold ends;
  screen-off still locks at once.

  Shared no-follow file helpers moved from qv-cli to qv-platform with no CLI
  behaviour change. The hardened desktop patch now closes the window when the
  bounded edit transport drops a batch, instead of treating it as flushed.
  Plan 0030 review follow-ups are closed: a 5-minute phrase-screen limit with
  guidance, over-budget baseline consent and engine-level refused-IPC
  assertions. No release or security validation claim.

- 2026-11-01: Phase 2.4 review: Linux startup now reports private-storage and
  already-running refusals by category (previously collapsed into "Protection
  unavailable"), with a regression test.

- 2026-11-01: Owner policy amendment makes automatic OS screen-lock/sleep
  monitoring optional on Linux. Missing logind no longer prevents app startup
  or local create/unlock/recovery after reduced-protection acknowledgement.
  A persistent warning states which automatic locking is unavailable; manual
  and 60-second inactivity locking remain active. Received OS events and loss
  of an installed watcher still lock existing state. Android requirements remain
  unchanged. Specs 0008/0009 and the active phase plan record this decision.
  Foundation implementation passes all gates (724 tests) and awaits a fresh-
  context review; no release/security validation claim.

- 2026-11-01: App startup identifies missing lock monitoring, unavailable
  private storage and another running instance instead of collapsing them into
  "Protection unavailable". A failed monitor rearm locks the controller and
  clears protected forms before reporting the failure. No monitoring bypass.

- 2026-11-01: Repeatable Android instrumentation runner installs the local test
  packages without clearing app data and exercises separate synthetic vaults.
  Expanded recovery/error/cancellation/skip suite passes on the physical phone. Owner confirms screenshot blocking alongside
  screen-lock/background locking. Test-only keep-awake does not alter product
  lock behavior. Phase 2.4 remains In progress.

- 2026-11-01: Shared Android/Linux app foundation (roadmap 2.4, plan 0030):
  create with phrase confirmation/recorded skip, password and phrase unlock,
  snapshot-backed anchor recovery, protected bounded forms, lifecycle locking,
  visible protection status and responsive screens. A maintained Dioxus 0.7.10
  integration restricts assets, CSP, native IPC/navigation and loopback transport.
  Android arm64/API29+ app and instrumentation APKs build; Linux real-WebKit
  boundary and full rendered-flow checks pass. Synthetic Android instrumentation also passes on the owner's Android test phone
  (Android 15); manual device and real-desktop lifecycle validation remain
  pending, so the phase stays In progress. Full
  vault browsing/editing follows in 2.5. Framework cleanup is best effort.
  Five provenance-tracked vendor additions remediate the dependency graph;
  deny passes without advisory ignores. Exact vet exemptions record development
  audit debt rather than audits or release approval.

- 2026-10-31: Linux platform services (roadmap 2.3, plan 0029): injectable OS
  traits, logind lock/sleep monitoring, session-bound clipboard cancellation,
  hardened single-instance ownership and conservative swap/hibernation status.
  The CLI shares its existing X11 engine through core; quick unlock stays
  unavailable. Configured platform flows require explicit reduced-protection
  acknowledgement; missing lifecycle monitoring still refuses the session.
  Real-desktop validation remains unclaimed; private-bus and
  manual procedures are recorded. zbus 6.2.0 replaces the proposed unmaintained
  5.x graph; 24 exact-version vet exemptions record development audit debt.
  CI installs the private D-Bus test server, and matrix checks include untracked
  sources while ignoring deleted paths without changing row/tag requirements.
  Fresh-context phase review is Approved. The owner subsequently approved
  the architecture under D13; plan 0030 describes the app foundation and the
  approved desktop integration. Subsequent implementation and dependency
  remediation are recorded in the 2026-11-01 entry.

- 2026-10-31: Archive export retains and reports its published ID when directory
  sync fails, with an explicit warning that crash durability is unconfirmed.
  Recovery snapshots still require successful publication completion.

- 2026-10-31: Core and CLI conflict resolution and archive exchange (roadmap
  2.2c, plan 0028): all-kind `conflicts`, complete-version `resolve --version`,
  `merge` and immutable `snapshot export`. Resolution preserves protected/TOTP
  and unknown values, rejects stale choices and requires selected-slot password
  proof before adoption. Attachment copying and owned deletion share the atomic
  write path. Imports require serialized recovery copies and view preflight;
  exports are slotless unless warned self-contained consent is explicit. Local
  snapshot recovery preserves keyslot conflicts with the working source slot.
  Agent guidance now keeps steps inside the phase instead of automatically
  splitting phases by step count. Fresh-context review of 0027 is Approved.

- 2026-10-30: Completed both parts of roadmap 2.2b under plan 0027, combined
  at the owner's direction: atomic archive-candidate acceptance and durable
  filename receipts through the existing commit/anchor path, descriptor-pinned
  source traversal and normalized protected paths, idempotent redelivery and
  independent candidate/object/chunk validation. Permanent tombstones now have
  authenticated role markers and survive dominated/floor-covered history,
  purge, later final deletion, restore and rotation. Payload-history listings
  omit those non-restorable metadata roles. Volatile manifest format is
  0x7FFF0002; schema/header stays 0x7FFF0003, without migration. Core/CLI exchange
  and conflict-resolution workflows remain 2.2c.

- 2026-10-30: Roadmap 2.2b1 (plan 0027): bounded confidential archive receipt
  metadata and a sealed local-only SQLite singleton, authenticated by the local
  head and bound to the replica/generation. Ordinary writes preserve it;
  creation, new-path restore and rotation initialize empty receipts. The
  volatile development schema/header is 0x7FFF0003, without old-format migration.
  Parser, tampering, capacity, restart and lifecycle tests plus a CI fuzz target.
  Atomic incoming acceptance and actual filename receipt recording remain
  2.2b2; core/CLI workflows remain 2.2c. Fresh review of 0026 is Approved.

- 2026-10-30: Roadmap 2.2a (plan 0026): authenticated private archive input
  and the shared `qv-sync` merge-candidate engine. Candidates preserve complete
  versions, concurrent deletion/edit, attachment references and monotonic
  suppression floors without accepting state or rewriting ciphertext.
  Rejection/convergence tests include real encrypted archive/store integration.
  Owner-approved 2.2 is split under the session-size rule: atomic acceptance
  and durable filename receipts remain 2.2b; core/CLI conflict resolution and
  archive export remain 2.2c, each after an owner commit and fresh review.

- 2026-10-30: Spec 0013 (direct LAN sync protocol) is **Accepted**, by owner
  delegation. Its amendments are applied:
  - 0001: the LAN advertisement and pairing metadata reference;
  - 0002: the `lan / 1` profile, the `lan-link` purpose key, and
    generation-bound LAN approvals under rotation;
  - 0004: the local-only `lan_link`/`lan_hint` tables and
    `lan_links_digest`;
  - 0005: OQ3–OQ6 resolved, and the local head field.

  No LAN release is authorized: the 0012 §3 gate, including the D12
  independent review, still applies.

- 2026-10-30: Draft spec 0013, the direct LAN sync protocol (roadmap 2.1,
  plan 0025). It proposes the resolution of 0005 OQ3–OQ6, which the owner
  delegated as D10:
  - discovery only during explicit, time-boxed windows;
  - QR or manual-code pairing with a committed comparison code, creating
    pairwise link keys bound to one key generation;
  - an X-Wing session handshake and a counter-nonce record layer;
  - full-manifest exchange through the local commit path;
  - local link removal, with rotation for compromise.

  It is not yet accepted. It lists the amendments to 0001, 0002, 0004 and
  0005 that are applied on acceptance. No code changed.

- 2026-10-30: Fresh-context review of phase 1.16 (plan 0024): Approved with
  minor fixes. The networking-blocked offline CLI test now also recovers the
  vault with its phrase, as the 0012 "Implicit server prerequisite" row
  requires. The canary audit now covers a new master password.

- 2026-10-30: Offline hardening evidence (plan 0024, roadmap 1.16):
  - `scripts/check-matrix.sh` and `tests/matrix-offline.txt`: every offline
    0012 row has a tagged, passing test (CI-checked);
  - CLI audits for owner-only modes under `umask 000`, fail-closed write
    failures under a file-size limit, and canary secrets never reaching
    output or files;
  - the networking-blocked test is required in CI (`QV_REQUIRE_NETNS`);
  - a weekly 30-minute-per-target fuzz workflow with ASan, and a
    `vault_open` fuzz target that now mutates a real vault built per
    process, not only raw bytes;
  - the `budget_bench` example and Linux benchmarks at the record and
    ciphertext caps;
  - a recorded dependency audit status.

  Owner decision: pre-1.0, every format stays volatile. The format freeze,
  golden vectors and supported-device KDF tuning move to a pre-1.0 release
  step after the owner's user testing; roadmap 1.16b is dropped.

- 2026-10-30: Fresh-context review of phase 1.15c (plan 0023): Approved with
  minor fixes. A failed directory fsync after the journal's rename is now
  reported as a published (partly applied) rotation. Added three hostile
  restart tests (swapped suffix, another vault's journal, stale old copy)
  and corrected a stale doc comment.

- 2026-10-30: Offline key rotation is complete (plan 0023, phase 1.15c):
  `qvault recovery rotate`. The command:
  - takes a pinned recovery snapshot;
  - builds and verifies the next generation;
  - shows the new phrase and requires three confirmed words;
  - publishes through the rotation journal with no-replace renames and one
    anchor generation step.

  Restart completes or rolls back an interrupted rotation through the same
  command, with each copy authenticated by its own password; rollback is
  refused once committed. Snapshot budgets now count older generations'
  copies from the authenticated inventory, and a missing inventory fails
  closed. Ordinary opens of an interrupted vault get a `recovery rotate`
  hint (exit 7). Crash injection covers every journal step, for
  installation and both restart choices.

- 2026-10-30: Fresh-context review of phase 1.15b (plan 0022): Approved with
  minor fixes: two replacement tests (anchor mismatch, unknown extension
  fields) and two misplaced doc comments.

- 2026-10-29: Verified rotation replacement (plan 0022, phase 1.15b). The store
  builds a private next-generation database: a new VK, phrase and password
  slot; every object reencrypted under fresh IDs; logical IDs, clocks, history,
  floors and conflicts preserved; and one causal keyslot edit. It verifies the
  database again from the persisted bytes without touching the shared anchor.
  Ordinary opens refuse `.qvrotate` names (exit 7). Adds a MAC'd
  per-generation snapshot inventory with hash-checked removal, an independent
  vector and a fuzz target. Nothing installs it yet: the journal installation,
  restart, core and `recovery rotate` come in phase 1.15c.

- 2026-10-29: Fresh-context review of phase 1.15a (plan 0021): Approved, no
  fixes. Independent required gates pass with private Xvfb.

- 2026-10-29: Rotation foundation (plan 0021, phase 1.15a): bounded canonical
  journal metadata with independent old/new generation MACs, strict rejection
  tests and a journal fuzz target. Existing `.qvrotate` intent markers block
  ordinary open/create/restore and mutation paths without adopting an anchor.
  No production marker writer or `recovery rotate` command yet; replacement,
  durable recovery and snapshot accounting follow in phase 1.15b. Owner-approved
  0002 amendment defers offline recovery public-key derivation until needed.

- 2026-10-29: Fresh-context review of phase 1.14 (plan 0020): Approved with
  minor fixes to its stale plan status. No blocking product finding; independent
  required gates pass with private Xvfb. Network isolation unavailable.

- 2026-10-29: `qvault passwd`, `recovery show` and `recover <existing.qvault>`
  (plan 0020, phase 1.14). Password replacement atomically updates the complete
  slot, encrypted keyslot record and header MAC through the existing transaction
  and anchor path, preserving VK, generation and application object ciphertext.
  Recovery-phrase redisplay reauthenticates and uses the terminal alternate
  screen. Phrase recovery of a missing/mismatched anchor requires explicit
  baseline consent and a verified recovery copy. After a successful password
  change, the CLI names pre-change snapshots and offers deletion only after
  separate confirmation; old slots and independent copies remain effective.
  No new dependency, profile, format or schema. Standalone phrase/archive import
  and generation rotation are not included.

- 2026-10-29: Correct slot-bearing snapshot restore to return integrity exit 7
  as specified, with a production CLI regression preserving source and anchors
  (plan 0019 review remediation). Other unsupported archive features retain
  their existing classification.

- 2026-10-28: Independent review of snapshot restore (plan 0019) requests a
  correction: selected slot-bearing archives are refused with exit 1 instead
  of the specified exit 7. Phase 1.14 awaits correction and review; no product
  behavior change in this review session.

- 2026-10-28: `qvault snapshot restore <id> <new-path>` restores a local archive
  into a new private vault with fresh replica, writer and external anchor
  state (plan 0019, phase 1.13b). It preserves archived records, history,
  suppression floors and attachments, leaves the active vault and its anchor
  unchanged, and uses the password current when the snapshot was made.
  Full or unambiguous six-or-more-hex IDs (optional `@`) are supported;
  existing targets are refused. The explicit recovery baseline does not prove
  global freshness. Automatic pruning waits until restore succeeds, and
  signal cancellation is checked between bounded units of work. No dependency,
  schema or format change.

### Fixed

- 2026-11-15: When fingerprint unlock has to be turned off, the message says
  why: the phone's key store refused its key, the key no longer opens the
  vault, the rollback record did not match, the vault's password record
  changed since setup, or the device's protection checks refused it (owner
  report of an unexplained "Fingerprint unlock is off" after a successful
  scan; plan 0063).
- 2026-11-15: Notes wrap long words instead of cutting them off, and have a
  Copy button (the app cancels browser copies so that every copy goes
  through its self-clearing clipboard). List rows copy what fits each item
  (owner QA, plan 0063): a login with only its standard fields keeps
  username and password, a standard Wi-Fi copies its password, and any
  other item with fields (cards, a login with a custom field, notes or
  "Other" items with fields) has one copy button listing them, as Copy
  “Expires”. Items without fields show no copy button.
- 2026-11-15: Phone and sync polish from owner QA (plan 0062): Android Back
  now cancels the sync code window (it used to ask to close the app); once
  the other device connects, the code window says "Connected to another
  device" without its countdown; "Resolve now" closes the sync receipt; the
  phone tab bar hides while the keyboard is open; the per-snapshot delete
  button is red; the "Copied" bar drains smoothly. Sync codes no longer list
  addresses of interfaces without carrier (such as idle container bridges)
  and list physical interfaces first, so the scanning device stops waiting
  on addresses it cannot reach before the right one.
- 2026-11-15: The conflict comparison counts a renamed field, a changed field
  type or hidden setting, and reordered fields as differences, so "Nothing
  you can see differs" is true; versions with the same content each get
  their own Keep button instead of a single "Keep it" (owner QA, plan 0062).
  The sync receipt and toasts are centered on the main pane on desktop.
- 2026-11-15: Password fields show the app's own "Caps Lock" hint while Caps
  Lock is on, on every platform, replacing WebKitGTK's black indicator
  (owner QA, plan 0062).
- 2026-11-15: The media player's volume slider shows 0 while muted and
  returns to the previous volume on unmute (owner report).
  Known limit on Linux: without a PulseAudio server (`pipewire-pulse`),
  WebKit plays through ALSA and mute takes about 0.5 s to silence the sound
  (`crates/qv-app/WEBKIT.md` W11).
- 2026-11-15: qv-store stale-temp cleanup tests no longer fail intermittently
  (seen in CI). While a parallel test spawns a child process, the child
  briefly holds this process's descriptors and their `flock`s until it
  execs, so cleanup rightly keeps the temp; the tests now retry cleanup
  until a deadline instead of asserting on the first pass.
- 2026-11-15: Choosing a file in the system file picker no longer locks the
  vault after a minute: while a picker is open the inactivity lock waits
  5 minutes, and closing the picker counts as activity. Screen lock and sleep
  still lock at once (owner bug report, plan 0058).
- 2026-11-15: Files can be attached from folders other users can change (for
  example a group-writable music folder); the app showed a misleading "Check
  the input bounds" error. Saving files out still requires a folder only you
  can change (owner decision, plan 0058).
- 2026-11-15: The vault no longer locks for inactivity while an audio or
  video preview is playing; a paused preview still locks after a minute
  (owner bug report, plan 0058).
- 2026-11-14: Video previews on Android have a full-screen button again: the
  player fills the screen with the system bars hidden; the button, Back,
  closing the preview or leaving the app ends it. A tap that only brings the
  hidden controls back no longer also pauses the video (plan 0057).
- 2026-11-14: On narrow screens the preview's previous/next arrows sit in their
  own strip under the file instead of over the video's controls (plan 0057).
- 2026-11-14: The Android QR scan preview keeps the camera's proportions
  (it was stretched to the dialog's shape), stays upright when the screen
  rotates and shows the whole scanned frame. Detection is unchanged.
- 2026-11-14: Linux video previews also recover when the slider is moved
  backward after the video ends. The fresh memory source restores the selected
  frame while paused, and Play resumes from there. Regression checks cover
  selecting both an earlier position and the beginning after EOS (plan 0057).
- 2026-11-14: Linux video replay now builds a fresh memory playback source
  through the still-live authenticated preview route. Reusing WebKitGTK's
  exhausted MSE source could freeze the picture until the next keyframe
  (about eight seconds in the reported recording). No plaintext replay cache
  is retained. Regression checks count video frames on a synthetic B-frame
  recording with widely spaced keyframes, and cover late replay-load
  cancellation. Releasing a player-control drag over the backdrop also keeps
  the viewer open; ordinary backdrop clicks still close it (plan 0057).
- 2026-11-14: Security (Linux, plan 0057): previewed audio and video no
  longer reach the disk. WebKitGTK buffered playing media to an unlinked file
  in `/var/tmp` (since plan 0050, against 0003 §6.4). Verified media is now
  fetched once into memory and played from there: MP4s as Media Source
  Extensions fragments rewritten losslessly from their own sample tables,
  other files as a blob. The listener grants CORS to the app's own origin for
  that fetch; the Linux CSP allows `blob:` media and that fetch. This also
  plays MP4s whose index is at the end (OBS's default). The subsequent replay
  repair above addresses the retained-source fault; the earlier clock-only
  replay check did not establish that moving frames were shown.
- 2026-11-14: The viewer has its own media player (plan 0057, 0009 §1.8):
  play/pause, seek, time, mute and volume, with Space/K, M and F keys; for
  video, a full-screen button in the control bar (the window goes full
  screen; WebKitGTK's own video full screen drew black and is disabled), and
  the controls hide while it plays under a still pointer.
- 2026-11-14: Video previews (plan 0057): the player fills the viewer instead
  of showing at 300×150, and an opened video preloads so its first frame shows
  before play (0003 §6.4 amended). Dev builds
  optimize the crypto crates, so attachment chunks open ~25× faster and
  previews no longer stream too slowly for WebKit to keep playing; preview
  reads open one 64 KiB chunk at a time.
- 2026-11-14: MP4 videos whose major brand is a later ISO brand (`iso3`–`iso9`,
  for example OBS recordings) now preview. So do MP4s whose `ftyp` box lists
  an MP4 compatible brand; previously they showed "No preview for this kind
  of file". QuickTime (`qt  `) is still refused.
- 2026-10-28: Authenticate archive records, retained history and attachment
  chunks before publication or delivery to import code. Reject nonce-only
  corruption and contradictory reference digests, and preserve existing
  snapshots when a replacement cannot be verified (plan 0018 review fixes).
  Verification uses bounded seek passes over ciphertext without plaintext
  staging; the archive format is unchanged.

### Added

- 2026-10-28: Local snapshot policy, `qvault snapshot ls`, `qvault verify` and
  the mandatory recovery snapshot of `trash empty` (plan 0018 steps 7–10,
  phase 1.13a; 0007 §3, 0011 §4). With a configured private snapshot
  directory, an unlock may write one ordinary archive per hour and one on the
  first unlock of a UTC day, decided from authenticated archive headers only:
  no marker or settings row and no vault write on a read command. Budgets are
  30 days, 48 ordinary snapshots and 512 MiB, pruned oldest first; a recovery
  copy pinned by an in-progress destructive operation is never pruned and a
  `recover-` file left by a crash is reclassified before pruning. `trash empty`
  writes and verifies a recovery copy before its purge commits: a copy that
  cannot be written aborts the deletion with nothing purged, and exceeding the
  ordinary budget requires explicit approval (exit 9 when declined). `verify`
  is a read-only full re-hash/authentication pass that reports object/record/
  head/history/tombstone counts, the local sequence and the anchor comparison
  (`verified|advanced|missing|mismatch`) as human lines or documented JSON.
  `snapshot ls` authenticates every header with the vault key and lists only
  same-vault, same-generation archives newest first; unauthenticatable files
  are stderr warnings, never rows. Snapshot files carry no password slot, and
  snapshot failures or budget skips are warnings that never fail the command.
  Limits: `verify` never repairs (the remedy is a snapshot restore, 1.13b), a
  failed verify is not proof of erasure, and archives elsewhere on other media
  remain outside application control. No dependency, schema, MSRV or format
  change.

- 2026-10-28: `qv-store` archives and `verify` (0004 §6, §3.6; plan 0018 steps
  3–6): the bounded archive header codec and `u32be` framing, the writer that
  streams only verified objects to a temp file and checks each object's
  profile, length and SHA-256 against its reference first, the publish
  protocol (temp → re-read and verify with the reader → `fsync` →
  `RENAME_NOREPLACE` → directory `fsync`), the 0004 §6.3 reader, the private
  local-snapshot directory, the full `verify` pass and the `archive_read` fuzz
  target with its CI step. No dependency, schema, MSRV or frozen format change.

### Changed

- 2026-11-02: Removed the vendored x11rb, glib, glib-macros, gtk3-macros and
  selectors forks (plan 0032, owner direction). The same versions now come from
  crates.io; only the hardened dioxus-desktop snapshot remains in
  `third-party/`. The X11 framing check (packets over 1 MiB refused before
  x11rb allocates) moved into QuickVault's own clipboard transport. x11rb's
  ordinary send buffer now briefly holds a copied value (documented
  best-effort intermediate). `deny.toml` gains four justified advisory ignores
  (glib's uncalled unsound iterator, two unmaintained crates, build-time-only
  rand 0.7) and an MPL-2.0 exception for selectors.

- 2026-10-28: Owner-approved 0011 snapshot/`verify` contract (plan 0018, owner
  decision D1): `verify` reports counts, anchor status and fixed-label notes and
  never repairs; `snapshot ls` lists only authenticated same-vault,
  same-generation snapshots; archive IDs are scoped and prefix-addressable; and
  `trash empty` must write and verify a recovery snapshot before it commits.

- 2026-10-27: 0007 §3 amended per owner decision D6: a local snapshot carries
  no password slot and opens with the vault key of the same vault ID and
  generation or the recovery phrase; the new §3.5 requires a password change to
  offer (never to claim erasure of) the pre-change snapshots, and OQ1 is
  resolved. No archive format value changes (plan 0018).

- 2026-10-27: Owner-approved history/restore/purge CLI contract added for
  roadmap phase 1.12: scoped historical version IDs, explicit conflict restore
  consent, protected historical display and local suppression limits (plan 0017).

- 2026-10-27: Use the existing reviewed constant-time implementation for
  confidential attachment-content hash comparisons during staging and reading;
  test rejected digests at first, middle and last byte positions (plan 0016
  review remediation). No format or dependency change.

- 2026-10-27: Fresh-context review approved phase 1.10c (plan 0015), including
  independent maintained-transport and private-Xvfb checks. Owner approved
  plan 0016 and its concrete attachment CLI spec amendment.

- 2026-10-27: Fresh-context review approved phase 1.10b (plan 0014), with
  independent gates passing and no code fixes. The owner approved plan 0015's
  clipboard design and incoming-allocation correction, with continuing authority
  for necessary correctness fixes within that implementation.

- 2026-10-27: Fresh-context review approved phase 1.9's disposable Dioxus
  feasibility scope (plan 0013); root/spike gates pass. Prepared plan 0014
  for remaining CLI editing/trash/signals, with an owner decision pending on
  separating clipboard integration because of dependency buffer/ownership gaps.

- 2026-10-26: Owner selected standard Dioxus webview input for the shared UI.
  Specs 0008/0009 now require bounded input and best-effort cleanup, with
  framework/OS copy limits stated; native dialogs, a fork or a custom engine
  are not required solely for deterministic wiping. D8 resolved; plan 0013
  revised and approved. Related 0002/0012 cross-references, architecture and
  agent guidance updated; core secret handling and release controls retained.

- 2026-10-26: Fresh-context review approved the CLI EOF-CR and deep-listing
  fixes (plan 0011); phase 1.10a is Reviewed.

- 2026-10-26: Fixed CLI password input dropping a final carriage return at EOF.
  Deep listings now traverse iteratively, share path components and flush
  output incrementally; listing order and human/JSON formats are preserved.

- 2026-10-26: Agent guidance now loads spec/layout navigation on demand in
  `.agents/README.md` and uses the architecture and plans index for current
  implementation status. Skills describe targeted roadmap reading, focused
  step verification and full final gates with preserved exit status; review
  checks remain independent. Shorter skill descriptions reduce discovery
  context. Spec/security requirements, approval rules and required gates are
  retained; the specs index no longer calls the repository specification-only.

### Added

- 2026-10-27: Entry history, explicit historical display/reveal, restore as a
  fresh causal edit and confirmed local history purge (plan 0017, phase 1.12).
  Retention targets ten versions under monotonic suppression and existing
  budgets; no active head/conflict/tombstone is pruned. New CLI `history`,
  `history show`, `restore` and `history purge` support scoped historical IDs,
  masked output and explicit conflict-restoration consent. Purge keeps current
  heads but suppresses them if later dominated; snapshots, unseen concurrent
  history and independent copies may remain. No secure-erasure claim.

- 2026-10-27: Streaming attachments through qv-core and `qvault attach
  add|ls|save|rm` (plan 0016, phase 1.11). Imports up to 10 MiB use protected
  chunk buffers, authenticated ordered chunks and complete SHA-256/length
  checks within the existing transaction/anchor path. Metadata hashes now
  zeroize on drop and rejected decode. Listing supports JSON; plaintext save
  requires explicit consent and a new owner-only path, with no overwrite,
  symlink traversal, temporary plaintext or automatic file opening. Removal
  confirms permanent causal deletion and prunes by references. Failed/crashed
  exports can leave incomplete plaintext; independent copies are not erased.

- 2026-10-27: CLI `copy`, `totp --copy` and `generate --copy` (plan 0015,
  phase 1.10c). The private X11 adapter uses sensitive hints, a foreground
  timeout/countdown and signal cleanup after dropping vault keys/metadata.
  Window/connection release preserves a newer owner; INCR transfers and I/O
  have explicit budgets. Maintained x11rb source protects outgoing buffers and
  checks incoming lengths before allocation. Provenance/header-checker rules,
  two documented vet exemptions and isolated-Xvfb CI tests accompany it.
  Native Wayland requires XWayland; clipboard managers/recipients may retain
  copies despite hints and timeout. No secure-erasure claim.

- 2026-10-27: CLI entry editing (`add`, `edit`), groups/moves/deletion
  (`mkdir [-p]`, `mv`, `rm [-r]`) and `trash ls|restore|empty` (plan 0014,
  phase 1.10b). Notes and protected fields use bounded no-echo prompts;
  `-i` prompts field values, and stdin/password prompt conflicts fail before
  unlocking. SIGINT/TERM/HUP cancel input/countdowns and restore terminal and
  recovery alternate-screen state. Core drafts preserve untouched data; trash
  empty confirms unless `--yes`. Clipboard commands remain phase 1.10c.


- 2026-10-26: Isolated non-production Dioxus spike source and protected fixture
  controller (plan 0013). Linux create/edit/reopen, input cleanup and five
  full-profile unlock samples validated; arm64 APK built with minimum Android 10, backups off and
  no personal-data permissions. Dioxus loopback IPC requires Android
  INTERNET permission (also capable of remote networking). Device validation
  now passes on the connected phone, including persistence/background lock and
  screenshot blocking; five unlock samples measure 852–881 ms (median 865 ms).
  Fixed required loopback packaging policy and canonical app-private paths while
  retaining storage checks. Four approved spike-only advisory exceptions and an isolated vet baseline retain root policy.

- 2026-10-26: Plan 0013 for phase 1.9 Android/Linux feasibility, with verified
  physical-device prerequisites and explicit phone-operation boundaries.
  The initial native-input proposal was replaced by the owner's Dioxus input
  decision; no spike app has been installed yet.

- 2026-10-26: Withdrew unapproved CLI plan 0012 after the owner corrected
  phase selection to the unfinished Android/Linux feasibility phase 1.9.
  No CLI scope or behavior changed.

- 2026-10-26: `scripts/setup-android.sh`: installs the Android command-line
  tools (checksum-pinned), platform 35, build-tools 35.0.0, NDK r27
  (27.3.13750724) and the Rust Android targets; `--print-env` prints the
  variables for Android builds (minimum API 29). The SDK goes to
  `$HOME/Android/Sdk`, or to the git-ignored `.android-sdk/` when `$HOME` is
  read-only.

- 2026-10-26: Spec 0009 §2: the supported Android baseline (arm64, Android
  10+, at least 4 GB RAM) is the target of the 0002 §1.3 KDF budgets; no named
  benchmark devices (roadmap D7, owner decision).

- 2026-10-26: CLI foundation, vault and read commands (roadmap phase
  1.10a, plan 0011). New crate `qv-cli`, binary `qvault`: `init` (a
  suggested 6-word passphrase, the zxcvbn verdict with the 5-second weak
  password confirmation, the recovery phrase on the alternate screen, a
  three-word check or a recorded skip), `info` (the unverified header without
  a password; `--full` unlocks), `ls`, `search`, `show` (masked unless
  `--reveal`; `--field` for scripts), `totp` and `generate`. Vault selection
  by `--vault`, `QVAULT_PATH` or the config file (a strict TOML subset);
  `--password-stdin`; `--json`; no-echo prompts with the terminal state
  always restored; all vault text escaped (ANSI/OSC, C1, bidi controls) and
  written from zeroizing buffers; exit codes per 0011 §6; PTY end-to-end
  tests. `qv-core` gains the header view, the zxcvbn master-password
  estimate, the recovery-phrase confirmation positions and recorded skip,
  `@id` lookup, and refuses a vault stored inside the anchor directory
  (review of plan 0009). `qv-model` stores the skip at settings key 3, and
  new generator defaults replace an unreadable stored value (review of plan
  0010). Spec 0010 §3.2: a zxcvbn estimate at its 64-bit ceiling counts as
  Strong. New dependencies: `clap` (builder API) and `zxcvbn`.

- 2026-10-26: `qv-core` sessions and vault operations (roadmap phase 1.8,
  plan 0010). New crate `qv-core`, the single entry point for frontends:
  `Core` hardens the process and reports reduced protection, creates vaults
  (returning the recovery phrase once) and unlocks them, including the
  read-only recovery unlock with `adopt_baseline`. A `Session` serializes
  calls, and `lock` cancels running work, drops and zeroizes the vault, keys
  and views, and is final; handles carry a random session tag. The metadata
  index (64 MiB budget) keeps only non-protected metadata; protected values
  and notes are decrypted on demand (`entry`, `reveal`, `totp`, drafts).
  Search covers titles, group names and non-protected text, URL and e-mail
  fields, with no search index. Listings follow the repaired group tree,
  with recovered items. Edits, moves and settings go through drafts that
  carry their base version, as causal versions committed by the store's one
  transaction. Conflicts are shown, and their records refused for changes
  until phase 2.2. The trash: a group is deleted with its contents in one
  transaction and restored with what was deleted with it; final deletion is
  explicit, leaves a tombstone, drops history, advances the floor and
  tombstones the entry's attachments; an expiry report lists what the
  retention period offers and flags clock anomalies. `qv-store`: a final
  tombstone drops the record's history and advances its floor; manifest
  types print a redacted `Debug` (review of plan 0009). `qv-model`: password
  generator defaults in vault settings (key 2).

- 2026-10-26: Objects, manifests, local head, anchor and the write path
  (roadmap phase 1.7, plan 0009). `qv-store` now stores records as
  encrypted immutable objects whose plaintext envelope holds only object ID,
  key generation, profile, nonce and ciphertext; the encrypted manifest
  (heads, history, floors, chunk lists, sorted references, configuration
  digest, the three control records) with its envelope hash and reference
  digest, validated and bounded before allocation; the authenticated local
  head; per-replica external anchors in a private state directory; and
  writer IDs with counter reservations in a local-only `replica` row. `create`
  writes the vault metadata, root group and password-keyslot records;
  `unlock` verifies the head, manifest, every referenced object row and
  every head (0004 §3.6) and compares the head with its anchor (0005 §5.4),
  failing closed on a missing or mismatched anchor, with
  `unlock_for_recovery` + `adopt_baseline` as the explicit recovery. All
  writes go through one mutation transaction (head re-read inside
  `BEGIN IMMEDIATE`, objects, manifest, head, counters, prune, durable
  commit, anchor, report), checked at every ordering point by a test-only
  crash-injection harness. New errors `Rollback`, `NoAnchor`, `Changed`,
  `InvalidEdit`; a full disk is no longer reported as the size budget.
  Development schema 2. New `manifest_decode` fuzz target, run in CI. The
  generated worst-case manifest at every budget is 50.0 MiB, inside the
  64 MiB limit. `qv-crypto`: the `local-state` key MACs; `qv-model`: public
  clock codec. Spec 0004 amended (below).

- 2026-10-26: Vault file: hardened SQLite, schema, header and keyslots
  (roadmap phase 1.6, plan 0008). New crate `qv-store`: owner-only vault
  files (symlinks, nonregular files, unsafe modes and unsafe parent
  directories refused), a `flock` process lock, file-identity tracking and
  sync-folder/network/removable location warnings; SQLite opened with every
  0004 §1.2 setting read back (defensive mode, no triggers/views/extensions,
  limits, an execution-step budget, a 2 GiB size cap), bounded
  `quick_check` and exact-schema validation; the header and the local
  password slot under the header MAC; atomic `create` (temp file and
  no-replace rename) and `open` → `unlock` to VK, with wrong password and
  integrity failures kept distinct. Formats are development values until
  phase 1.16. New dependency `rusqlite` with bundled SQLite 3.53.2, whose
  compile options `.cargo/config.toml` trims (no FTS, R-Tree, dbstat, JSON,
  extension loading or URI filenames; checked by a test); `rustix` gains its
  `fs` feature. New `vault_open` fuzz target, run in CI, plus tamper and
  second-process lock suites. `qv-model` gains a public keyslot-descriptor
  codec.

- 2026-10-26: Data model, version vectors and merge (roadmap phase 1.5,
  plan 0007). New crate `qv-model`: random UUIDv4 IDs (validated on decode),
  the record-version plaintext and the five payload kinds (vault metadata
  with settings, groups, entries with typed fields, attachment metadata, the
  password keyslot) as canonical CBOR with an integer-key registry
  (development values until the 1.16 format freeze), unknown-key
  preservation and 0004 §4.1 budgets checked before allocation; version
  vectors with the sorted-pair wire form, join and edit clocks; the
  maximal-version merge with its integrity checks, head limit, live/trash
  representatives and record status; history floors as data; the
  deterministic group-tree projection with a recovered-items view; and
  `otpauth://totp` parsing with RFC 6238 codes. `qv-crypto` gains `hotp`
  (RFC 4226 over the pinned HMAC crates; RFC 4226 and RFC 6238 vectors) and
  the new dependency `sha1`. Property tests cover merge commutativity,
  associativity and idempotence over generated histories and the 0012 rows
  for old-date edits, mixed credentials and deleted-entry resurrection. New
  `record_decode` fuzz target with a canonical round-trip oracle, run in CI.

- 2026-10-25: Recovery phrase and password generator (roadmap phase 1.4,
  plan 0006). `qv-crypto` encodes VK as 24 BIP-39 English words (entropy
  encoding only, not the wallet seed) and decodes it back with
  constant-time word lookups and checksum checks; `RecoveryPhrase::confirm_word`
  supports confirmation at vault creation. Trezor BIP-39 vectors pass. The
  spec 0010 generator covers random characters, passphrases (EFF large list)
  and PINs. Every setting is validated before any randomness is used,
  selection is unbiased rejection sampling, `require_each_class` regenerates
  whole passwords (at most 10,000 attempts) and never patches them, and
  entropy, strength labels and the 64-bit warning are exact. Deterministic
  chi-square tests cover every sampling path. Both word lists are embedded
  byte for byte, and their SHA-256 is checked at first use and in tests
  (sources and licences in `crates/qv-crypto/data/README.md`; `.gitattributes`
  keeps their line endings). New `CryptoError::WrongPhrase` (exit code 3).
  New direct dependency `ctutils` (already in the build via `hmac`), approved
  by the owner instead of `subtle`, whose `BSD-3-Clause` licence is outside the
  allow-list. `zxcvbn` estimates for typed passwords come with the CLI
  (phase 1.10).

- 2026-10-25: Review fix (plan 0005): other crates could read raw AEAD/MAC
  key bytes through the sealed key-use traits; the accessors now require a
  crate-private token, with compile-fail tests.

- 2026-10-25: Crypto profiles and key hierarchy (roadmap phase 1.3, plan
  0005): `qv-crypto` gains the profile registry (one type per namespace;
  unknown IDs fail closed; explicit transitions), password-kdf/1 (Argon2id
  over the NFC master password), the KEK and its constant-time commitment,
  password slots that report only "wrong password" (with a
  partitioning-oracle test), HKDF-SHA-512 purpose keys for all nine labels
  as purpose-typed keys, per-record and per-attachment keys, stored-data/1
  (XChaCha20-Poly1305 with canonical Padmé framing and budgets checked
  before decryption), MAC/1, object-hash/1 and the redacted `CryptoError`.
  Upstream known-answer vectors: RFC 4231, Wycheproof HKDF-SHA-512, FIPS
  180-4, draft-irtf-cfrg-xchacha-03 and RFC 9106. Development-only
  QuickVault vectors are cross-checked by a stdlib Python script and by
  OpenSSL's Argon2id. New dependencies: `chacha20poly1305`, `argon2`, `hkdf`,
  `hmac`, `sha2` and `unicode-normalization`; `deny.toml` now allows
  `Unicode-3.0` (Unicode data tables), approved by the owner.

- 2026-10-25: Canonical CBOR (roadmap phase 1.2, plan 0004): new crate
  `qv-encoding` implementing the spec 0004 §3.1 profile of RFC 8949
  deterministic CBOR. It validates the whole input without allocating before
  any typed read, and rejects every noncanonical form, tags, floats, other
  simple values, invalid UTF-8, non-integer, duplicate or misordered map keys,
  nesting deeper than 32 and lengths beyond the input. The encoder can only
  emit canonical items (sorted maps, exact counts) and wipes its buffers.
  `RawValue` preserves unknown map entries byte for byte, and `encode_array`
  builds AAD/info/transcripts. Property tests (`proptest`, dev-only) and a
  `cbor_decode` fuzz target (`fuzz/`, cargo-fuzz) with a new CI job.

- 2026-10-25: Cargo workspace and tooling (roadmap phase 1.1, plan 0003):
  pinned Rust 1.98.1, workspace lints (no `unsafe`, no `unwrap`/`expect`
  outside tests), `cargo deny` and `cargo vet` configuration, SPDX header
  check, GitHub Actions CI. New crate `qv-crypto` with zeroizing, page-locked,
  unprintable and non-cloneable secret buffers (`SecretBytes`, `SecretArray`),
  reduced-protection reporting when locking fails, core-dump/debugger-attach
  hardening on Linux/Android, and a fail-closed OS RNG.

- 2026-10-25: Development roadmap (`plans/0002-roadmap/`): 37 phases across
  the four milestones of `ARCHITECTURE.md` §7, one phase per session. Records
  the owner's decisions on toolchain/MSRV, CI, SPDX headers, workspace layout,
  go-ahead for the Draft sections milestone 1 needs, snapshot password slots
  and CLI attachment commands.

- 2026-10-16: Agent workflow. `AGENTS.md` (with `CLAUDE.md` symlink), skills in
  `.agents/skills/` (`quickvault-thinker`, `quickvault-architect`,
  `quickvault-developer`, `quickvault-reviewer`) symlinked from `.claude/skills`,
  the `plans/` directory, this changelog, and search guards (`.ignore`,
  `.gitignore`, `.claude/settings.json`).

### Fixed

- 2026-10-26: `qv-store`'s `adopt_baseline` now retries a pending anchor
  update before it commits, as every other write does (review of plan 0009).
  Before, a recovery after a failed anchor write could leave the database
  two commits ahead of its anchor, so the next open reported a rollback.

- 2026-10-26: `qv-store` no longer lets a file planted next to the vault
  rewrite it before validation (review of plan 0008). SQLite rolled back a
  hot `<vault>-journal` and replayed a `<vault>-wal` before any check ran;
  a crafted 512-byte journal truncated the vault, and a WAL changed it on
  disk. A `-journal` must now be owner-only like the vault, and a `-wal` or
  `-shm` is refused. The parent directory must be writable by no one but
  the owner (0004 §1.1): the sticky-bit exception is gone, and group write
  is allowed only for Android's per-app `0771` directory.

- 2026-10-26: `qv-model` no longer encodes a record whose embedded
  `qv-crypto` ID (root group, group parent, entry group, attachment entry,
  slot ID) lacks the UUIDv4 bits, which decode would reject (review of
  plan 0007).

### Specs

- 2026-10-26: 0004 §4.1/§4.2: an aggregate budget of 1,048,576 clock
  components per manifest, so that the worst-case manifest fits the 64 MiB
  limit (256 writers per clock over 250,000 objects did not); history yields
  to it. 0004 §2: the local-only `replica` row (writer state and the
  anchor's name). Owner-approved with plan 0009.

- 2026-10-24: Prioritize Android alongside Linux before the optional server;
  retain iOS as later work. Specify shared cross-platform app/UI code, isolated
  OS adapters and early Android/Linux framework validation. Preserve Dioxus as
  the planned framework, the open renderer decision and existing security gates.

- 2026-10-24: Follow-up direction: start both LAN and remote sync with manual
  user initiation. Remove automatic unlock/edit/timer triggers, defer background
  scheduling/retries, and align client/CLI requirements and acceptance criteria.

- 2026-10-24: Refocus QuickVault on complete offline use with two independent
  optional sync modes: direct account-free LAN peer sync and account-based
  remote server sync. Align architecture, roadmap, threat model, key rotation,
  storage, history, clients, CLI and separate validation gates; retain existing
  merge/crypto guarantees and record unresolved LAN protocol decisions.
  Document the amendment and review in `plans/0001-offline-first-sync/`.

- 2026-10-14 – 2026-10-15: Initial specs 0001–0012 and `ARCHITECTURE.md`, then
  amendments from a security review. See each spec's *Changelog*.
