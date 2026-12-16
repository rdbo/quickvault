# Plan 0085 — Allow screenshots setting

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented | 2026-12-15 | 2026-12-15 (owner request; details owner-delegated) | 0008 §3, 0009 §1.8 |

## Intent

The owner wants a device setting that lets screenshots (and screen
recording) capture the app, because today the Android window is always
FLAG_SECURE. Turning it on asks for confirmation first, since whatever is
on screen (revealed passwords, the recovery phrase) is then capturable.

## Scope

**In scope:**
- A non-secret device preference `screenshots=on` (default off) in the
  app preferences file (0009 §1.8).
- Android: a Settings → Security switch "Allow screenshots"; turning it on
  asks first, turning it off does not. The activity clears or restores
  FLAG_SECURE to match.
- The recent-apps preview stays hidden while screenshots are allowed,
  where Android supports it (`Activity.setRecentsScreenshotEnabled(false)`,
  API 33+).
- The lock watcher's "protection lost" rule accepts a window without
  FLAG_SECURE only when the user allowed screenshots.

**Out of scope:**
- Desktop (Linux, Windows): the app prevents no screenshots there
  (0008 §3: no desktop screenshot-prevention claim), so there is nothing to
  allow; the row is not shown and the preference is ignored. Windows
  `WDA_EXCLUDEFROMCAPTURE` is a separate feature.
- The QR scan window: it is its own dialog window with its own FLAG_SECURE
  (0009 §1, "Camera windows use FLAG_SECURE") and keeps it.
- The device-protection level and acknowledgement fingerprint
  (`prefs::fingerprint`, `level`) are unchanged.

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| Android FLAG_SECURE, hidden previews | 0008 §3 Screenshots/recents row | Draft | Amended: user opt-out with confirmation |
| Preferences file contents and bounds | 0009 §1.8 | Draft | Amended: add the screenshots choice |
| Camera windows FLAG_SECURE | 0009 §1 (QR scanning) | Draft | Unchanged; the scan dialog keeps its own flag |
| Confirmations with fixed text | 0009 §1.8, existing `ConfirmKind` | Draft | New kind |

Both specs are Draft; the owner's explicit request is the go-ahead for this
behaviour (AGENTS.md).

**Spec changes required:** Step 1: 0008 §3 row and Changelog; 0009 §1.8
preference list and Changelog.

## Decisions needed

None open. Owner-delegated choices (standing delegation since 2026-11-02):

1. Android only; no desktop row (there is no protection to turn off).
2. Device-wide, not per vault: it describes the window, not a vault, and
   lives with the theme and thumbnails in the preferences file.
3. The QR scan dialog stays protected; the LAN pairing QR shown on screen is
   not separately protected (0014: a party with only `P` learns nothing).
4. Recents stays hidden on API 33+; on API 29–32 Android has no such
   switch, and the confirmation says the recent-apps view may show the app.
5. The protection level row is unchanged: the switch shows the state
   itself, and changing the fingerprint would ask every user to
   acknowledge again.

## Design

**Components touched:**
- `qv-app/src/prefs.rs`: `Prefs::screenshots: bool`, key `screenshots=on`.
- `qv-app/src/controller.rs`: `screenshots()` / `set_screenshots(on)`.
- `qv-app/src/workspace.rs`, `ops.rs`: `WsAction::Screenshots(bool)`,
  `ConfirmKind::AllowScreenshots` (asked for `true` only).
- `qv-app/src/bridge/{dispatch.rs, frame/pages.rs, frame/shell.rs}`,
  `qv-ui-api` (`WsAct::Screenshots(bool)`, `Overview::screenshots`),
  `qv-ui/src/pages.rs` (Android-only row).
- `qv-app/src/android.rs`: `sync_screenshots(on)` called on every render
  beside `sync_theme`, JNI only on change.
- `MainActivity.kt`: `qvAllowCapture(allow)`, `captureAllowed`, status bit 4,
  `showFull`.
- `qv-platform/src/android.rs`: doc of `secure_window` only.

**Interfaces:**

