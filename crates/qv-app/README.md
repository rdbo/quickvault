# QuickVault shared app foundation

Known WebKitGTK (Linux) bugs, our responses and what to revisit on an engine
or framework change are tracked in [WEBKIT.md](WEBKIT.md).

Android's **Open a vault file…** action uses the system document picker. It
imports an independent private copy: edits in QuickVault do not update the
selected document. Choose a closed/exported `.qvault`, enter its password and
an unused local file name, and acknowledge that the file's freshness cannot
be established on this device. The imported vault keeps its data and history
with fresh local device state. Wrong passwords can retry the same staged file;
an existing destination is never overwritten. Linux continues opening selected
vault files in place.

Debug APKs are the dev app (plan 0076): `org.quickvault.app.dev`, "QuickVault
Dev" with a DEV band on the icon, installed beside a release
`org.quickvault.app` with separate data; `build-android.sh` holds debug and
release packages to their own identity, and `test-android.sh` installs and
instruments the dev pair. Full Android instrumentation runs use a disposable
application ID, never the ordinary `org.quickvault.app` or the dev app's
testing state: build the APK with the usual Android
environment, then run `python3 crates/qv-app/scripts/package-isolated-android.py`
(`--baseline validation` for a validation build, `--uid` to pick the ID;
default `org.quickvault.isolated`). The script only builds and checks native
byte equality and artifact identity; it never installs. It prints the install
and instrument commands; remove the isolated pair afterwards. The remaining
attended picker evidence is in `plans/0049-android-vault-file-picker/VALIDATION.md`.
Never install test builds over a personal-vault application.

The shared Android/Linux/Windows UI (Tauri 2 with a Leptos page, plan 0071)
provides the CLI's offline feature set:
- create, phrase confirmation or recorded skip, password/phrase unlock,
  snapshot-backed anchor recovery and lock;
- browsing, search, entry view and edit, groups, move, trash;
- reveal (30 s) and copy (Rust → OS clipboard, 20 s), TOTP codes, generator;
- history, conflicts, snapshots, archive export/merge, attachments;
- settings, password change, phrase redisplay, key rotation (including
  finishing an interrupted one), verify and vault information.

Layout (plan 0040): one DOM for every platform, laid out by CSS container
queries on the app's own width.
- From 980 px: sidebar (all items, types, groups, tools), item list and item
  detail, under the app's own title bar.
- 640–980 px: an icon sidebar.
- Below 640 px (phones): one pane at a time, with bottom tabs (Vault,
  Generator, Sync, Settings), sheets and a floating New button.

Other details:
- Linux windows have no OS decorations. The title bar drags, maximizes and
  closes the window, and edge handles resize it.
- The theme (dark by default) and the acknowledged reduced-protection status
  are kept in the non-secret `preferences` file in the app's private
  directory (`src/prefs.rs`).
- The Android theme (`gen/android`) is Material 3 DayNight, so "system"
  follows the device.
- Android shell (plan 0044): the activity pads the content by the status
  bar, cutout, navigation bar and keyboard insets and paints that padding
  with the theme background (`qvTheme`). Back is sent to the page as Escape,
  so it closes menus, previews and forms and goes up a screen; at the top
  level the first Back shows "Press back again to close QuickVault" and a
  second within 2 seconds closes it (`qvBackAtRoot`).
- Attachment previews (plan 0044, 0003 §6.4) decrypt into memory only; the
  webview loads media from the in-process `qvmedia` scheme
  (`/preview/<token>`, at most 64 KiB per response). On Linux `player.js`
  reads it range by range and plays from memory ([WEBKIT.md](WEBKIT.md) W13).
- Files come from the system picker: the xdg-desktop-portal on Linux
  (`qv-platform` `linux::portal`) and the Storage Access Framework on Android.
  The locked screen never shows a typed vault path (validation fixtures
  excepted); inside a vault a typed path appears only when no picker is
  available.
