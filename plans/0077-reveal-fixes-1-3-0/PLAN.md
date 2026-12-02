# Plan 0077 — Shown values that vanish, and version 1.3.0

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — gates run as logged; dev APK built; phone check, CI and fresh-context review pending | 2026-12-01 | 2026-12-01 (owner: "Fix these issues and prepare the version 1.3.0") | 0008 §4.3–§4.4, 0009 §1.8 |

## Intent

Owner report, 2026-12-01:

1. "When unhiding the CVV of a credit card during item creation, it wipes
   the field. This should not happen. Make sure that it doesn't happen also
   with other kinds of fields."
2. "Unhiding a created field, then switching to another window, then back,
   makes the field disappear. Also shouldn't happen."

Then prepare version 1.3.0 for the owner to release, and build a dev APK.

## Findings

- **F1 (report 1).** In the item editor a protected single-line row
  (`ValueMode::Protected` in `qv-ui/src/editor.rs`: a typed password, a
  card's security code or PIN, any protected custom field) builds its
  input inside a closure that reads `showing`. Show, Hide and the 30 s
  expiry each rebuild the input. The input is uncontrolled and secrets are
  never prefilled, so the new input is empty while Rust still holds the
  typed value; Save would store a value the screen no longer shows.
- **F2 (report 2).** When the window hides, `app.js` empties every element
  with class `revealed` or `phrase` (`textContent = ""`), but Rust keeps
  the reveal for its 30 s and the page's frame does not change, so nothing
  draws it again: on return a revealed field is blank beside its Hide
  button. Emptying the element also removes the text nodes the renderer
  updates in place, so the same happens to every other such element: the
  recovery phrase (creation, rotation, Settings), the passphrase
  suggestions, the generator's output (page and editor popover), the LAN
  code and the two-factor codes.
- **F3 (report 2, editor).** On hide `app.js` also empties every
  uncontrolled input (`clearControls`), while Rust keeps the typed value:
  a typed password, security code, setup key or master password vanishes
  from the screen but is still what Save or Unlock uses. On Android the
  file picker and the camera's permission prompt hide the window too.
- **F4 (found while fixing F1).** The editor rebuilds every row when the
  rows' structure changes (a field added, removed or moved, the item type
  or a field's protection changed), so every typed protected value is
  emptied on screen the same way, while Rust keeps (and remaps) it.

## Decisions (owner-delegated, standing 2026-11-02)

- **D1 Show flips the type only.** A protected editor row keeps one input;
  Show, Hide and the expiry change only its `type`, as the typed-code
  Show/Hide already does (plan 0072). The card number keeps showing what is
  typed. Applies to every protected single-line field kind.
- **D2 A timed reveal ends when the window hides.** The page reports the
  hide to Rust (new bridge request `hidden`), which drops the 30 s reveal.
  It is not activity (the inactivity and background-expiry clocks are
  unchanged) and it never waits for a running operation. On return the
  field shows masked with its Show button. This is the rule plan 0031 set
  ("cleared on navigation, lock, and visibility hidden"), which until now
  only blanked the page's copy.
- **D3 Typed inputs keep their value when the window hides.** `app.js` no
  longer empties inputs on hide; it still does on a form-epoch change
  (lock, form reset) and on `data-qv-clear` controls, and the card-number
  mirror is still wiped. The page and Rust then agree on what is typed.
  0008 §4.4 asks for clearing on submit, cancel and lock, not on hide; the
  page is covered while hidden (plan 0045) and Android windows are
  `FLAG_SECURE`. A shown input is masked on hide (D2, and the typed-code
  toggle as before).
- **D4 Secret text is drawn only while the window is visible.** The page
  keeps the window's visibility in a signal; every element of class
  `revealed` or `phrase` is built inside a closure that reads it, so it is
  removed while hidden and built again from the current frame on return
  (rebuilt, never refilled in place). `app.js` still empties these
  elements at once on hide, before the page's own update. Two-factor codes
  are then dropped for the whole time the window is hidden (0008 §4.3),
  not only at the moment it hides.
- **D6 Rows are keyed** (F4). Each form row carries a reference for its
  draft field's ID (the frame's usual random reference, never the ID
  itself), and the page renders rows with a keyed list on (reference,
  index, role, kind, protection): everything a row reads once when it is
  built. A row whose key is unchanged is kept with its input, so adding a
  field keeps what is typed in the others. Rows whose index changes (after
  a removal, a move or a type change) are still rebuilt: their actions and
  inputs are bound to the index, and reusing them under another index
  would send typing to the wrong field. Making rows follow a changing index
  is left for a later plan (found, not fixed).