```rust
// prefs.rs
pub struct Prefs { /* … */ pub screenshots: bool }   // "screenshots=on"
// controller.rs
pub fn screenshots(&self) -> bool;
pub fn set_screenshots(&self, on: bool) -> Result<(), AppError>; // saves; failure keeps it for this run
// workspace.rs
WsAction::Screenshots(bool)
ConfirmKind::AllowScreenshots
// android.rs
pub(crate) fn sync_screenshots(allow: bool); // static SENT (u8::MAX unknown), qvAllowCapture(Z)V on change
```

```kotlin
@Volatile private var captureAllowed = false
fun qvAllowCapture(allow: Boolean) = runOnUiThread { … }
// qvStatus bit 4: secureWindow || captureAllowed
```

**Data and control flow:**
- The switch sends `WsAct::Screenshots(on)`. `needs_confirmation` returns
  `AllowScreenshots` for `true`; `ops::run` calls `set_screenshots(on)`
  and bumps the revision. The next render's `sync_screenshots` reaches
  the activity.
- Kotlin ordering keeps bit 4 set throughout a change, with no window
  where Rust sees "protection lost" during an intended change:
  - allow: `captureAllowed = true`; recents off (API 33+);
    `clearFlags(FLAG_SECURE)`; `secureWindow` re-read from the window.
  - protect: `addFlags(FLAG_SECURE)`; `secureWindow` re-read;
    `captureAllowed = false`; recents on again (FLAG_SECURE covers them).
  A failed protect leaves `secureWindow` false and `captureAllowed` false:
  bit 4 clears and the vault locks with `ProtectionLost` (fail closed, as
  today).
- `onCreate` still adds FLAG_SECURE before anything shows. The stored
  choice is applied after the first render, so the app always starts
  protected.
- `showFull` accepts `secureWindow || captureAllowed`.
- The QR camera's `start` checks `(qvStatus() and 7) == 7`, which still
  holds; its dialog adds its own FLAG_SECURE.

**Secrets and hostile input:** No secret is touched. The preferences parser
accepts only the exact line `screenshots=on`; any other value is off. The
256-byte bound still covers every key at its longest (test).

**Errors:** A preference save failure is reported like the theme's
(`AppError::Unavailable`); the choice holds for this run. A failed
`qvAllowCapture` JNI call is ignored like `qvTheme`. The window stays as
it was, and the status bit decides.

**Dependencies:** None.

## Steps

### Step 1 — Spec amendments

- [x] **Do:** In the 0008 §3 Screenshots/recents row, allow the user to
  turn Android's FLAG_SECURE off in Settings after a confirmation; the
  QR scan window stays protected, and recents stay hidden where supported
  (API 33+). Add a 0009 §1.8 preference bullet. Add Changelog lines to both.
- **Files:** `specs/0008-memory-and-side-channels.md`,
  `specs/0009-clients-and-platforms.md`.
- **Done when:** Both specs describe the setting and its limits.
- **Verify:** `rg -n 'screenshots' specs/0008-memory-and-side-channels.md specs/0009-clients-and-platforms.md`

### Step 2 — Preference, controller, action and confirmation

- [x] **Do:** Add the `Prefs` field, parse, encode and tests. Add the
  controller getter and setter (revision bump). Add `WsAction::Screenshots`,
  `ConfirmKind::AllowScreenshots` with the heading "Allow screenshots?",
  the yes button "Allow screenshots" and this message: "Screenshots and
  screen recordings would show whatever QuickVault shows, such as revealed
  passwords and your recovery phrase, and apps that record the screen
  could capture it too. On Android 12 and older, the recent apps view may
  show it as well." Add the `ops::run` arm, the api act, the frame field
  and dispatch. Add a workspace test: `true` asks, No keeps it off, Yes
  saves it, `false` turns it off without asking, and the value survives a
  reload of the preferences.
- **Files:** `crates/qv-app/src/{prefs.rs, controller.rs, workspace.rs,
  ops.rs, workspace_tests.rs}`, `crates/qv-app/src/bridge/{dispatch.rs,
  frame/pages.rs, frame/shell.rs}`, `crates/qv-ui-api/src/{act.rs, frame.rs}`.
- **Done when:** The tests pass and Clippy is clean.
- **Verify:** `cargo test -p qv-app --features desktop --lib prefs screenshots`

### Step 3 — Page row and Android window