- Vaults (`src/vaults.rs`, plan 0041) are created by name in a default
  folder (`~/.local/share/quickvault/vaults` on Linux, changeable; the
  private folder on Android). The lock screen lists remembered vaults and
  those in the folder by their stored name (a private copy; files are never
  renamed). Imported vaults are used where they
  are. The list is the private `vault-list` file.
- The item editor (page `crates/qv-ui/src/editor.rs`, frame
  `src/bridge/frame/editor.rs`, rules in `src/editor.rs`) starts from
  one box that recognises sites, card numbers and Wi‑Fi names on the device.
  The form follows the item type. Field tools sit behind ⋯, and one "Add a
  field" infers the kind. Colours are stored as `hue:<0–11>` in the record's
  `icon` text (0003 §5.5).
- Icons are QuickVault's own stroke paths (`crates/qv-ui/src/icons.rs`); fonts are the
  system's. The webview policy forbids inline styles, so all styling is in
  `assets/app.css`.
- Shortcuts trigger only existing actions: Ctrl K command bar, Ctrl N new
  item, Ctrl L lock, Ctrl S save, Esc cancel or back. Esc never confirms.
  Ctrl 1 to Ctrl 5 switch spaces (0016); in Tasks, Canvas, Files and
  Notes, Ctrl K focuses the page's own search, in Tasks Ctrl N the
  quick-add line, and in Notes Ctrl N starts a note (Ctrl S saves it at
  once). The whiteboard has its
  own keys (V, H, P, R, O, D, L, A, T, E tools; Del; Ctrl Z/Y).
- Spaces (plan 0080): Tasks (`src/tasks.rs`, `src/task_ops.rs`, page
  `crates/qv-ui/src/tasks.rs`) and Canvas (`src/board.rs` scene model,
  `src/boards.rs` open board and saving, page `crates/qv-ui/src/board.rs`).
- Files (plan 0082): `src/files.rs` (folder tree, listing), `src/file_ops.rs`
  (actions), `src/thumbs.rs` (thumbnail checks and `qvmedia` routes), page
  `crates/qv-ui/src/files.rs`; thumbnails are drawn by `assets/player.js`.