- **D5 Version 1.3.0** (minor: in-app capture is a new feature since
  1.2.1). Android version code 10300. Release notes cover plans 0075–0077
  and the fixes since 1.2.1.

## Steps

1. [x] Specs: 0008 §4.3 (a reveal also ends when the window hides; secret
   text is drawn only while visible), §4.4 (inputs are not cleared on
   hide), 0009 §1.8 item editor (Show unmasks a typed value in place);
   changelogs.
2. [x] Page: `Input` takes `show`; the editor's protected row renders one
   input (D1). `Ui` gets the visibility signal, `Root` reports `hidden`
   (D2); every `revealed`/`phrase` element is drawn only while visible (D4).
3. [x] Bridge and Rust: `Request::Hidden` in `qv-ui-api`, dispatch to
   `Controller::window_hidden`, which drops the reveal without touching
   `active` or waiting for `working`; unit test (D2). `FormRow.key`
   (views `field_id`, frame reference) and the keyed row list (D6).
4. [x] `app.js`: no `clearControls` on hide, `clearCardMirror` instead (D3).
5. [x] Engine flow (`flow.js`): a card's security code and an added PIN
   keep their value through Show, Hide, adding a field and a simulated
   window hide; the entry view's reveal comes back masked; the two-factor code
   and the recovery phrase come back after a hide.
6. [x] Version 1.3.0: `Cargo.toml`, `Cargo.lock`, `fuzz/`, README,
   CHANGELOG section, `docs/release-notes/1.3.0.md`, `plans/README.md`
   (also the missing 0076 row).
7. [x] Checks (light, per the owner's standing instruction that CI runs the
   suites), page build, one engine flow run, dev APK.

## Risks and stop conditions

- A `revealed`/`phrase` element left outside the visibility rule would
  still blank on hide and stay blank: `rg 'revealed|"phrase'` over
  `qv-ui/src` must show each one inside a visibility closure.
- The bridge request is page↔backend only (both ship in one binary); it is
  not a registered format (0015).
- Stop if keeping inputs on hide conflicts with a spec requirement found
  while amending.

## Documentation

0008, 0009 (text and changelogs), CHANGELOG, release notes, README current
release, `plans/README.md`.

## Execution log
- 2026-12-01: Findings F1–F3 from the code (`editor.rs` `ValueMode::Protected`,
  `app.js` visibility handler, `items.rs` `field_line`); plan written,
  approved by the owner's request. Steps 1–4: 0008 §4.3/§4.4 and 0009 §1.8
  amended. `Input` takes `show`; the protected row renders one input whose
  type follows `showing`. `Ui.hidden` with `Ui::visible()`; `Root` listens
  for `visibilitychange`, sets it and sends `Request::Hidden`; every
  `revealed`/`phrase` element (editor generated value and generator
  popover, entry and history reveals, Wi‑Fi QR, two-factor codes, generator
  page, suggestions on the locked screen and in Settings, recovery phrase
  grid and Settings phrase, LAN code and comparison codes) is built in a
  closure that reads it. `Controller::window_hidden` drops the reveal
  without touching `active` or checking `working`/epoch; test
  `hiding_the_window_ends_a_reveal_without_activity_or_waiting`; decode
  test for `"hidden"` (a map form is refused). `app.js`: `clearCardMirror`
  instead of `clearControls` on hide.
