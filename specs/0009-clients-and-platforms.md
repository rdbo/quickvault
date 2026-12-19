# 0009 — Clients and Platforms

| Status | Created | Depends on |
|--------|---------|------------|
| Draft | 2026-10-14 | 0002, 0008 |

## Summary

Which clients exist, in what order, and how platform-specific features
(autofill, keystore, clipboard) attach to the shared Rust core.

## Specification

### 1. Clients

Human-facing vault labels, details and conflict comparisons render bidi
formatting controls and hazardous invisible controls as fixed `\u{NNNN}`
escapes. Escape C0/C1 controls except layout newlines/tabs in GUI text, U+00AD,
U+034F, U+061C, U+180E, U+200B, U+200E/F, U+2028/29, U+202A–E,
U+2060–F and U+FEFF. Preserve legitimate RTL letters and U+200C/D joiners.
This is display only: editors, persistence, search and copy preserve original
values. Do not save an escaped label over its source. HTML escaping alone
does not make these characters visible.

| Client | Crate | Framework | v1 |
|--------|-------|-----------|----|
| Desktop app | `qv-app` | Tauri 2 + Leptos | ✅ |
| Mobile app | `qv-app` | Tauri 2 + Leptos | ✅ |
| CLI | `qv-cli` | clap | ✅ |
| Browser extension | — | — | later |
| Auto-type | — | — | not planned yet |

1.1. All clients use `qv-core` as the only way to touch vaults. No client
reads the vault file or calls `qv-crypto` directly.

1.2. Every client is a local vault client first: account creation, login and
network access MUST NOT be prerequisites for local creation, unlock, reads,
edits or recovery. Sync is an optional capability exposed through `qv-core`.

1.3. The two network sync modes are direct LAN peer-to-peer sync (0005 §6)
and account-based remote server sync (0005 §3, 0006). Support neither, either
or both on a vault; enabling LAN MUST NOT require remote account setup. Present
local save status separately from LAN peer receipt and server publication.
Account/session failures must leave local access and approved LAN use available.

1.4. Delivery follows ARCHITECTURE.md §7: develop the shared offline Rust core,
an early Linux CLI and Android/Linux framework feasibility work in phase 1.
Deliver usable offline Android and Linux apps plus manual LAN sync in phase 2;
Windows follows in phase 3. The optional remote service (phase 4) is not
planned (owner, 2026-11-14): 0005 §3 and 0006 stay Draft and no release
depends on them. Android work MUST NOT wait for
completion of the full CLI or implementation of the remote server. Each later
platform inherits the independent sync modes subject to its own gates. LAN
discovery/enrollment/session choices remain open in 0005; platform APIs and
permissions must be validated before enabling them.

1.5. Initial LAN and remote sync MUST be initiated by an explicit user action
for the selected mode (0005 §0.5). Unlocking, editing, login, timers and network
availability MUST NOT trigger a round. Pending changes remain local until
the user requests sync; automatic sync and background retries are deferred.

1.6. `qv-app` MUST use a shared cross-platform application and UI codebase for
Android and Linux: reuse screens, navigation, state and vault workflows, with
layouts adapted for touch and desktop. The shared Rust core remains responsible
for vault behavior. Isolate necessary OS-specific key storage,
biometrics, lifecycle, clipboard and autofill integration in `qv-platform` and
minimal packaging/entry-point glue. Framework APIs and reviewed libraries MAY
implement these adapters where they satisfy the security contract. Do not
duplicate the application per OS or claim that cross-platform rendering alone
implements OS security and autofill integration.

1.7. **LAN QR camera input (Android).** The shared app renders the exact binary
QR payload of 0013 §4.2 with a four-module quiet zone; typing remains
available. Scanning is the user's explicit action (0014 §6): in Sync (an
unlocked vault) or Join (the locked screen), a code with endpoints starts the
session at once; one without endpoints shows that the code came from the QR,
without rendering it, and asks for the address. Join still releases VK only
after both comparison confirmations (0013 §4.5, §10). Apply the same canonical
payload/profile and endpoint policy as typed input; scanned addresses grant no
trust, and a typed address replaces them. A frame without a decodable code, or
with several codes, is skipped; a decoded payload that fails validation ends
the scan with an error.

Request camera permission only after an explicit Scan action, never at startup.
Use an in-app native preview in the existing activity; the webview's camera
permission remains denied for scanning (only an in-app capture sheet arms it,
§1.9). Keep camera frames in memory only, with one pending
bounded luminance frame (at most 1024 pixels per axis and 786432 pixels total),
at most two offered frames per second and a 30-second scan action. No gallery,
external camera app, captured-image file, cloud/service decoder or background
camera is used. A scan closes on cancel, denial, failure, timeout, lock, pause
or destruction; erase pending frames and reject stale request/epoch results.
Camera windows use FLAG_SECURE. The camera permission prompt that a Scan
opens backgrounds the app; like the document picker, it defers only background
expiry while that scan runs (at most its 30 seconds), and the camera opens once
the app is back. Any other pause ends the scan, and a deferred lock fires when
the scan ends in the background; screen lock never waits.

Binary pairing payloads and QR modules use protected Rust buffers. Wipe exposed
JVM/native adapter and decoder buffers promptly; OS/camera/JVM/library scratch
copies follow 0008's documented best-effort cleanup limits. No QR payload or
image enters logs, errors, argv, saved state or clipboard. Camera hardware is
optional. Camera scanning is enabled in ordinary packages by default (owner
decision 2026-11-07); a package may be built without it. Physical-device
permission/lifecycle/cleanup validation (0012 §3) is still required before
release, but no longer gates the feature.

1.8. **App shell and preferences.**
- **Window.** The desktop app draws its own title bar without OS decorations:
  drag to move, double-click to maximize, minimize/maximize/close buttons and
  edge resize handles. Android has no title bar.
- **Preferences.** The app keeps one non-secret preferences file in its
  private state directory:
  - the theme (dark, light or follow the system);
  - the protection status the user last acknowledged;
  - on Android, whether screenshots are allowed (off by default; turning
    it on asks first, 0008 §3).

  It is bounded (at most 256 bytes), parsed strictly, written to a mode-0600
  temporary file and renamed into place, and never followed through a link.
  Any failure falls back to the defaults. It holds no vault data, name or path.
- **Reduced-protection acknowledgement.** 0008 §1.3–1.4's acknowledgement is
  explicit and remembered per protection status:
  - when protection is reduced, create/unlock/recover are refused until the
    user acknowledges the shown status;
  - a changed status asks again;
  - complete protection asks nothing;
  - the mode stays visible in security settings;
  - the locked screen shows a protection chip only while a reduced status
    awaits acknowledgement; it opens the status for review. An acknowledged
    or complete status shows no lasting chip (owner, 2026-11-06).
  - On Linux without screen-lock/sleep detection, 0008 §1.4's notice:
    - before use: it is in that acknowledgement and the pending protection
      chip;
    - while unlocked: a lasting mark on the lock button, whose label says
      screen lock and sleep do not lock QuickVault, and an "Idle only"
      auto-lock row in security settings.

    It is not a permanent banner. Nothing claims OS-triggered locking while
    it is unavailable.
  - The status is presented as a level (owner, 2026-11-07; plan 0045), with
    the checks behind it; the acknowledgement rule above is unchanged:
    *Maximum*: storage, swap and hibernation verified, with lock detection,
    clipboard clearing and process/memory protection; *High*: those three
    verified, something else missing; *Medium*: storage verified, swap or
    hibernation not confirmed; *Low*: storage not confirmed, or a known swap
    or hibernation gap; *Very low*: a known storage gap.
  - Android evidence: storage is verified when the OS reports file-based
    encryption active (`ENCRYPTION_STATUS_ACTIVE_PER_USER`) and a known gap
    when it reports none; swap is verified when storage is and the device
    launched with Android 11 or later (metadata encryption is then required,
    and zram stays in RAM); hibernation is verified (Android does not
    hibernate to storage). Anything else is unknown.