- Notes (plan 0083): `src/notes.rs` (convention, cards, the open note),
  `src/note_ops.rs` (actions, the pump's autosave, saving on lock), page
  `crates/qv-ui/src/notes.rs`. Formatted text (plan 0090): the model and its
  marked form are `crates/qv-ui-api/src/richtext.rs`, the editor
  `crates/qv-ui/src/richtext.rs`.
- Validation builds accept `QV_UI_SIZE=WxH` for layout screenshots
  ([examples](../../plans/0040-app-design/screenshots/)).

Validation: [2.4](../../plans/0030-app-foundation/VALIDATION.md),
[2.5](../../plans/0031-app-vault-workflows/VALIDATION.md),
[2.7](../../plans/0034-android-autofill/VALIDATION.md).

Android autofill (plan 0034, 0009 §4.4) is on wherever Android supports it
(Android 11+, owner decision 2026-11-07); pick QuickVault as the autofill
service in Settings → Password → Autofill. Browsers stay off until their
signer digests are allowlisted (below). The service only
hands off: it returns a generic "Unlock QuickVault to fill" entry. The shared
app then shows the requester, needs unlock and an explicit choice (each
conflicting version is listed separately), and returns only the chosen
username/password. Matching is exact. Native apps match only entries linked
through the confirmed "Link this app" action on the autofill screen, which stores
`androidapp://<package>#sha256=<signer digests>`. Websites match exact
`http(s)` origins, and only when reported by an allowlisted browser (the
allowlist is empty until device-validated digests are recorded). Titles,
labels and URL substrings never match. Digital Asset Links are not used, since
they would need a network fetch. A lock after unlocking cancels the request.
The chosen values pass through JNI/JVM arrays (zeroed after use),
`AutofillValue` strings and the target app's own fields: best-effort framework
copies, as for the other Android adapters. On an enabled device, Settings →
Password → Autofill opens Android's autofill-service chooser.

Android quick unlock (plan 0033) is on wherever the device supports it (owner
decision 2026-11-07, plan 0044); a device whose keystore key fails the
TEE/StrongBox and per-use authentication checks keeps password unlock.
On an API 30+ device, the first master-password unlock of a vault asks the
system to turn on fingerprint (Class 3) unlock with that password (plan 0045);
Settings → Password offers the same, a way to turn it off, and a separate
**screen lock PIN or pattern (lower protection)** action. The latter makes the device PIN/pattern/password a vault credential;
biometric unlock never silently falls back to it. Each operation needs native
OS authentication. Hardware policy is checked before use (StrongBox preferred,
TEE permitted; software keys refused).

When enrolled, the locked screen offers quick unlock first and opens the
prompt by itself at app start and on return to the foreground (not after a
lock in the foreground); dismissing it leaves the password field. Quick unlock
survives app restarts within one boot (plan 0045, 0002 §5.4): its hardware-key
envelope, boot count, enrollment time and attempt counter are in
`quick-unlock` in the private no-backup directory. A phone restart, 30 days
(including deep sleep), three failed attempts (lockouts or failed unwraps;
dismissals do not count), a password change, rotation or an unreadable file
require the master password again. Stale QuickVault aliases are deleted on
startup. Nothing enters vault exports, sync or backup. A party able to write
the app's private storage could reset the counter or age; per-use hardware
authentication and the biometric lockout still apply.
JNI/provider/JVM intermediates have bounded best-effort cleanup, like the other
Android adapters. Physical validation and interactive commands are recorded in
[plan 0033](../../plans/0033-android-quick-unlock/VALIDATION.md).

Android process lifetime (plan 0035): the Rust runtime starts once per process.
Configuration changes (rotation, dark mode, font size, locale) are handled in
place. When the activity is destroyed, for example by Back, the vault locks
and the process ends; the next launch is a fresh process (quick unlock still
works within the same boot; a pending autofill request needs a new request).

App limits (plan 0031):
- Single-line inputs accept 1 KiB and multi-line notes or protected values
  8 KiB, below the 64 KiB native IPC bound. Larger existing values can be
  viewed, revealed and copied, and are edited with the CLI.
- Protected values are never prefilled into inputs; leaving a protected value
  blank keeps it unchanged.
- The vault locks after 5 minutes of inactivity (plan 0069; a recovery
  phrase on screen and an open file picker allow the same).
- Linux files are chosen by absolute path and opened through the CLI's
  no-follow owner rules. Linux copy uses the X11 clipboard (XWayland on
  Wayland sessions); without an X server, copy is unavailable and says so.
- Android uses the system document picker. Attachments stream in bounded
  chunks with no plaintext temporary file; ciphertext archives are staged in
  private no-backup storage and removed afterwards. Copied text and
  attachment chunks briefly exist as JVM objects. A chosen document belongs
  to the current screen: it is forgotten on navigation, on lock and after a
  save into it, so a later save never overwrites it silently.
- Android marks clips sensitive (API 33+) and clears them at expiry or lock
  only when it can verify the clip is still its own. While another app has
  focus, Android may hide that, so the clip is left for the system to expire.
- Leaving the app on Android does not lock it: the background expires once
  it has lasted the 5-minute inactivity limit, measured on the boot clock
  (deep sleep and frozen time count), and the inactivity timer itself keeps
  running (plan 0069). Three app-started OS interactions begun in the
  foreground defer that expiry: a copy until its 20 s hold ends; the system
  document picker until the app is back with a choice or cancellation; and
  the camera permission prompt of a Scan while that scan runs (at most
  30 s). Screen-off, a device that slept while the app was in the
  background, lost protection and the inactivity lock still apply.
- Text fields keep Android's long-press selection and Paste toolbar, and on
  Linux an editing-only context menu (Paste, Delete, Select All). Copy and
  cut work only in plain fields being edited; shown values copy through the
  app's clearing clipboard.

How the app is put together (plan 0071): Rust builds every screen as a
frame (`src/bridge/frame/`), the Leptos page in `crates/qv-ui` renders it and
sends typed actions back through one bounded Tauri command, and previews use
the in-process `qvmedia` scheme. Nothing listens on a socket. The page is
built into `dist/ui`, which the binary embeds; without it a placeholder page
is embedded (release builds refuse that).

On Linux, install GTK 3, WebKitGTK 4.1, libxdo and the AppIndicator development
libraries, then build the page and run:

```sh
sh crates/qv-ui/setup-tools.sh   # once: wasm32 target, wasm-bindgen-cli 0.2.129
sh crates/qv-ui/build.sh         # QV_UI_PROFILE=dev for a faster debug page
cargo run --locked -p qv-app --features desktop --bin quickvault
```

The app requires private owner-only state storage. Linux OS screen-lock/sleep
monitoring uses logind when available; sessions without it can use vaults after
acknowledging the displayed reduced protection. Manual lock and the 5-minute
inactivity timeout remain active. Linux uses `$XDG_STATE_HOME/quickvault`, or
`$HOME/.local/state/quickvault`, with separate vaults, anchors and snapshots.
A second instance refuses startup. A blank vault path
selects the app vault. Persistent use requires acknowledging the displayed
protection limits. Inactivity locks after 5 minutes; on Android the background
expires after the same time (above). Resume never unlocks.

Startup failures identify the missing prerequisite:

- **Private storage unavailable:** the private state root or instance-lock
  file could not be established with the required ownership and permissions.
- **QuickVault is already running:** another instance owns the same private
  state directory. Switch to that window or close it before restarting.

Messages are fixed categories and never include paths or raw OS errors.
On Linux, a visible warning reports unavailable automatic screen-lock/sleep
locking. Losing an installed monitor locks the current session and clears the
form; an explicit retry can proceed after reviewing the reduced protection.
Android's lifecycle and secure-window requirements remain mandatory.

For visual review without opening or creating vaults:

```sh
cargo run --locked -p qv-app --features validation --bin qv-ui-preview
```

This is a read-only synthetic preview. Use synthetic input only. The separate
`qv-flow-harness` exercises real core operations in a newly created private
temporary directory, then removes only that fixture directory. These harnesses
are excluded from ordinary desktop/mobile builds.

Run protected-controller tests with `cargo test --locked -p qv-app`. Run actual
WebKit boundary and shared-screen flow tests (after building the page) with:

```sh
RUST_TEST_THREADS=1 cargo test --locked -p qv-app --features validation
```

These tests require Xvfb (`QV_TEST_XVFB` can select its executable). They start
private X servers and use synthetic values. They run WebKit with compositing on,
as a desktop session does, and with WebKit's synthetic camera and microphone
(`QV_TEST_MOCK_CAPTURE=1`, validation builds only) so the flow can take a photo
and record audio and video in the capture sheet, play a recording in its review
and remove a file from its shelf menu (plan 0075). `QV_TEST_CONSOLE=1`
prints the page's console in validation builds.

In-app capture (0009 §1.9) needs WebKitGTK's `VideoEncoder`/`AudioEncoder`
(GStreamer with an H.264 encoder such as openh264, and AAC or Opus) and a
camera or microphone the desktop exposes to GStreamer (V4L2 or PipeWire).
With `WEBKIT_DISABLE_COMPOSITING_MODE` set, video recording is not offered
(WEBKIT.md W14).

No graphical display is required by default workspace tests.

Player replay/cancellation and control-gesture tests (public synthetic values)
also run with `node --test crates/qv-app/tests/player.cjs`. For native media
playback, including sparse-keyframe replay and slider seeks after the end,
build and run:

```sh
cargo build --locked -p qv-app --features validation --bin qv-flow-harness
python3 plans/0050-complete-audit-remediation/run-media.py \
  --binary target/debug/qv-flow-harness --private-runtime --check-media-files \
  --compositing --output /tmp/qv-media-validation
```

Repeat without `--compositing` for WebKit's software rendering path. The private
PipeWire session avoids depending on the desktop audio configuration. The
optional descriptor sampler checks for the known WebKitGTK media download
files, including unlinked ones; it does not establish absence of all disk writes.

The logo comes from the repository's `docs/logo/logo.svg`, with
`docs/logo/logo-small.svg` as its cut for 32 px and below (`docs/logo/logo.png`
is a 2048 px render): `assets/icon-256.png` (desktop window icon,
`rsvg-convert -w 256 -h 256 docs/logo/logo.svg`), the inline `Logo` component in
`crates/qv-ui/src/icons.rs` (the title bar uses the small cut; the dial is an
exact outline, so no SVG mask is needed), the Windows icon `assets/icon.ico`
(`magick assets/icon-256.png -define icon:auto-resize=256,128,64,48,32,24,16
assets/icon.ico`) and the adaptive launcher icon in
`gen/android/app/src/main/res/`. Regenerate all of them when the logo changes.

Android arm64/API 29+ packaging uses the repository's pinned SDK/NDK recipe,
JDK 21, tauri-cli 2.12.4 and the page tools. The Android project is
`gen/android` (Tauri's, kept in the repository); the app's Kotlin classes
(activity, autofill service and handoff, QR camera, quick unlock) are in
`gen/android/app/src/main/java/org/quickvault/app/MainActivity.kt`.

```sh
sh scripts/setup-android.sh --accept-licenses
eval "$(sh scripts/setup-android.sh --print-env)"
# Set JAVA_HOME to JDK 21; once: cargo install --locked tauri-cli --version 2.12.4
sh crates/qv-ui/setup-tools.sh
sh crates/qv-app/scripts/build-android.sh
```

`QV_TAURI` selects the tauri-cli binary. The script writes ignored app/test APKs and tooling
caches under `dist/`; it does not install or contact a device. APKs are debug
signed, intended for synthetic validation. Device instructions and artifact
identities are in the validation record. After building, the repeatable runner
compares installed package hashes, installs changed packages without clearing
app data, and tests separate synthetic
vaults:

```sh
sh crates/qv-app/scripts/test-android.sh
```

It requires exactly one authorized, unlocked phone. `QV_ADB` selects a working
ADB client/server; the runner never replaces that server. Only the test window
stays awake during the run. Test fixtures use a newly created private directory
and never open the existing app vault. Logs and failure status are retained in
a temporary directory printed by the runner. Android uses canonical noBackupFilesDir,
backup disabled and FLAG_SECURE. Hardware quick unlock and autofill remain
disabled on unvalidated devices.

`QV_APP_DEVICE_VALIDATION=1` selects an explicit synthetic app build and writes
`quickvault-validation-debug.apk` and `quickvault-validation-tests.apk`.
It displays a validation banner, uses a separate `validation-current` private
root, and restricts foundation opens to its fixed synthetic vault. Only this
build injects hardware-backend availability for device testing; real native
key-policy checks and authentication remain required. The explicit
`QuickUnlockUiTest` methods exercise enrollment, lock/unlock, password-change
invalidation and three cancelled prompts through the shared app UI and core.
Install the normal build again after device testing. Record results in plan
0033's validation record; this build does not validate or enable a device.

Rust forms use protected containers, bounded input and epoch cancellation.
Compiled local scripts explicitly clear DOM inputs on submit, cancel, lock and
visibility changes. Framework, WebKit and OS input/renderer copies have
best-effort cleanup, not deterministic erasure. Linux automatic OS monitoring
is an optional reported capability. Manual and
inactivity locking work without it; Android requires its native lifecycle
monitoring and secure window. The webview boundary is described in
`ARCHITECTURE.md` §3 and [plan 0071](../../plans/0071-tauri-leptos-migration/PLAN.md).


LAN sync (plans 0038, 0039, 0042; 0013 as amended by 0014). The Sync screen's
"Show a code" opens a one-use, ten-minute window with a QR (the exact binary
0013 payload, four-module quiet zone), the 26-character code and this
device's addresses. The other device either syncs ("Scan a code" or "Type a
code" on Sync) or joins as a new device (the locked screen's "Join from
another device"). A sync needs no confirmation and stores nothing about the
other device; password enrollment shows the comparison code and requires the vault password
on both devices. The receiver chooses password or recovery words before
connecting. Recovery-word enrollment and syncing unlocked copies prove the
independently held vault key and transfer no key. No password is kept through
bulk transfer or requested again to create the received file. Admission closes
and the displayed code clears after one valid hello; credential failure requires
a fresh code. Both peers need the current compatible LAN version. Reports
distinguish possible key disclosure, complete receipt and local publication;
receipt does not prove that the receiving device published its file. A scanned code that names its address
starts the sync or join at once; one without an address shows "Code from the
QR code" (the code itself is never rendered) and asks for the address. A
typed address replaces scanned hints. Lock and navigation clear pending codes,
and each action consumes them. If the reduced-protection notice is still
unacknowledged, a scanned join waits for the user to press Join, which shows
it first.

Android uses an in-app Camera2 preview, asks CAMERA permission only at Scan,
keeps one bounded luminance frame in memory and closes on cancel, timeout,
lock/pause or destruction. No captured image file or external camera/scanner
app is used. Camera/autofocus hardware are optional. Rust encoder scratch,
modules and retained payloads are protected; exposed decoder/JVM buffers wipe.
Camera/provider/JVM/decoder stack and renderer copies still have best-effort
cleanup limits (0008); do not claim complete erasure.

QR camera scanning is on in every APK by default (owner decision
2026-11-07). `QV_APP_QR_CAMERA=0` builds an ordinary package without it.
Build a marked validation APK with `QV_APP_DEVICE_VALIDATION=1`; then select
that same variant when running its focused adapter instrumentation:

```sh
QV_APP_DEVICE_VALIDATION=1 QV_ANDROID_TEST_CLASS=org.quickvault.app.QrTest sh crates/qv-app/scripts/test-android.sh
```

Add `QV_ANDROID_QR_CAMERA=1` for the explicit live-camera adapter check:
grant permission on the phone when requested, then it checks bounded sensor
frames, stale requests, cancellation, pause cleanup and the 30-second timeout.
Only its test window stays awake; it saves no frame. This mode requires the
marked validation package. `QV_ANDROID_QR_OPTICS=1` instead checks the shared
Join Scan button through the camera, JNI, Rust decoder and core form insertion;
aim the phone at a known synthetic QR (no endpoints) displayed on Linux. It
checks that the code is only marked as scanned, never rendered, that nothing
starts without an address, and that navigation clears the form. Neither mode pairs a real peer or establishes offline sync evidence.

The runner supports just the named PlatformTest/QrTest classes and verifies
installed hashes. It does not clear app data. Physical camera permission,
optics/lifecycle and the deferred phase 2.10 offline-LAN test are the final
combined step in [DEVICE-VALIDATION.md](../../plans/0039-lan-qr/DEVICE-VALIDATION.md).
Validation has resumed on the connected phone; results and remaining rows
are recorded separately from cross-build and synthetic evidence. [DEPENDENCIES.md](../../plans/0039-lan-qr/DEPENDENCIES.md)
records the new library pins, targeted source inspection and unaudited debt.

Large-vault views (0047): 64 MiB limits the owned text cache/query workspace per
unlocked vault, not total searchable text or vault eligibility. Lists, search,
sidebar choices, trash and conflicts use bounded pages; search remains complete.
The validity limit remains 1 GiB of referenced ciphertext, including retained
history and attachment objects. Pages default to32 rows/2 MiB display text.
Repeated scans trade CPU/I/O for memory; 64 MiB is not a process-RSS promise.
KDF scratch, record decoding, selected details, framework copies and bulk-edit
payloads are additional. Measurements and remaining device qualification are in
[0047 validation](../../plans/0047-audit-policy-and-lan-auth/LARGE-VAULT-VALIDATION.md).
