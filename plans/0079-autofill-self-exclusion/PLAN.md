# Plan 0079 — Keep other autofill services out of the app's own window

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — light gates and dev APK build pass; instrumentation run, phone check, CI and fresh-context review pending | 2026-12-03 | 2026-12-03 (owner report; decisions owner-delegated, standing 2026-11-02) | 0008 §3 |

## Intent

Owner report, 2026-12-03: "sometimes when i save a password, i get a Google
Password Manager prompt. I think that should be disabled somehow. After all,
this is a password manager, why would I want another one."

The prompt also shows a leak: when the system autofill service offers to
save, the values typed into QuickVault's inputs (master password, item
passwords) have already reached that service. The app's own window must not
be offered to another autofill service.

## Findings

- **F1 (Android, cause).** Android's autofill framework reads the webview's
  forms through Chromium's virtual view structure and passes them to the
  selected autofill service (Google's, by default). The page's
  `autocomplete="off"` (`qv-ui` inputs) does not stop it, and
  `saveFormData = false` (`MainActivity.onWebViewCreate`) only concerns
  WebView's old internal form database. Nothing marks the window or the
  webview unimportant for autofill.
- **F2 (QuickVault's own service).** `QuickVaultAutofillService` already
  ignores requests from its own package (`MainActivity.kt`, `pkg ==
  packageName`), so only other services are affected.
- **F3 (Windows).** The webview is built with `general_autofill_enabled(false)`
  (`qv-app/src/bridge/mod.rs`), WebView2's password autosave is off by
  default, and the profile is InPrivate (`incognito(true)`). No change.
- **F4 (Linux).** WebKitGTK has no form autofill or password saving of its
  own (browsers built on it add their own). No change.

## Scope

**In scope:**
- 0008 §3 Autofill row: the app's own window is not offered to OS autofill
  services, per platform, with the OS limit.
- Android: mark the activity's window and the webview
  `IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS`.
- An instrumentation assertion in the existing platform test.

**Out of scope:**
- QuickVault's own autofill service behaviour (0009 §4).
- Removing the long-press text menu (plan 0069 keeps it for Paste).
- Windows/Linux code (F3, F4).

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| OS autofill does not see the app's own inputs | 0008 §3 Autofill row (amended, step 1) | Draft (section amended on owner report) | Like FLAG_SECURE in the Screenshots row |
| Webview secret inputs, framework copies | 0008 §1.1/§4.4 | Draft | Unchanged |

**Spec changes required:** 0008 §3 Autofill row and Changelog (step 1).

## Decisions needed

None open. Owner-delegated (standing 2026-11-02):

1. **Where the flag goes.** On the window's decor view (in `onCreate`, after
   `super.onCreate`, where the activity already reads the decor view) and on
   the webview (in `onWebViewCreate`). The decor flag also covers the video
   player's full-screen view (added to the decor) and any later view; the
   webview flag stays correct if a wrapper reparents the webview.
2. **The OS limit is documented, not worked around.** Android documents that
   "no" does not guarantee exclusion when the user explicitly requests
   autofill (for example an "Autofill" item in the text menu). The text menu
   stays (Paste, plan 0069); the spec row states the limit.
3. **No Windows change.** Disabling WebView2 password autosave explicitly
   would need a COM call in `qv-win` for a setting that is already off by
   default in an InPrivate profile; the spec row records the defaults the
   app relies on.

## Design

**Components touched:** `crates/qv-app/gen/android` (Android OS adapter,
Kotlin activity). No Rust, no frontend, no trust-boundary change.

**Interfaces:** none. Two property assignments:

```kotlin
// onCreate, after super.onCreate(state):
window.decorView.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
// onWebViewCreate, after super.onWebViewCreate(view):
view.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
```

minSdk is 29, so the API 26 property needs no version guard.

**Data and control flow:** set before the page loads (`onWebViewCreate` runs
when the webview is created, like the existing hardening). Android then
leaves the webview out of the autofill structure it gives services, so a
service gets no fields to fill or save.

**Secrets and hostile input:** reduces where typed secrets go; no new data.

**Errors:** none; the assignments cannot fail on API 29+.

**Dependencies:** None.

## Steps

### Step 1 — Spec amendment

- [x] **Do:** extend 0008 §3's Autofill row: the app's own window is not
  offered to other autofill services (Android: window and webview marked not
  important for autofill; an explicit user autofill request may still reach
  the selected service, an OS limit; Windows: WebView2 general autofill off,
  password autosave left at its default off, InPrivate profile; Linux:
  WebKitGTK has none). Add a Changelog line.
- **Files:** `specs/0008-memory-and-side-channels.md`
- **Done when:** the row states the rule and the limit; Changelog dated
  2026-12-03 cites plan 0079.
- **Verify:** read the row.

### Step 2 — Android exclusion

- [x] **Do:** the two assignments in the Design section, each with a short
  comment citing 0008 §3.
- **Files:** `crates/qv-app/gen/android/app/src/main/java/org/quickvault/app/MainActivity.kt`
- **Done when:** both assignments are in place before the page loads.
- **Verify:** dev APK build and Android clippy/test (deferred, see Test plan).

### Step 3 — Instrumentation assertion

- [x] **Do:** in `PlatformTest.testSecureWindowKeyboardSettingsLifecycleAndEngineBoundary`,
  next to the settings assertions, assert the decor view's and the webview's
  `getImportantForAutofill()` equal `IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS`
  and `view.isImportantForAutofill()` is false.
- **Files:** `crates/qv-app/gen/android/app/src/androidTest/java/org/quickvault/app/PlatformTest.java`
- **Done when:** the assertions are in the existing test.
- **Verify:** the Android instrumentation run (deferred).

### Step 4 — Documentation

- [x] **Do:** `CHANGELOG.md` Unreleased entry; plan index row; execution log.
- **Files:** `CHANGELOG.md`, `plans/README.md`, this plan.
- **Done when:** entries cite plan 0079.
- **Verify:** `sh scripts/check-spdx.sh`

## Test plan

- Final verification: all `AGENTS.md` gates on the final tree, plus the
  Android feature clippy/test and the dev APK build. **Deferred:** the owner
  asked for no builds on 2026-12-03 (CPU use); run them when the owner agrees.
- Instrumentation: step 3 assertions.
- Phone check (owner): with Google as the autofill service, install the dev
  app, create or edit an item with a password and save it, and unlock with
  the master password: no Google save prompt and no Google suggestions above
  the keyboard in QuickVault's fields; other apps still autofill as before.
- Rejection, malformed-input and crash-path tests: not applicable (no input
  handling changes).
- 0012 §1 matrix rows addressed: none (no listed row covers OS autofill of
  the app's own window).

## Risks and stop conditions

- If the phone check still shows Google's save prompt or suggestions in
  QuickVault, stop: Chromium may notify the framework without consulting the
  view's importance on that WebView version. Record it in the spec row's
  limit and re-plan (options: a page-level change of input semantics, or
  the documented limit); do not add an engine workaround.
- If excluding the window breaks QuickVault's own autofill handoff screen,
  stop and re-plan (not expected: the handoff fills other apps' windows).

## Documentation

- [x] `CHANGELOG.md` — Unreleased entry
- [x] `ARCHITECTURE.md` — no change
- [x] Specs — 0008 §3 Autofill row + Changelog; status unchanged
- [x] `AGENTS.md` — no change

## Revisions

None.

## Execution log

- 2026-12-03: Steps 1–4 done. 0008 §3 Autofill row and Changelog;
  `MainActivity.kt` sets `IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS` on
  the decor view (`onCreate`, after `super.onCreate`) and on the webview
  (`onWebViewCreate`, before the settings hardening); `PlatformTest` asserts
  both flags and `isImportantForAutofill() == false`; CHANGELOG and plan
  index. Verification: `sh scripts/check-spdx.sh` passed (exit 0). Not run,
  owner asked for no builds (2026-12-03): `cargo fmt --check`, clippy and
  tests (no Rust source changed), the Android feature clippy/test, the dev
  APK build (Kotlin compile), the instrumentation test and the phone check.
  These and the fresh-context review remain before the owner commits.
- 2026-12-03: Owner allowed builds. `sh scripts/check-spdx.sh`, `cargo fmt
  --check` and `sh scripts/check-matrix.sh` pass. `build-android.sh` (niced,
  2 jobs) built the dev APK and the test APK, exit 0: the edited
  `MainActivity.kt` (its warnings carry the shifted line numbers, none on
  the new lines; all are older deprecations) and `PlatformTest.java`
  compiled. Gradle daemon stopped afterwards. Workspace clippy/test left to
  CI (no Rust source changed; owner, 2026-11-29). Pending: the
  instrumentation run and the phone check (no phone connected), and the
  fresh-context review.