- **Files without typed paths.** Vault files, attachments, archives and
  snapshot-restore targets are chosen through the system picker: the Android
  Storage Access Framework, or the Linux xdg-desktop-portal FileChooser.
  - Linux accepts only local `file:` results; 0011 §4's no-follow and
    ownership rules still apply to the chosen path. Android uses native SAF
    document capabilities, never guessed filesystem paths or broad storage
    permissions. Document URIs and grants stay in the native adapter.
  - Linux: the portal refuses callers that are not dumpable, and the app is
    non-dumpable (0008 §1.1). The app therefore asks through a short-lived
    helper: its own binary re-executed in a picker mode, which holds no vault
    data and opens no vault. The request (kind, title, suggested name) goes
    over stdin, never argv; the bounded answer comes back over stdout and is
    checked like a portal answer (owner report, 2026-11-07; plan 0044).
  - The locked screen never shows a typed vault path: the vault list and the
    default folder cover create, unlock, recover and join, and a failed
    picker reports the missing desktop portal instead (owner, 2026-11-07).
    Only validation fixtures type a private path. Inside an unlocked vault, a
    path field appears only when no picker is available.
- **Inactivity.** The 5-minute inactivity lock (owner, 2026-11-17; it was
  60 seconds) counts any use of the window
  as activity: keys, clicks, typing, pointer movement, scrolling and touch.
  Pointer movement and scrolling are reported at most once a second, without
  positions, because the webview bridge forwards only click, input, change,
  key and focus events. A playing audio or video preview also counts as
  activity, reported the same way (owner bug report, 2026-11-15); a paused
  one does not. So does a running in-app recording (§1.9); an idle camera
  viewfinder does not. The app sees no activity while a system file picker
  is open, so the limit is then at least 5 minutes, and closing the picker
  (choosing or cancelling) counts as activity. Screen lock, sleep and lost
  protection still lock at once (owner bug report, 2026-11-15; plan 0058).
  On Android, switching to another app does not lock: the inactivity time
  keeps running, and the vault locks once it has run out, in the
  background or on return (0008 §1.4 background expiry; returning is not
  activity). Screen lock and a device that slept meanwhile still lock
  (owner report, 2026-11-17; plan 0069).
- **Paste and copy.** Text fields accept pasting through the system's own
  means (keyboard shortcuts, Android's long-press Paste, and on Linux a
  context menu with only Paste, Delete and Select All on editable fields);
  the page cancels copy and cut outside plain text fields being edited
  (shown values and protected inputs copy only through the app's clearing
  clipboard). Copying an empty or missing value shows "Nothing to
  copy" and leaves the clipboard alone; a clipboard replaced by another
  copy during the hold is reported as such, not as a missing clipboard
  (0008 §3; owner report, 2026-11-17; plan 0069).
- **Vault list** (plan 0041).
  - **Names (owner, 2026-11-06, refining 2026-11-05):** a vault has one
    name, the one stored (encrypted and synced) in its metadata.
    - Vault names are not secret: the app keeps a plaintext copy in its
      private list, refreshed at each unlock and rename, so the lock screen
      can show it.
    - A vault never opened on this device shows its file name until then.
    - Files are never renamed.
  - **Quick unlock turned off** (plan 0074): the private list also marks
    each remembered vault whose quick unlock the user turned off here, so
    its password unlocks offer nothing; a `quick=off` preference from before
    is ignored.
  - **Create:** a vault is created by name in a default folder; its file
    starts as `<name>.qvault`.
    - Linux: `$XDG_DATA_HOME/quickvault/vaults` (absolute only) or
      `~/.local/share/quickvault/vaults`, which the user may change.
    - Android and validation builds: the app's private `vaults/` directory.

    A name is 1–64 characters, without `/`, `\` or control characters, and
    does not start with a dot. An existing file is never replaced.
  - **Import (owner, 2026-11-05):** the system picker references a file
    where it is on Linux, without copying it. Android's document picker imports
    an independent private copy (plan 0049, implementation instruction
    2026-11-10): explain that edits in QuickVault do not update the selected
    document. Request a closed/exported vault, a valid unused local name, master
    password and explicit recovery-baseline acknowledgement. Stream bounded
    ciphertext into private staging, authenticate and fully verify it before
    fresh-local creation (0004 §5.4). Wrong passwords may retry the same staged
    candidate. Never overwrite a vault or write back to the provider. Lock,
    cancellation and stale picker/worker results cannot reopen a session.
  - **The list file:** a separate private file, never the preferences
    file. It is bounded (640 KiB; at most 64 remembered absolute `.qvault`
    paths of at most 4096 bytes, each with a copied name of at most 256
    bytes, and one default folder), parsed strictly
    (malformed lines ignored), never read through a link, and written to a
    0600 temporary file and renamed into place.
  - **What is listed:** the remembered paths, plus regular `.qvault` files
    directly in the default folder (at most 64, links skipped).
  - **Opening:** every listed path still passes 0011 §4's checks when opened.
    The list only removes paths when the user asks, and never deletes files.
  - **Switching (owner, 2026-11-07):** one vault is open at a time. On the
    desktop the title bar's vault name opens a switcher: the listed vaults
    (the open one marked), "Create a new vault" and "Join from another
    device". On phones the same choices open as a sheet of vault cards from
    the vault's tile at the top right of the item list (like an account
    picture); the
    open vault's card can lock it, and a card marks the vault with quick
    unlock, whose prompt opens as soon as it is chosen (owner, 2026-11-07;
    plan 0045). Settings has "Switch vault" on every platform. Every choice
    locks the open vault first, then opens the locked screen on the chosen
    vault or in the chosen mode. While a form holds unsaved input the
    choices are disabled and say why; switching never discards input.
- **Item editor.** A new item starts from one box, "What are you saving?".
  - The guess runs on the device. Nothing is looked up online.
  - The box is a protected input, since people paste card numbers into it.
    For a card, only its brand, last four digits and checksum validity are
    shown, and the number moves into the protected card-number field.
  - The card-number input shows what the user types, grouped like the card,
    so it can be checked. The value is still stored protected. A saved
    number shows only its last four digits until the user focuses the input
    to edit it; a start-box number goes into the input like a typed one
    (plan 0078).
  - Values derived from protected fields are limited to:
    - a card number's brand, last four digits and validity;
    - whether a protected field has a saved value.
  - While the card-number input has focus, the card preview shows the
    digits typed so far in their places, the rest as dots, so it follows the
    typing. The page script copies them from that input, never from Rust.
    The copy is wiped when focus leaves, on lock and when the window is
    hidden; the preview then shows only the last four digits again (owner,
    2026-11-07).
  - Every protected field is one input, edited in place: masked for
    one-line values (the card number shows its digits), with Show and, for
    a password, the generator beside it on the right. A saved value shows
    as dots until the user focuses the field or presses Show, which puts it
    into the input (0008 §4.4); a generated or start-box value is in the
    input like a typed one. There is no separate "Saved" or "Generated"
    display and no "Change" button; an emptied input keeps the saved value
    (owner feedback, 2026-12-01; plan 0078).
  - "Show for 30 seconds" on a protected value (a password, a card's
    security code or PIN, a protected custom field) unmasks the same input:
    the value stays through Show, Hide and the expiry. Hiding the
    window masks it again and keeps it (owner report, 2026-12-01; plan
    0077).
  - Typed passwords get no strength meter in the item editor. Generated ones
    show the generator's exact entropy, and "Use it" puts the value into
    the field's input.
  - A Wi‑Fi item's page can show a `WIFI:` join QR code. It contains the
    password, so it is an explicit 30-second reveal under 0008 §4.
  - **Two-factor codes** (owner, 2026-11-20; plan 0073). A login's editor
    always has a "Two-factor code" row under its fields: "Set up" while it
    has none, otherwise the current code with "Replace" (the field's menu
    removes it). Other types reach the same sheet through "Add a field"
    ("Two-factor code" or the one-time-code kind), which never adds an empty
    code field. "Set up" opens a sheet in the order sites present
    it: "Scan the QR code" where a camera scan exists (Android), then one
    protected input for the setup key as sites print it (spaces, dashes,
    any case) or a pasted `otpauth://` link. Rust checks the input once
    typing pauses, never per keystroke; the page receives only whether it
    is valid, the current code and its seconds left, so the user can finish
    the site's setup. "More options" (digits, period, algorithm) applies
    to a key only and is closed by default. Adding stores 0003 §5.4's URI.
    A scanned code must be an `otpauth://` link (a UTF-8 header is
    accepted); it is added at once, the scan being the user's choice, and
    any other code is refused in the sheet and not kept.
    The start box recognizes a pasted `otpauth://` link as a login with
    that code, named from the link's issuer, with its account as the
    username. In the entry view the code shows without a reveal, grouped
    (for example "123 456"), with a ring for its own period; a click copies
    it. The setup key and URI never show in the view.
  - Tiles show the colour token of 0003 §5.5.
