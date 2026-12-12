# Plan 0082 — Files space: folders, files and thumbnails

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — focused gates pass; phone checks and fresh-context review pending | 2026-12-12 | 2026-12-12 (owner: "Let's go with this. You can go ahead and do it."; design owner-delegated) | 0016 §1, §2, §6; 0003 §5.1, §6.4; 0009 §1.8 |

## Intent

Owner request, 2026-12-12: a fourth space, an internal file manager with
folders, files and preview thumbnails for images and videos. The owner
agreed to keep thumbnails small and compressed, made once when a file is
added and stored in the vault, to decode the first frame from authenticated
ranges without a whole-file pass, and to a separate folder tree. They also
asked for a setting that turns thumbnails off on slow devices.

## Scope

**In scope:**
- Specs: 0016 §1, §2 and new §6; 0003 §5.1 and §6.4; 0009 §1.8; index
  (step 1, done before code).
- Core: `Space::Files` (`folder`, `file` buckets), Vault counts excluding
  them, an overview count, attachments of many entries in one pass, and
  adding an attachment and saving its entry in one transaction.
- App backend: the Files space (folder tree with display repair, listing,
  search), actions (new folder, add file, rename, move, delete with Undo,
  open in the viewer, save a copy), thumbnails (making, checking, storing,
  serving), and the device setting.
- Page: the space menu's fourth entry (Ctrl+4), the Files page (path, grid,
  tile menus, dialogs, hidden thumbnail maker) and the Settings switch.
- Tests: conventions, tree repair, thumbnail checks, workspace flows.

**Out of scope (0016 Open Questions 8–10):** adding several files at once or
by dropping them on the window, restoring a trashed folder with its
contents from the Trash, PDF previews, moving attachments from Vault items
into Files, and real-window and Android device runs (the owner tests).

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| Files space, classification, scoping | 0016 §1 | Accepted | amended in step 1 |
| Menu entry, Ctrl+4, home | 0016 §2, 0009 §1.8 | Accepted / Draft section with owner request | amended |
| Folder/file convention, browsing, actions | 0016 §6.1–6.3 | Accepted | new |
| Thumbnails, device setting, bounds | 0016 §6.4–6.6, 0003 §6.4 | Accepted | new / amended |
| Content storage, viewer | 0003 §6, 0004 §3.3 | Accepted | unchanged |
| Deletion operation, Undo | 0007 §2.1 | Accepted | unchanged |

## Decisions needed

None open. Owner decisions (2026-12-12): the Files space; thumbnails made
when a file is added, compressed, stored in the vault and synced; first
frame from authenticated ranges; a separate folder tree; a device setting
to turn thumbnails off. Owner-delegated, recorded here:

1. **Folder tree** — folders are entries hinted `folder` linked by a
   `Folder` field (the parent folder's record ID), not Vault groups: no
   marker group is needed, older apps show them as Other items in the root
   group, and moves are one-entry edits. Display repair as 0003 §4.1.
2. **Content and thumbnail** — content is the entry's attachment; the
   thumbnail is the attachment named by a `Thumbnail` field. A new file
   (entry and content) and a thumbnail (attachment and field) are each one
   transaction, through a new core call, so a crash never leaves a file
   without content or a thumbnail that looks like content.
3. **Thumbnail format** — JPEG at most 320 px on its longest side from the
   page's canvas (quality 0.72, then 0.55 and 0.4 until it fits); stored
   ones are accepted when JPEG, PNG or WebP, at most 32 KiB (the protocol's
   base64 `Secret` bound) and at most 512 px each way.
4. **Showing thumbnails** — the media scheme gets two more routes:
   `/thumb/<token>` (a stored thumbnail, verified whole and re-checked) and
   `/make/<token>` (the content a thumbnail is being made from, served as
   authenticated ranges). Tokens are random, kept per attachment version
   while Files is shown so tiles do not reload (no flicker), and revoked on
   leaving Files, on lock and when the setting turns off.
5. **Setting** — `thumbnails=off` in the preferences file; Settings ›
   General shows "Show thumbnails in Files".
6. **Limits** — 2,000 folders and 5,000 files read per listing; a folder
   delete covers at most core's `MAX_BATCH` (4,096) items, else refused with
   a message.
7. **Search** — "Find a file" filters names in every folder; matches show
   flat, with their folder's name.

## Design

**Components touched:** `qv-core` (`paging.rs`, `views.rs`, `index.rs`,
`attachment.rs`, `edit.rs`, `lib.rs`); `qv-app` (new `files.rs`,
`file_ops.rs`, `thumbs.rs`; `workspace.rs`, `ops.rs`, `page_read.rs`,
`spaces.rs`, `prefs.rs`, `controller.rs`, `preview.rs`, `bridge/*`);
`qv-ui-api`; `qv-ui` (new `files.rs`, `shell.rs`, `lib.rs`, `pages.rs`,
`icons.rs` if needed); `qv-app/assets/app.css`; `tauri.conf.json` unchanged
(the scheme's origins are already allowed).

**Interfaces:**

```rust
// qv-core
pub enum Space { Vault, Tasks, Canvas, Files }
pub const TYPE_BUCKETS: [&str; 9] = [.., "task", "board", "folder", "file"];
Overview { .., files: usize }            // folders + files
impl Session {
    /// Live attachment heads of several entries in one pass, by entry.
    pub fn attachments_of(&self, entries: &[EntryHandle])
        -> Result<Vec<(EntryHandle, AttachmentSummary)>, CoreError>;
    /// Stores content as a new attachment of `draft`'s entry and saves the
    /// draft, after `link(draft, attachment_id_hex)`, in one transaction.
    pub fn add_attachment_saving(&self, draft: EntryDraft, name: &str,
        mime: &str, source: &mut impl Read, cancel: Option<&CancelToken>,
        link: impl FnOnce(&mut EntryDraft, &str) -> Result<(), CoreError>)
        -> Result<(EntryHandle, AttachmentHandle), CoreError>;
}

// qv-app files.rs
pub const FOLDER: &str = "folder"; FILE: &str = "file";
pub const PARENT: &str = "Folder"; THUMB: &str = "Thumbnail";
pub const MAX_FOLDERS: usize = 2000; MAX_FILES: usize = 5000;
pub struct FolderRow { handle, title: Z, parent: Option<RecordId>, items: usize, conflict }
pub struct FileRow { handle, title: Z, size: u64, content: Option<AttachmentHandle>,
    thumb: Option<AttachmentHandle>, kind: FileKind, folder_title: Option<Z>, conflict }
pub enum FileKind { Image, Video, Audio, Text, Other }  // from the name's extension
pub struct Listing { path: Vec<(EntryHandle, Z)>, folders: Vec<FolderRow>,
    files: Vec<FileRow>, more: bool }
pub fn tree(rows) -> parent map with display repair (0016 §6.1);
pub fn load(s, folder: Option<EntryHandle>, query, cancel) -> Result<(Listing, u64), CoreError>;

// qv-app thumbs.rs
pub const THUMB_MAX: usize = qv_ui_api::MAX_SECRET; EDGE_MAX: u32 = 512; MAKE_EDGE: u32 = 320;
pub fn check(bytes: &[u8]) -> Result<&'static str /* mime */, AppError>;
pub struct Job { file: EntryHandle, content: AttachmentHandle, kind: Kind, mime, size, src }
// registry: issue(handle) -> url, make(job) -> url, revoke_all(); scheme reads

// qv-ui-api
Space::Files; Screen::Files(Option<Ref>);
WsAct::{FolderNew, FileRename(Ref), FileMove(Ref, Option<Ref>), FileDelete(Ref),
    FileOpen(Ref), FileThumbs, FileThumb(Ref, Secret), FileThumbFailed(Ref),
    FileDialog(Option<FileDialog>)}
Pick::AddFile(Option<Ref>);  Act::Thumbnails(bool)
WsField::{FileQuery, FolderName, FileName}
PageBody::Files(Box<Files>)
```

**Data and control flow:**
- Listing: `Spec::Files { folder, query }` pages `items_page(kind
  "folder")` then `kind "file"` with fresh cursors up to the limits, builds
  the repaired tree, keeps the shown folder's children (or name matches
  for a query), then calls `attachments_of` for the shown files only. Not
  windowed; re-runs on vault revision like every list.
- Add file: the picker gives a source as for attachments; one worker op
  opens it, creates `new_entry(root, "file", name)` with the `Folder` field,
  and `add_attachment_saving` stores content and entry together. Then, when
  thumbnails are on, the op reads the first 64 KiB (`attachment_range`),
  sniffs it (`preview::sniff`) and, for an eligible image or video, sets
  `ws.thumb_job`.
- Making: the frame carries the job (`src` a `/make/` URL, sniffed type,
  size); the page renders a hidden `<img>`/`<video>` (player.js loads
  `data-qv-src` into renderer memory on Linux and for images), draws it to
  a canvas, `toDataURL("image/jpeg", q)` and sends `FileThumb(ref, b64)`.
  The backend checks the bytes, and one worker op replaces the old
  thumbnail and sets the field in one transaction; the job and its token
  end on success, failure, a 30 s timeout on the page, leaving Files or
  lock. "Make thumbnails" queues the shown folder's files without one.
- Showing: the frame gives each tile with a thumbnail a `/thumb/` URL from
  the registry (stable per attachment version). The scheme reads the
  attachment whole into a protected buffer of at most 32 KiB through
  `save_attachment` (full hash), checks it and serves it; player.js reads
  it into a blob as for preview images. Tiles set `data-qv-src` only once
  they intersect the viewport.

**Secrets and hostile input:** File content and thumbnails are vault
content, never protected values; they cross only as media-scheme responses
(protected buffers, no-store, own-origin CORS) and as one page request
carrying a thumbnail (`Secret`, zeroizing, ≤ 32 KiB, request ≤ 64 KiB).
Stored thumbnails are checked (type by content, size, header dimensions)
before the webview decodes them. Names are untrusted titles; the kind icon
comes from the extension but never decides rendering (0003 §6.4 sniffing
does). No temporary files; renderer copies are dropped as 0016 §6.4 says.

**Errors:** fixed `AppError` messages ("That folder cannot move there.",
"Too many items to delete at once."); a thumbnail that fails silently
leaves the icon.

**Dependencies:** None. `qv-ui` enables more `web-sys` features
(`HtmlCanvasElement`, `CanvasRenderingContext2d`, `HtmlImageElement`,
`HtmlVideoElement`, `IntersectionObserver` and its entry/init): features of
the pinned crate, no new crate and no `Cargo.lock` change.

## Steps

### Step 1 — Specs
- **Do:** 0016 title, summary, §1.1–1.4, §2.1, §2.3, new §6, security,
  Open Questions 8–10, changelog; 0003 §5.1, §6.4, changelog; 0009 §1.8,
  changelog; `specs/README.md`.
- **Done when:** the texts above are in place. **Verify:** read-through.

### Step 2 — Core
- **Do:** `Space::Files`, buckets, overview `files`, Vault exclusion;
  `attachments_of`; `add_attachment_saving` (shares `save_entry_in`'s
  checks through a helper; the attachment's chunks are staged in the same
  write as the entry). Tests: classification and counts; one-pass listing
  matches per-entry listing; a new entry with content in one commit, a
  link failure or cancellation leaves nothing; foreign handles refused.
- **Files:** `crates/qv-core/src/{paging,views,index,attachment,edit,lib}.rs`.
- **Verify:** `cargo test -p qv-core --locked <filters>`, Clippy qv-core.

### Step 3 — Backend conventions and listing
- **Do:** `files.rs` (convention helpers, tree repair, kinds, `load`),
  `Spec::Files`, `Rows::Files`; unit tests for repair (missing parent,
  trashed parent, cycles, self-parent) and kinds.
- **Verify:** `cargo test -p qv-app --features desktop files_`.

### Step 4 — Backend actions, thumbnails and setting
- **Do:** screens, fields, actions, `file_ops.rs`, `thumbs.rs` (check,
  registry, scheme routes in `bridge/media.rs`), prefs `thumbnails`,
  dispatch/convert/frames. Workspace tests: create folder, add file (picked
  path in tests), rename, move (refusing into itself), delete folder with
  Undo, thumbnail accepted/refused, setting off makes no job.
- **Verify:** `cargo test -p qv-app --features desktop files_ file_`.

### Step 5 — Page
- **Do:** space menu entry and Ctrl+4; Files page (path, grid, tiles,
  menus, dialogs: new folder, rename, move, delete confirmation; search);
  hidden thumbnail maker; Settings switch; CSS for desktop and phone; build.
- **Verify:** qv-ui wasm Clippy, `build.sh`, Xvfb run in a scratch HOME:
  add an image and a video, see thumbnails, turn the setting off.

### Step 6 — Documentation and checks
- **Do:** CHANGELOG, `crates/qv-app/README.md` if it lists spaces,
  `ARCHITECTURE.md` §3 module list if it names app modules, plans index.
- **Verify:** the test plan below.

## Test plan

Focused while editing (above). Final tree: `sh scripts/check-spdx.sh`,
`cargo fmt --check`, Clippy `-D warnings` for qv-core, qv-app (desktop and
validation, all targets) and qv-ui (wasm32), the focused qv-core and qv-app
tests, `sh scripts/check-matrix.sh`. The owner asked earlier not to rerun
everything; the full workspace `cargo test`, validation and Android runs
and the fresh-context review are owner actions.

## Risks and stop conditions

- WebKitGTK may draw a black or tainted frame for video on a canvas:
  thumbnails then fail and tiles keep icons; record it in `WEBKIT.md`
  rather than working around the engine.
- Core transaction change: if staging an attachment for an entry created
  in the same commit is refused by store validation, stop and use two
  transactions with the documented crash outcome instead.
- Any need to change a registered format (0015) stops the plan.

## Documentation

Specs (step 1); `CHANGELOG.md`; `plans/README.md`; `ARCHITECTURE.md` §3
only if it lists app modules; `crates/qv-app/WEBKIT.md` for engine limits
found.

## Revisions

- 2026-12-12: While implementing (owner-delegated): the thumbnail travels
  from the page as its own request (`Request::Thumbnail`, a base64
  `Secret`) rather than inside `WsAct`, which must stay `Eq` and small;
  `qv-ui` needs no new `web-sys` features because player.js draws the
  thumbnail and hands back base64; thumbnail routes belong to one
  workspace (an owner number) so one workspace never drops another's;
  storing a thumbnail and planning the next one run from the pump as quiet
  background work (`Controller::run_background`: not activity, keeps the
  notice); a video thumbnail is drawn after half a second of muted playback
  in a nearly transparent on-screen element, and an all-black frame counts
  as a failure (WEBKIT.md W18). Also fixed: the whiteboard's style menu
  said "Colour" (US spelling rule). The README gained screenshots of
  Tasks, Canvas and Files (owner request).
- 2026-12-12: Owner feedback (spacing in Files; creating files in Files;
  fix the known gaps except PDF previews). Added, owner-requested with the
  design owner-delegated: several files at once (portal `OpenMany` with
  `multiple`, up to 100, through the picker helper's NUL-separated reply;
  Android `EXTRA_ALLOW_MULTIPLE` with `qvPickCount`/`qvPickSelect`;
  Windows' dialog still one), files dropped on the desktop window (Tauri's
  drag-and-drop event, an overlay while dragging), new and edited text
  files (at most 32 KiB, the request's secret bound), capture into a folder
  (`CaptureTo::Files`), a trashed folder restored with its operation
  (`Session::restore_with_operation`), Android Save a copy through the
  document picker with the file's name suggested (the follow-up action is
  kept in the workspace and run by the pump once the choice arrives).
  `add_attachment_saving` takes a `NewAttachment` that may replace an
  attachment in the same transaction (edited text, a newer thumbnail).
  0016 §6.3 and Open Questions, 0003 §6.5 amended.

## Execution log

- 2026-12-12: Step 1 done: 0016, 0003, 0009 and the index amended.
- 2026-12-12: Steps 2–6 done. Core: `Space::Files`, `folder`/`file`
  buckets, `Overview.files`, `Session::attachments_of`,
  `Session::add_attachment_saving` (entry and attachment staged in one
  `commit_with`; draft checks shared with `save_entry` through
  `entry_draft_change`), `AttachmentHandle::entry`. App: `files.rs`,
  `file_ops.rs`, `thumbs.rs`, `file_tests.rs`; Files screen, fields,
  actions, `ConfirmKind::DeleteFolder`, `AppError::FolderLoop`, the
  `thumbnails=off` preference, `/thumb/` and `/make/` scheme routes, frames
  and dispatch. Page: `files.rs`, space menu and Ctrl+4, Settings switch,
  player.js lazy thumbnails and maker, CSS. Checks: SPDX, `cargo fmt
  --check`, Clippy `-D warnings` for qv-core, qv-ui-api, qv-app (desktop
  and validation, all targets) and qv-ui (wasm32), `build.sh`,
  `check-matrix.sh`; `cargo test -p qv-app --features desktop --lib` (164
  passed, 1 ignored), `cargo test -p qv-ui-api -p qv-ui`, `cargo test -p
  qv-core --lib -- attachment paging views` (34 passed). Under Xvfb: folders,
  adding photos and videos by path (no portal there), image and video
  thumbnails, menus by button and right-click, Escape closing a menu,
  rename (prefilled), move, the folder delete confirmation, the phone
  layout, the Settings switch (icons only, stored as `thumbnails=off`).
  Not run: full workspace tests, validation and Android instrumentation
  tests, Android and Windows thumbnail making (owner's devices). Found, not
  fixed: on Android, Save a copy goes through the item's Files screen,
  which also lists the thumbnail; restoring a trashed folder from the
  Trash restores it alone (0016 Open Question 9).
- 2026-12-12: Owner feedback round implemented (see Revisions). The Files
  root class `files` collided with the attachments panel's `.files` rule
  (border, padding, clipping): renamed `fspace`. Dialogs were rebuilt on
  every keystroke (their values are part of the frame), moving focus back
  to the first field: they now rebuild only when another dialog opens and
  read values from the frame. Checks: SPDX, `cargo fmt --check`, Clippy
  `-D warnings` for qv-core, qv-ui-api, qv-platform, qv-app (desktop and
  validation, all targets; Windows GNU target; Android `mobile`) and qv-ui
  (wasm32); `build.sh`; tests: new file tests (text files, several paths
  with one unreadable, folder restore), capture into a folder, picker
  helper round trips, core replace and operation restore; the app's
  library tests (see below). Under Xvfb: the Files layout without the card,
  the Add menu, a new text file typed and saved, Edit text with Ctrl+S, the
  phone layout; README screenshots of Files retaken. Dev APK built. Not
  checked here: dropping files (Xvfb cannot drag files), capture with a
  real camera, Android multiple choice and Save a copy (owner's phone).