- 2026-12-01: F4 found while checking "other kinds of fields": rows were
  rebuilt on every structure change. D6: `views::FormRow.field_id`,
  `api::FormRow.key` (a `refs` reference for `Target::FieldId`), `Hash` on
  `api::Role`/`api::FieldKind`, keyed `For` over (key, index, role, kind,
  protected); Move up/down computed when the menu opens. Found, not fixed:
  rows whose index changes are still rebuilt empty (D6).
- 2026-12-01: A first engine-flow build was stopped before it ran, to
  include D6 in the one run.
- 2026-12-01: Step 5. New flow stages 31 (phrase redrawn after a hide),
  56 (entry reveal masked after a hide, two-factor code back), 57–59 (a
  card's security code and an added PIN through Show, Hide, adding a field
  and a hide; saved and revealed as "987"), 83 (generator output redrawn).
  The first runs failed outside the new checks, which all passed: stage 55
  right-clicks the list's last row expecting the login (the card was last),
  the LAN peer expects exactly one entry, and `openItem` clicked a row
  before the page had the epoch the navigation started, so Rust dropped
  the click as stale (by design). The card stages now run after the LAN
  stages, and `openItem` waits for the new `data-qv-epoch`. The cargo test
  discards the harness's stderr, so the failing stage was read by running
  `target/debug/qv-flow-harness` under a private Xvfb with the test's
  environment (temporary numeric sub-stages, removed). Final runs: "full UI
  flow passed" with `QV_TEST_REAL_LINUX_PLATFORM=0` and `=1`.
- 2026-12-01: Step 6. Version 1.3.0 in `Cargo.toml` and `fuzz/Cargo.toml`;
  `cargo update --workspace --offline` in both. The fuzz lockfile still had
  `zxcvbn` 3.1.1 against the workspace's `=3.1.2` pin (plan 0075 D17), so a
  `--locked` fuzz build would have failed; it now matches the main lockfile
  (3.1.2, `fancy-regex` 0.20.2, `itertools` 0.15.0; `chrono` and its
  platform crates dropped with 3.1.1). README, CHANGELOG 1.3.0 section,
  `docs/release-notes/1.3.0.md`, `plans/README.md` (0076 row added).
- 2026-12-01: Step 7 checks: `sh scripts/check-spdx.sh`,
  `sh scripts/check-matrix.sh`, `cargo fmt --check`, workspace
  `cargo clippy --all-targets --locked -- -D warnings` (after the version
  change), `cargo clippy -p qv-ui --target wasm32-unknown-unknown`,
  `cargo clippy -p qv-app --all-targets` with `desktop` and with
  `validation` (all with `-D warnings`), `cargo test -p qv-ui-api` (8),
  `cargo test -p qv-app --lib -- editor_tests hiding_the_window
  workspace_navigation_reveal` (18), `cargo test -p qv-app --features
  validation --lib -- bridge` (15), `sh crates/qv-ui/build.sh`, the engine
  flow above: all pass. Not run (owner: CI runs the suites): workspace
  `cargo test`, the engine boundary test, `cargo deny`/`cargo vet` (no
  workspace dependency change in this plan), Windows GNU Clippy.
- 2026-12-01: Dev APK: `aarch64-linux-android` std added to the 1.98.1
  toolchain (scratch `CARGO_HOME`), then `build-android.sh` (niced,
  `CARGO_BUILD_JOBS=2`): `dist/quickvault-debug.apk`, `aapt` badging
  `org.quickvault.app.dev`, versionCode 10300, versionName 1.3.0, label
  "QuickVault Dev", debuggable; test APK rebuilt beside it. Not installed
  (the owner tests it). Gradle and Kotlin daemons stopped.
- 2026-12-01: At the owner's request the dev APK was installed over the
  previous dev app on the owner's Android test phone (`adb install -r`,
  data kept): `org.quickvault.app.dev` now 1.3.0 (10300); the release app
  was not touched. The owner's phone check is pending.
- 2026-12-01: Found, not fixed: rows whose index changes are rebuilt empty
  (D6; fixed by plan 0078's fills); `stopMedia(document)` on hide also unloads a capture review's
  player, not checked against the review's return path (plan 0075).