- **Spaces** (owner request, 2026-12-12; plans 0080, 0082, 0083). The app shows
  the vault as five spaces, Vault, Tasks, Canvas, Files and Notes, under 0016: a
  space button in the desktop title bar (Ctrl+1 to Ctrl+5), and on phones a space tab first in
  the tab bar (tap, hold, or hold and slide to switch). Holding that tab
  opens the space menu, no longer the vault switcher, which stays on the
  vault tile. Generator, Sync and Settings keep their tabs.
- **Item types and list loading** (owner, 2026-11-11; plan 0051). The
  sidebar always lists the new-item picker's five types (Logins, Cards,
  Wi-Fi, Notes, Other; 0003 §5.1) with exact counts, zero included. Choosing
  a type, group or filter, turning a page or a new vault revision never
  blanks the list: the previous rows stay until the new page lands (in place
  of it, so §7's page bound holds), then title, count and rows change
  together. Only a load over 250 ms dims them, and they take no clicks
  meanwhile. Popovers (command bar, group pickers) read in a lane of their
  own (shared only with the sidebar's type counts, which the shell keeps
  as numbers) and never take the list's or the sidebar's groups page.
- **Item list actions** (owner, 2026-11-07; plan 0044). A right click on an
  item row opens its menu (open, copy the first field or the password,
  copy its two-factor code, colour, move, select, move to the trash)
  without opening the item. A row's copy menu also lists its two-factor
  code. Copying one copies the current code, never the key; a code field
  that cannot make codes is not listed (owner, 2026-11-20).
  Multi-select: Ctrl/⌘-click toggles a row, Shift-click selects a range, a
  Select button in the list header (desktop) and, on touch screens, holding
  a row for about half a second (Android has no Select button; owner,
  2026-11-07, plan 0045) show check circles and a selection bar with select
  all, colour, move and trash; a tap then toggles a row. Escape or Back leaves the selection. Each batch action is
  one transaction (all or nothing); trashing offers Undo. Groups are not
  batch-selectable.
- **Sync receipt** (owner, 2026-11-07; plan 0044). A running sync shows its
  progress. When it ends, the result becomes a receipt docked at the bottom
  of the window, not a modal: up to date, or what this device received
  (added, changed and trashed items, each openable), whether the other device
  confirmed receipt, and any error, keeping 0005 §6.5's separate facts. A
  clean result closes by itself after 6 seconds unless it is clicked or
  focused (the webview bridge forwards no hover events). Conflicts keep it open with an action that opens their
  comparison. The change list is computed on this device from item
  summaries before and after the round; nothing extra is exchanged.
- **Conflict comparison** (owner, 2026-11-07; plan 0044). A conflicted record
  is shown as one comparison: a column per version (time and state) and a
  row per property, including colour, group, type and expiry, and a field's
  name, type, hidden setting and position. Equal values
  appear once; different ones side by side. Protected values are compared on
  the device and shown as same/different, revealed per version under 0008
  §4. Versions with no visible difference say so, and each stays choosable.
  Resolving still chooses one complete version (0005 §2.5). A conflicted entry's page and every item list
  with conflicts link to the comparison (plan 0045).
- **Groups and the last group** (owner, 2026-11-15; plan 0063). Where the
  sidebar lists no groups (phones, narrow windows), "All items" and every
  group offer the top-level groups as chips to switch directly; the current
  one is marked, and choosing it again returns to "All items". A "New group"
  chip ends the row, also before any group exists. Chips show each group's
  colour; a group's actions (new subgroup, rename, colour, move, delete) are
  in its list header on every layout, and Settings links to the trash. Unlocking a vault opens the group it last
  showed on this device, or "All items" when that group is gone. The app
  keeps this per device in its own data directory, sealed under the vault's
  `device-view` key (0002 §3.3): without VK the file names no vault and
  holds no readable vault data, and a key rotation forgets it. Each board's
  last zoom and position are kept the same way, in a file of their own
  (0016 §4.8).
- **Quick unlock first** (owner, 2026-11-07; plan 0045). Where quick unlock
  is enrolled for the selected vault, the locked screen offers it first: the
  system prompt opens by itself when the app starts or returns to the
  foreground (not after a manual lock), only once the locked screen itself
  is drawn, and the master password field below
  stays usable, unfocused, after a dismissal. Each vault has its own
  enrollment, independent of the others (0002 §5.1; owner, 2026-11-20,
  plan 0074). After a master-password unlock on a device that supports it,
  with no enrollment for this vault and quick unlock not turned off for it,
  the app asks the system to enroll biometric quick unlock with that
  password; dismissing skips it until the next password unlock. A vault's
  Settings shows and changes only its own quick unlock; turning it off
  stops the offer for that vault only. At the device limit (16) enrolling
  is refused with a message to turn one off first. Removing a vault from
  this device's list removes its enrollment. The device-credential policy
  is offered only in Settings.
- **Sync page** (named Devices before 2026-11-07). It names the vault that
  will be synced, with a way to change it, because phones show no title
  bar; the code window and a running sync name it too. Two large choices,
  "Show a code" and "Scan a code" (or "Type a code" without a camera),
  stacked on phones; typing a code stays available as a button (owner,
  plan 0045).
- **Attachment previews** (owner, 2026-11-07; plan 0044). The item page shows
  the entry's attachments as a FILES shelf (with their count) and an add
  tile. Each file has its own menu, from a button always shown on its tile,
  a right-click or a long press: its name and size, Open, Save a copy and
  Remove, which asks for confirmation naming the file (plan 0075). Where the
  system file dialog exists, choosing a file to add and saving a copy open
  it at once; otherwise (a typed path, Android's document picker) the Files
  screen takes that choice. The Files screen lists each file with its type
  and size and labeled Open, Save a copy and Remove actions. Opening one previews
  it in a full-window viewer under 0003 §6.4: images (fit or actual size,
  panning), audio and video (the app's own player: play/pause, seek, time,
  mute and volume; for video a full-screen button: on desktop it makes the
  window full screen, on Android the player itself becomes the engine's
  full-screen element, shown over the whole app window with the system bars
  hidden, and the button, Back, closing the preview or leaving the app ends
  it; the controls hide while video plays under a still pointer; the audio
  card's bars rest until playback starts, then follow the playing sound
  where the engine can analyse it cleanly, otherwise a decorative loop while
  playing, 0003 §6.4), text
  (reader), PDFs (pages in one scrolling column; zoom 50–400 % over fit
  width or fit page, by buttons, keys, Ctrl+wheel and pinch, keeping the
  point in view; rotation in quarter turns; previous/next page and a page
  number field with the current page; Find with highlighted matches,
  0003 §6.4), archives (one folder at a time with a path back, a file
  opened in the viewer with Back, Save a copy of one file and Add to
  Files, 0003 §6.4, 0016 §6.3). Other types offer only
  saving a copy. Verify through bounded protected chunks and serve authenticated
  ranges through an unguessable per-preview token on the app's in-process
  `qvmedia` scheme (0003 §6.4, 0008 §4), never a plaintext file or whole-media
  response. Closing, navigating away, lock and hiding the window revoke the
  source. CSP img/media allow only self and that scheme's origin, plus `blob:`
images that the page assembles from range fetches (0003 §6.4). On Linux,
  media plays from renderer memory instead (0003 §6.4), so the CSP also allows
  `blob:` media and a fetch from that scheme. No autoplay; an opened preview may load its media before play
  to show the first frame and duration (0003 §6.4). Explicit replay after the
  end uses a fresh memory source on Linux (0003 §6.4), as does a backward seek
  after the end; seeking restores the chosen position while paused. A pointer
  gesture beginning on the player must not close the viewer when released over the
  backdrop; an ordinary backdrop click still closes it. Large or
  unmeasured image decodes use a size/dimension explanation and explicit Load
  image action rather than silently consuming a large allocation. Framework,
  kernel, media-engine and GPU copies retain 0008's best-effort limits.
- **Large data** (owner, 2026-11-15; plan 0059). Large work warns rather than
  failing early: attaching a file over 256 MiB asks for confirmation, naming
  its size; a LAN sync or join that will receive over 256 MiB names the size
  before receiving and shows progress while it does. The Linux viewer refuses
  non-MP4 media over 256 MiB with a "save a copy" explanation (0003 §6.4).
- **Snapshots** (plans 0059, 0060). Security settings list the vault's snapshots
  (time, kind, the space each keeps) with restore to a new vault, and say that
  snapshots live in the vault file, so an exported archive is the backup
  against losing it. Emptying the trash, deleting an item permanently,
  removing an attachment and purging history name how many snapshots contain
  the data and remove them too unless "Keep in snapshots" is chosen (0007
  §3.3). Each snapshot can be deleted, and "Delete all" removes every one
  after a confirmation naming how many there are and the space they use. When
  a change was saved without its snapshot for lack of room, the change's
  notice says so.
- **Storage** (plan 0060). Settings show the vault file's size, the space
  inside it that compaction can free, the space snapshots use and the
  volume's free space, with "Compact now" (0004 §1.4). Compaction also runs by
  itself after large deletions.
- **Android shell** (owner, 2026-11-07; plan 0044). The app's content stays
  clear of the status bar, display cutout, navigation bar and keyboard; the
  system bars use the theme's colours. Back does what Escape does (closes a
  menu or viewer, closes the capture sheet as its close button does,
  cancels a running sync code window or closes its receipt, leaves a
  selection, cancels a form, goes up one screen, leaves
  create/recover/join), wherever focus happens to be: an Escape outside the
  open dialog goes to that dialog (owner report, 2026-11-30, plan 0075 D20). While the on-screen keyboard is open, the tab bar is
  hidden (plan 0062). Where nothing is left to go back to, the first
  Back says that another Back closes QuickVault, and only a second Back within
  2 seconds closes it.

1.9. **In-app capture** (owner request, 2026-11-29; design delegated; plan
0075). An editable item can take a photo or record a video or audio inside
the app, kept in memory until it is encrypted into the vault (0003 §6.5).
- **Where.** The item's FILES shelf "Add" tile offers Choose a file, Take a
  photo, Record a video and Record audio; the Files screen offers the
  same. Capture needs a saved item with a single head, like any attachment.
- **The sheet.** One capture sheet on every platform, drawn by the app over
  the whole window: close, a "Kept in memory" note, the live viewfinder (a
  front camera mirrored on screen, not in the file), Photo · Video · Audio,
  the shutter, a camera switch when there is more than one camera, a timer
  and size while recording (not for a photo), and live levels for audio.
  A photo holds on screen the moment the shutter is pressed (the frame it
  is), then shows for review with Retake and Use photo; a recording plays in the review with
  §1.8's player controls (play/pause, seek, time, mute and volume, no full
  screen), its length and size shown, with Record again and Save. Audio has
  no picture, so its stage is a soft panel rather than the camera's black,
  and its review fills it with a large Play button over level bars that
  follow the sound while it plays (owner report, 2026-11-30). It plays from the
  sealed memory under the preview rules (0003 §6.4, §6.5), keeps playing
  while it saves, and its route ends with the review. The name is prefilled from the kind and local time
  ("Photo 2026-11-29 14.05.jpg") and can be changed. Errors name the cause
  and what to do (no camera or microphone, access denied, in use by another
  app, not supported by this system's web engine).
- **Permission.** Camera and microphone are asked for only when a sheet
  needs them, never at startup, and only for its kind (0008 §4). Android asks
  its runtime CAMERA or RECORD_AUDIO permission then; like the QR scan's
  prompt (§1.7), that prompt defers only background expiry, for at most 30
  seconds. The QR scanner stays native.
- **Engines.** Recordings are encoded with WebCodecs everywhere; no engine's
  `MediaRecorder` is used. Chromium engines (Android System WebView, WebView2)
  read the camera and microphone with `MediaStreamTrackProcessor`; WebKitGTK
  copies the shown frames through a canvas and takes the sound from an
  AudioWorklet. The page sends the encoded data to Rust as it is produced and
  keeps no recording; Rust writes the MP4 when it is saved, timing sound by
  the codec's frame lengths. A system without H.264 encoding, or without
  these engine features, says that recording is not supported there; photos
  need only the camera. With WebKitGTK's compositing turned off
  (`WEBKIT_DISABLE_COMPOSITING_MODE`), the engine can freeze while recording
  video, so the sheet offers no video there and says why; photos and audio
  still work (WEBKIT.md W14).
- **Lifecycle.** Closing the sheet, navigation, lock, screen lock and sleep
  end the capture and discard unsaved content. Hiding the window or leaving
  the app stops the camera and microphone at once; what was recorded waits in
  the review until the user saves or discards it, or the vault locks. A
  recording stops at its bound (0003 §6.5) and says so.

### 2. Platform priority

Android is the primary mobile target and Linux is its initial desktop companion;
both participate in initial development and the first usable app milestone.
Windows follows. iOS is desirable later, followed by macOS; evaluate BSDs with
the CLI as the likely first target. Initial Android/Linux delivery MUST NOT
depend on iOS packaging or feature parity, and mobile MUST NOT be deferred
behind the remote service.

**Supported Android baseline** (the "supported" devices of 0002 §1.3 and
0004 OQ1): arm64, Android 10 (API 29) or later, at least 4 GB of RAM, which
covers ordinary phones from about 2019 on. One such device is the low-end
target; benchmarks need no named models. Older or smaller devices are not
supported targets.

**Android dev app** (owner, 2026-11-30; plan 0076). Debug builds install as
their own app, `org.quickvault.app.dev`, named "QuickVault Dev" with a DEV
band on its icon, beside the release app `org.quickvault.app`. The two never
share data, vaults, keystore keys or autofill registration, so dev testing
on a phone cannot touch its production install. Desktop debug and release
builds keep one data location: the owner's daily desktop app is the source
build, and separate dev data would hide its vaults.

### 3. CLI (v1)

The full command set is specified in [0011](0011-cli.md).

- **Unlocking (v1):** every command that needs the vault prompts for the
  master password and locks again when it exits. No background agent in v1;
  an `ssh-agent`-style agent MAY be added later.
- Protected values are never printed unless `--reveal` is passed. By default
  `copy` puts them on the clipboard (with auto-clear, 0008 §3) and `show`
  masks them.
- Password prompts read from the TTY, never from arguments or environment
  variables.

### 4. Mobile autofill

The OS controls how password managers plug in:

- **Android:** an `AutofillService` (and Credential Manager provider) is a
  Java/Kotlin class declared in the manifest, which the OS instantiates in the
  app's process when a form needs filling.
- **iOS:** a Credential Provider *Extension*: a separate app extension
  target with its own process and a strict memory limit (~120 MB).

This is a packaging/OS constraint, not a language one: the logic can be Rust.
Plan:

4.1. The Tauri 2 + Leptos app provides the shared UI, including standard webview secret-input
controls under 0008 §1.1/§4.4. Native OS autofill, keystore, biometric and
lifecycle entry points remain platform adapters. No native password dialog
is required solely to avoid framework-managed memory copies.

4.2. Autofill logic (matching, unlock, fill) lives in Rust (`qv-platform`).
The OS-facing entry points are the **thinnest possible glue**: on Android a
minimal class forwarding to Rust via JNI (or pure Rust via `jni` if feasible);
on iOS a minimal extension linking the Rust static library.

4.3. Autofill uses an implemented authenticated platform-wrap backend. If it
is unavailable/expired or a full KDF exceeds extension limits, hand off to the
main app for its unlock flow; never weaken the vault KDF. Process separation
uses an authenticated OS-protected channel with short-lived scoped results,
not a shared plaintext key file. Verify app signing identity and web origin using
platform association APIs; never match by app label, substring or unverified
custom scheme. Require choosing an unresolved credential version before filling.

4.4. **Android profile.** Identity matching is exact; no fill ever depends
on titles, labels, activity names or URL substrings.

- *App identity* is the requesting activity's package name as reported by the
  system (`AssistStructure` activity component), plus the SHA-256 digests of
  its complete current signing-certificate set read from the package manager.
  An entry carries an app identity as a `url` field
  `androidapp://<package>#sha256=<hex>[,<hex>…]` (lowercase hex, at most 8
  digests). It matches only when package and digest set are equal. An
  identity without digests, or with a malformed or partial set, never matches.
  Linking an app to an entry is an explicit, confirmed user action that uses
  the OS-verified values and warns that QuickVault cannot confirm the app
  belongs to the service.
- *Web origin* is accepted only from a browser on a built-in allowlist pinned
  by package and exact signing-digest set. Entries are added only from digests
  observed on a validated device; another app's claimed web domain is ignored.
  A stored `https://` or `http://` URL matches only on an equal scheme,
  lowercase ASCII host and port (defaults 443/80). There is no subdomain,
  parent-domain or registrable-domain matching. Userinfo, non-ASCII and
  percent-encoded hosts, IPv6 literals and custom schemes never match.
  Digital Asset Links association is deferred: it needs a network fetch, which
  this offline profile does not perform.
- *Handoff:* the autofill service returns only an authentication entry with a
  generic label. Its immutable explicit intent targets a non-exported activity
  and carries a one-shot random token (at least 128 bits) for a single
  in-process request. The token can be claimed at most 120 seconds after the
  request; a claimed request expires at most 10 minutes after the request,
  after which its result is never delivered and is zeroed. Request identity and
  results never travel in intent extras. The shared app shows the requester,
  requires unlock and an explicit choice (including a version of a conflicted
  entry), and returns only the chosen username/password for the requested
  fields. The handoff activity re-reads the requester's signing digests before
  returning the dataset. A lock after the request is bound to an unlocked
  session cancels it.
- *Availability:* autofill is on wherever Android supports it (Android 11+,
  once the user picks QuickVault as the autofill service); 0012 §3's device
  validation is release evidence, not a gate (owner decision, 2026-11-07).

### 5. Desktop specifics

- Single-instance; support manual and inactivity locking independently of OS
  notification services. Lock on screen lock/sleep via available OS signals
  (for example logind/D-Bus on Linux, WTS session notifications on Windows).
  On Linux this automatic OS integration is optional: detect and prominently
  disclose its absence, with 0008 §1.3–1.4's reduced-protection acknowledgement,
  while allowing local create/unlock/recovery. Never claim unavailable signals
  are monitored. Failure/loss must not disable manual or inactivity locking.
- Quick unlock: only a validated backend with the authentication and backup
  behavior specified in 0002 §5; unavailable backends remain disabled.

5.1. **Windows profile** (owner-delegated, 2026-11-12, plan 0052). The
baseline is Windows 10 22H2 or Windows 11 on x86_64 with the WebView2
Evergreen runtime.

- **Owner-only files (0004 §1.1).** Trusted SIDs are the current user,
  LocalSystem, BUILTIN\Administrators and TrustedInstaller, the
  counterparts of root.
  - A vault file or another private file is a regular file and not a reparse
    point. Its owner is a trusted SID. It has a DACL, and every allow ACE
    names a trusted SID. An unknown ACE type fails closed.
  - A vault's parent directory is owned by a trusted SID. No other SID has an
    allow ACE with write-class rights: add file, add subdirectory, delete
    child, delete, write DAC, write owner, generic write or generic all.
  - A private application directory follows the same rule and is not a
    reparse point.
  - New files and directories get a protected DACL with one full-control ACE
    for the current user, owned by the current user.
  - An explicitly chosen user file (0011 §4 path rules) has no reparse point
    on its path. No other account may delete, rename or re-permission any
    folder above it. Its own folder gives other accounts no right to add or
    remove entries.
- **Identity, locks and replacement (0004 §1.3).**
  - File identity is the volume serial number plus the 128-bit file ID.
  - The process lock is a byte-range lock far beyond SQLite's lock bytes.
  - Directory locks are session-local named mutexes.
  - Renames never replace (write-through), except for anchor metadata.
  - A file is never renamed while SQLite holds it open. The connection is
    closed, the file renamed under the retained lock, and the connection
    reopened with full hardening.
- **Lifecycle (0008 §1.4).** On Windows, lock and sleep monitoring is
  required, unlike the optional Linux integration above.
  - Monitoring uses WTS session notifications for this session and power
    suspend broadcasts.
  - Screen lock, console disconnect and remote disconnect lock the session.
    Logoff, end of session and loss of the watcher are protection loss.
  - A session that is already locked when the watcher is installed locks.
  - Failure to install the watcher blocks unlock.
- **Clipboard (0008 §3).** The text is offered with the
  `ExcludeClipboardContentFromMonitorProcessing`,
  `CanIncludeInClipboardHistory = 0` and `CanUploadToCloudClipboard = 0`
  formats.
  - Ownership is the clipboard sequence number. A change is
    `ClipboardReplaced`, because consumption cannot be confirmed.
  - Expiry clears the clipboard, and zeroes the OS copy first, only while the
    clipboard is still owned.
- **Protection evidence (0008 §1.2–1.3).**
  - Storage, swap and hibernation evidence is unknown, so the
    reduced-protection acknowledgement applies.
  - Disabling core dumps and debugger attach is reported as unsupported.
  - Memory pages are locked with `VirtualLock`.
- **Locations.**
  - Application data is device-local, never roaming:
    `%LOCALAPPDATA%\QuickVault\` with `vaults`, `anchors`, `snapshots` and
    `state`.
  - The CLI configuration is `%APPDATA%\QuickVault\config.toml`.
  - Vault file names derived from vault names also refuse `<>:"|?*`, a
    trailing dot and the reserved device names (CON, PRN, AUX, NUL, COM1–9,
    LPT1–9).
  - Network and removable drives produce the 0004 §1.1 warnings.
- **Disabled features.**
  - Quick unlock: no Windows backend is specified or validated (0002 §5.2).
  - Autofill: no desktop autofill exists (OQ2).
- **Console input (§3).** Console input reads the console with echo and
  line input off and edits lines itself, so the console keeps no history of
  secret lines.

### 6. Early cross-platform framework validation

Tauri 2 with a Leptos page (client-side rendering, WebAssembly) and standard
webview input controls is the owner's selected shared UI framework
(2026-11-17, replacing Dioxus selected 2026-10-26; 0008 OQ2). Validate integration on
Android and Linux during phase 1, before building the full application.
Demonstrate shared vault-list and entry-editing flows against the same core,
offline persistence, bounded secret-input cleanup and lifecycle
locking/cancellation on an Android device. Check access to keystore/biometrics, clipboard and the autofill service
entry point; identify required adapter/packaging work and benchmark unlock and
memory budgets. A successful empty app build is insufficient evidence of fit.
Feature-specific release gates still apply; this feasibility work does not
require shipping every adapter or implementing iOS first.

Document integration/security gaps and address them in the relevant phase;
do not infer complete framework-memory erasure or require a replacement renderer
merely because internal copies are outside application control. Active-content,
session, OS and release requirements remain in force. A framework replacement
requires a new owner decision; do not create separate Android/Linux app UIs.

Owner decision, 2026-11-17: the Dioxus desktop/mobile renderer is replaced
by Tauri 2 with a Leptos frontend compiled to WebAssembly, so the app runs
fully in process with no listening sockets (plan 0070). One shared UI
remains. Plan 0071 carried out the migration for 1.2.0 (owner, 2026-11-17:
continue through the phases and test the result); the validation above
applies to the new app on Android and Linux.

The [Tauri 2 documentation](https://v2.tauri.app/) describes Android and iOS
support with the platform WebView; the earlier [Dioxus mobile guide](https://dioxuslabs.com/learn/0.7/guides/platforms/mobile/)
covers the previous framework. Android's [autofill service requirements](https://developer.android.com/identity/autofill/autofill-services)
and Apple's [credential-provider extension requirements](https://developer.apple.com/documentation/authenticationservices/ascredentialproviderviewcontroller)
remain OS integration work. These sources establish platform mechanisms, not
QuickVault implementation readiness or validation (consulted 2026-10-24).

### 7. Authenticated LAN and bounded views (0047)

The owner approved this section and applicable §1 LAN/input presentation
amendments for implementation on 2026-11-09; other Draft scope stays Draft.

For lan/2 password enrollment, B enters the password before authentication;
A's comparison/vault-name approval also requires its vault password. Verify
A locally before replying; allow local typo correction within the same absolute
deadline without a remote credential retry. Recovery words on B select
key/enroll and require no password on either device. Existing unlocked copies
use key/sync without comparison/password prompts. All enrollment paths confirm
the received vault name/destination before publication. Show incompatible-peer
errors without offering an insecure legacy fallback. Report possible key
disclosure, peer receipt, local publication/commit and anchor errors accurately.
Clear controls/pending answers on use, cancellation, lock, background expiry or expiry
and reject late results by form/session epoch (0008). No secret goes into argv,
logs or non-secret UI preferences. No extra password prompt after transfer.

Browse/search/sidebar/trash/conflicts/All items consume 0004 §7's bounded page
APIs. The item, trash and conflict lists scroll continuously over a window
of at most 32 consecutive pages (1,024 rows, 8 MiB of row text): the next
page loads as the list's end comes into view. A full window is not trimmed
while it scrolls (removing rows above the viewport would move the list);
"Show more" replaces it with the next window, and "Back to the start"
returns. A vault change reloads the window as far as it was read before
showing it, so an edit keeps the user's rows. Other lists keep one page;
selected detail is extra. Do not rebuild a full All items vector or
accumulate pages beyond that window. Stale results
are discarded and a changed-snapshot result is surfaced/restarted explicitly.

## Security Considerations

OS entry points and native adapters are part of the trusted client, with bounded
authenticated IPC and session cancellation (0008). Validate packaging, access
groups, backup exclusions and locking on each target. Framework support alone
does not establish input cleanup, keystore enforcement or autofill-origin trust.

## Open Questions

1. CLI agent process (post-v1): design and IPC security.
2. Minimum OS adapter/autofill glue and lifecycle integration per OS.
   Android autofill glue is specified in §4.4 (2026-11-02); other OSes remain open.
3. **Framework choice resolved 2026-10-26 (owner):** use Dioxus and standard
   webview input. Phase 1 (§6) validates integration and records gaps; it does
   not reconsider native input or a custom engine just for memory-copy concerns.
   Superseded 2026-11-17 (owner): Tauri 2 + Leptos with the same standard
   webview input (§6, plan 0071).

## Changelog

- 2026-12-19: §1.8: archives in the viewer (owner request, plan 0089).
- 2026-12-18: §1.8: the PDF viewer's reader controls (page navigation,
  fit page, rotation, Ctrl+wheel zoom; owner request, plan 0088).
- 2026-12-15: §1.8: the preferences file records whether screenshots are
  allowed on an Android device (owner request, plan 0085).
- 2026-12-12: §1.8: a fifth space, Notes (0016 §7; owner request, plan
  0083), with Ctrl+5.
- 2026-12-12: §1.8: a fourth space, Files (0016 §6; owner request, plan
  0082), with Ctrl+4.
- 2026-12-12: §1.8: boards' last views are kept per device like the last
  group (0016 §4.8; owner feedback, plan 0080).
- 2026-12-12: §1.8: spaces (Vault, Tasks, Canvas; 0016) with the desktop
  space button and the phone space tab; holding the first tab opens the
  space menu instead of the vault switcher (owner request, design
  delegated, plan 0080).
- 2026-12-01: §1.8 item editor: every protected field is one input edited
  in place; a saved value loads on focus or Show; no "Saved"/"Generated"
  displays or "Change" (owner feedback, plan 0078).
- 2026-12-01: §1.8 item editor: Show on a typed protected value unmasks the
  same input, so the value stays; hiding the window masks it and keeps it
  (owner report, plan 0077).
- 2026-11-30: §1.8 Android shell: Back reaches the open dialog wherever
  focus is, so it closes the capture sheet like its close button (owner
  report, plan 0075 D20).
- 2026-11-30: §1.9: a photo holds on screen the moment it is taken and
  shows no recording timer (owner report on the phone, plan 0075 D19).
- 2026-11-30: §2: Android debug builds are a separate "QuickVault Dev" app
  (`org.quickvault.app.dev`, DEV icon band); desktop keeps one data
  location (owner request, desktop delegated, plan 0076).
- 2026-11-30: §1.9: the audio review fills a soft stage with a large Play
  button over level bars, not a small card on the camera's black; reviews
  show the length with the size (owner report, plan 0075 D18).
- 2026-11-29: §1.8: each FILES shelf file has its own menu (Open, Save a
  copy, Remove with a confirmation naming it); the system file dialog opens
  at once where there is one; the Files screen's labeled actions. §1.9: a
  recording plays in the review before saving (owner request, design
  delegated, plan 0075 D12–D14).
- 2026-11-29: §1.9: in-app photo, video and audio capture (sheet, entry
  points, permissions, engines, lifecycle); §1.7: only an armed capture sheet
  gets the webview camera; §1.8 Inactivity: a running recording counts as
  activity (owner request, design delegated, plan 0075).
- 2026-11-20: §1.8: quick unlock per vault: each vault's enrollment, offer
  and Settings are its own, replacing the one-enrollment rule of
  2026-11-19; "turned off" moves from the preferences file to the vault
  list (owner report, plan 0074).
- 2026-11-20: §1.8 item list actions: a row's menu and copy menu copy its
  current two-factor code (owner request).
- 2026-11-20: §1.8 item editor: two-factor codes get a login row, a
  setup sheet (scan, setup key or link, live code), start-box links and a
  visible code in the view (owner report, plan 0073).
- 2026-11-19: §1.8: the device keeps one quick-unlock enrollment; the
  post-unlock offer needs none on the device, and another vault's Settings
  names the holder and offers to move it (owner report, plan 0072).
- 2026-11-19: §1.8 previews: images over 64 KiB load through range fetches
  into a `blob:` image; list residency is a scrolling window of at most 32
  pages instead of three pages, with "Show more" beyond it (owner report,
  plan 0072).

- 2026-11-18: §6: the migration is complete in 1.2.0 (plan 0071); Dioxus is
  no longer shipped.
- 2026-11-17: client table, §1.8 previews, §4.1, §4.3, §6: the shared UI is
  Tauri 2 + Leptos; previews use the in-process `qvmedia` scheme; no listening
  sockets (owner decision, plan 0071).
- 2026-11-17: §6: owner decision to replace the Dioxus renderer with Tauri 2
  and Leptos, with no listening sockets (plan 0070); Dioxus remains shipped
  until the migration completes.
- 2026-11-17: §1.8: 5-minute inactivity lock; on Android leaving the app
  locks only when that time runs out (0008 §1.4); paste in text fields
  (Android long press, Linux editing-only context menu); "Nothing to copy"
  and clipboard-replaced notices; §7 LAN prompts clear on background expiry
  (owner report, plan 0069).
- 2026-11-15: §1.8: group chips on narrow layouts; the last group per vault,
  kept per device and sealed under `device-view` (owner request, plan 0063).
- 2026-11-15: §1.8 conflict comparison: field names, types, hidden settings
  and order count as visible differences; every version stays choosable
  (owner QA, plan 0062).
- 2026-11-15: §1.8 Android shell: Back cancels a running sync code window or
  closes its receipt; the tab bar hides while the keyboard is open (owner
  QA, plan 0062).
- 2026-11-15: §1.8: the audio card's bars rest until playback starts and
  follow the playing sound where the engine can analyse it cleanly (owner
  request, plan 0061).

- 2026-11-15: §1.8 snapshot deletion (one or all), the skipped-snapshot notice and the Storage settings with compaction (owner request, plan 0060).

- 2026-11-15: §1.8: large-data warnings and the 256 MiB Linux media preview
  bound; snapshot listing and the deletion choice for snapshots (owner
  request, plan 0059).
- 2026-11-15: §1.8 Inactivity: a playing audio or video preview counts as
  activity (owner bug report, plan 0058).
- 2026-11-15: §1.8 Inactivity: an open system file picker lengthens the
  inactivity limit to 5 minutes; closing it counts as activity (owner bug
  report; limit delegated by the owner, standing 2026-11-02; plan 0058).
- 2026-11-14: §1.8: video full screen on Android (the player element, system
  bars hidden; button, Back, close or leaving ends it) (owner, 0057).
- 2026-11-14: §1.8: backward seek after EOS uses a fresh memory source on
  Linux and preserves the paused state and selected position (owner, 0057).
- 2026-11-14: §1.8: Linux replay reconstructs its memory source; releasing a
  player-control gesture over the backdrop keeps the viewer open (owner bug
  reports, plan 0057).
- 2026-11-14: §1.8: the viewer has the app's own media player (window full
  screen for video on desktop); Linux plays media from memory (0003 §6.4);
  opened audio may load before play (owner request, plan 0057). Still Draft.
- 2026-11-14: §1.8: an opened video preview preloads to show its first
  frame; audio preload stays none (owner request, plan 0057). Still Draft.
- 2026-11-14: §1.4: the optional remote service (phase 4) is not planned
  (owner request). No other requirement changes. Still Draft.
- 2026-11-12: §5.1 Windows profile: ACL owner-only rules, identity and
  locks, required WTS/sleep lifecycle, clipboard exclusion formats, unknown
  persistence evidence, device-local locations, quick unlock disabled
  (owner-delegated, plan 0052). Still Draft.
- 2026-11-12: §1.4: Windows is delivery phase 3 and the optional remote
  service phase 4 (owner request; roadmap 0002 revision).
- 2026-11-11: §1.8: fixed sidebar types with Other and Wi-Fi; list swaps
  without blanking while a page loads (owner request, plan 0051; details
  owner-delegated). Still Draft.
- 2026-11-10: §1.8 permits native Android document capabilities and specifies
  explicit private-copy/baseline consent for verified vault import (0049).

- 2026-11-10: Define browser-compatible bounded preview transport, on-demand
  playback and explicit large-image loading under the exact listener CSP (0050).
- 2026-11-09: Escape misleading bidi/invisible controls for display while
  preserving editor/source text and legitimate RTL joiners (T3-04, plan0050).
- 2026-11-09: Specify two-device LAN password approval, phrase enrollment and bounded frontend pages.

- 2026-11-08: §1.8: the automatic quick-unlock prompt waits until the
  locked screen is drawn, and the app's page is covered while in the
  background until the frame after its pending update on return, so a
  screen from before a lock never shows (owner bug report, plan 0045).
- 2026-11-07: §1.8: Devices is renamed Sync and names the vault being
  synced; the phone switcher opens from the vault's tile at the top right
  of the item list (owner feedback, plan 0045). Still Draft.
- 2026-11-07: §1.8 vault list: on phones the vault's name above the list
  and a held Vault tab open a vault switcher sheet with a lock action
  (owner request, plan 0045). Still Draft.
- 2026-11-07: §1.8: quick unlock first on the locked screen and offered
  after a password unlock; protection levels and Android evidence; long press
  selects on touch screens; conflict links; Devices layout; `quick=off`
  preference (owner feedback, plan 0045; details owner-delegated). Still Draft.
- 2026-11-07: §4.4: autofill is on wherever Android supports it instead of
  only on recorded validated devices (owner decision, plan 0044).
- 2026-11-07: §1.8: Linux file picking goes through a helper process,
  because xdg-desktop-portal refuses the non-dumpable app (plan 0044).
- 2026-11-07: §1.8: no typed vault path on the locked screen; item list
  actions and multi-select; sync receipt; conflict comparison; attachment
  previews (0003 §6.4); Android shell insets and Back (owner feedback, plan
  0044; details owner-delegated). Still Draft.
- 2026-11-07: §1.7 camera scanning is on by default in ordinary packages
  instead of disabled until device validation; validation is still a
  release requirement (owner decision, plan 0043). Still Draft.
- 2026-11-07: §1.8 vault list: switching vaults from the title bar or
  Settings locks the open vault first and is refused while a form holds
  unsaved input (owner request; UX owner-delegated, plan 0043). Still Draft.
- 2026-11-07: §1.8 item editor: while the card-number input has focus, the
  card preview mirrors the typed digits in place (a page-script copy of the
  input, wiped on blur, lock and hiding); otherwise it shows only the last
  four (owner request, plan 0043). Still Draft.
- 2026-11-06: §1.8: the locked screen's protection chip shows only while a
  reduced status awaits acknowledgement; the acknowledged mode stays in
  security settings (owner request, plan 0043). Still Draft.
- 2026-11-06: §1.7: the camera permission prompt that a Scan opens defers
  background expiry for that scan, like the document picker, so granting
  permission continues to the camera instead of locking (owner-reported bug,
  plan 0042). Still Draft.
- 2026-11-06: §1.7 follows accepted 0014 (owner, plan 0042): one QR kind; a
  scan with endpoints starts Sync or Join at once, one without asks for the
  address; undecodable or multi-code frames are skipped. Still Draft.
- 2026-11-06: §1.8 vault names: the stored, synced vault name is the only
  name; the lock screen shows a private copy, and files are never renamed
  (owner, refining 2026-11-05).
- 2026-11-06: §1.8 "Vault names" becomes "Vault list" (plan 0041): file names
  are the visible vault names (owner decision 2026-11-05), name-only create in
  a default folder, import in place, a bounded private vault-list file.
- 2026-11-06: §1.8: pointer movement, scrolling and touch count as activity
  for the inactivity lock; the card-number input shows typed digits grouped
  (owner feedback; owner-delegated details).
- 2026-11-06: §1.8: present the missing Linux lock detection as a mark on
  the lock button and an "Idle only" settings row, not a permanent banner
  (owner: the banner "never goes away"; presentation owner-delegated).
- 2026-11-05: §1.8 item editor: on-device start guess with a protected
  start box, limited derived displays of protected values, generated-only
  strength, a Wi‑Fi join QR as a timed reveal, colour tokens (plan 0040,
  owner-approved prototype; details owner-delegated).
- 2026-11-05: Add §1.8, the owner-delegated app shell and preferences profile
  (plan 0040): own title bar, non-secret preferences file, per-status
  reduced-protection acknowledgement, system file pickers instead of typed
  paths, no vault name before unlock.
- 2026-11-03: Add §1.7, the owner-delegated Android LAN QR camera profile
  (plan 0039): binary QR display, bounded in-memory Camera2 capture, action-only
  permission, form-only scan acceptance, lifecycle cleanup and device gate.


- 2026-11-02: §4.4 states the handoff lifetimes as implemented: the token can
  be claimed for up to 120 seconds, and a claimed request lives for up to
  10 minutes (plan 0034 review; owner standing delegation). Still Draft.

- 2026-11-02: Add §4.4 Android autofill profile: exact verified app
  signer/package and allowlisted-browser origin matching, explicit app linking,
  non-exported one-shot handoff, lock cancellation and device gating; Digital
  Asset Links deferred (network). Decided under the owner's standing delegation
  (plan 0034); status remains Draft.

- 2026-11-01: Owner makes Linux automatic OS lock/sleep integration optional.
  Detect/report capability and permit local use when unavailable, retaining
  manual/idle locking and explicit reduced-protection policy (0008 §1.3–1.4).

- 2026-10-26: Owner chose Dioxus and standard webview secret input; resolve the
  renderer choice and update feasibility/autofill handoff wording. Retain
  platform-specific OS adapters and release validation.

- 2026-10-24: Prioritize Android alongside Linux for initial app development,
  ahead of the remote server; defer iOS. Require shared cross-platform app/UI
  code with isolated platform adapters and early Android/Linux framework
  validation, preserving the open renderer choice and security requirements.
- 2026-10-24: Follow-up: initial LAN and remote sync is manually initiated;
  defer automatic triggers and background retries across clients.
- 2026-10-24: Make local use independent of login/network setup; expose LAN and
  remote sync as independent optional modes with separate status, and align LAN
  delivery before the optional remote server.
- 2026-10-14: Initial draft.
- 2026-10-14: CLI v1 prompts per command; `--reveal` required to print secrets.

- 2026-10-15: Require native input, verified autofill origins and main-app handoff
  when extensions cannot perform full unlock; prioritize secure OS integration.
- 2026-10-26: §2: supported Android baseline (arm64, Android 10+, ≥ 4 GB RAM)
  as the target of 0002 §1.3's KDF budgets; no named benchmark devices
  (owner decision, roadmap 0002 D7).