- [x] **Do:** Add the Android-only Security row "Allow screenshots"
  (switch, `id="screenshots-switch"`; sub-line off: "Screens are hidden
  from screenshots, screen recording and the recent apps view"; on:
  "Screenshots and screen recording can capture what QuickVault shows").
  Add `android::sync_screenshots` and call it from `bridge/mod.rs` beside
  `sync_theme`. Add the Kotlin `qvAllowCapture`, bit 4 and `showFull`
  changes with the ordering above. Update the `qv-platform` field doc.
- **Files:** `crates/qv-ui/src/pages.rs`, `crates/qv-app/src/android.rs`,
  `crates/qv-app/src/bridge/mod.rs`,
  `crates/qv-app/gen/android/app/src/main/java/org/quickvault/app/MainActivity.kt`,
  `crates/qv-platform/src/android.rs`.
- **Done when:** The page builds for wasm32; Android `mobile` Clippy is
  clean; `build.sh` has been run.
- **Verify:** qv-ui wasm32 Clippy; `crates/qv-ui/build.sh`; Android
  `mobile` Clippy (memory recipe).

### Step 4 — Docs

- [x] **Do:** Add a CHANGELOG Unreleased entry and a plans index row.
- **Files:** `CHANGELOG.md`, `plans/README.md`.
- **Done when:** Both entries are present.
- **Verify:** Read back.

## Test plan

- Final verification: SPDX, `cargo fmt --check`, the matrix check, Clippy
  (workspace; qv-app `desktop,validation`; qv-ui wasm32; Android
  `mobile`), and qv-app lib tests. The full workspace `cargo test` is
  optional (the owner keeps heavy runs limited).
- Unit: preference parse, encode and bound; strict value (`screenshots=yes`
  is off).
- Workspace: the confirmation only on enabling; No leaves it off; persisted.
- Device (owner, phone): with the switch on, a screenshot shows the app,
  recents stay blank on Android 13+, the QR scan stays black in a
  screenshot, and turning it off makes screenshots black again without a
  lock.
- 0012 §1 matrix rows: none added (no storage, crypto or protocol path).

## Risks and stop conditions

- If clearing FLAG_SECURE at runtime does not take effect on the device, or
  locks the vault, stop and record it. Do not recreate the activity.
- Do not change `ProtectionStatus` or the acknowledgement fingerprint
  without an owner decision.

## Documentation

- [x] `CHANGELOG.md`: Unreleased entry.
- [x] `ARCHITECTURE.md`: no change (no component or boundary change).
- [x] Specs: 0008 §3, 0009 §1.8 and Changelogs; statuses unchanged.
- [x] `AGENTS.md`: no change.

## Revisions

None.

## Execution log

- 2026-12-15: Planned and approved in the same session under the owner's
  standing delegation; the owner asked for the setting and for the
  confirmation.
- 2026-12-15: Step 1 done: the 0008 §3 row and 0009 §1.8 bullet, with
  Changelog lines.
- 2026-12-15: Step 2 done as planned. `ops::run` sets the preference
  directly (no session operation). The confirmation text is as in the plan.
  Tests: `prefs` (strict value, bound, round trip) and
  `allowing_screenshots_asks_first_and_is_remembered` pass (6 passed).
- 2026-12-15: Step 3 done. Deviation: `sync_screenshots` runs on the
  bridge's 200 ms UI tick beside `sync_theme` (the plan said "every
  render"; that is where the theme sync lives). It forgets the sent value
  when the JNI call fails, so the next tick retries; the theme's helper
  does not. The activity handles configuration changes itself
  (`configChanges`), and destruction stops the runtime, so the static
  "sent" value cannot go stale across an activity. `setRecentsScreenshotEnabled`
  is in the API 33 platform jar (compileSdk 35, guarded by `SDK_INT >= 33`).
- 2026-12-15: Step 4 done: CHANGELOG and plans index.
- 2026-12-15: Checks (owner active; light and one at a time): `cargo fmt
  --check`, SPDX, `check-matrix.sh`; Clippy `-D warnings` for qv-app
  (`desktop,validation`, all targets), qv-ui (wasm32) and qv-app `mobile`
  lib (aarch64-linux-android); `crates/qv-ui/build.sh`; qv-app lib
  `prefs` and `screenshots` tests. Not run (left to CI or the owner):
  workspace Clippy and `cargo test`, Windows Clippy, the Kotlin compile
  (APK build) and the phone check in the test plan.
