# Plan 0076 — Android dev app

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — instrumentation tests, the isolated packager and a release build not run here; fresh-context review pending | 2026-11-30 | 2026-11-30 (owner: "yes please"; desktop "you be the judge of that") | 0009 §2 |

## Intent

Owner, 2026-11-30: "Maybe we should have a "dev" app, with a "dev" little
banner on the icon, so that we separate the dev testing from production."
It came up because the phone holds the released 1.2.1 (release key) and a
debug APK cannot update it (`INSTALL_FAILED_UPDATE_INCOMPATIBLE`); replacing
it would delete its data.

## Decisions (owner-delegated, standing 2026-11-02)

- **D1 Android debug builds are their own app.** The debug build type gets
  `applicationIdSuffix = ".dev"`, set in `tauri.conf.json`
  (`bundle.android.debugApplicationIdSuffix`): tauri-cli 2.12.4 rewrites that
  line of `build.gradle.kts` on every build and drops a hand-written one.
  The app is `org.quickvault.app.dev`, its tests
  `org.quickvault.app.dev.test`. Release builds keep `org.quickvault.app`.
  The code namespace, JNI class names and the native library are unchanged;
  only the install identity differs. Each app has its own private data,
  vaults, Android Keystore keys (quick unlock) and autofill registration, so
  dev testing never touches the production app on the same phone.
- **D2 Name and icon.** Labels come from `@string/app_name`; the debug
  source set overrides it with "QuickVault Dev" and the adaptive icon with a
  variant: the vault door slightly smaller and higher, over an amber band
  across the foot with "DEV" cut out of it (vector paths, so the band also
  works as the monochrome layer). The mask shape clips the band, like a
  sash.
- **D3 Desktop unchanged** (owner: "you be the judge"). On desktop the
  owner's daily app is the source build, and debug and release builds share
  one data location (vault list, settings). Separate dev data there would
  hide the owner's vaults after the next rebuild, and there is no installed
  release build beside it to confuse. No desktop dev badge either: it would
  sit permanently on the owner's daily app.
- **D4 Tooling follows the ID.** `build-android.sh` expects
  `org.quickvault.app.dev` and the "QuickVault Dev" label for debug packages
  and `org.quickvault.app`/"QuickVault" for release (so a release can never
  carry the dev identity); `test-android.sh` installs and instruments the dev
  pair. The instrumentation tests start `MainActivity` in the target
  context's package instead of a fixed one, and the test manifest lets the
  Android Gradle plugin set the instrumentation target. The isolated
  packager drops the suffix so its disposable IDs stay as they were. The
  validation-only autofill trust of its own test package names the dev test
  package (validation packages are debug builds).

## Steps

1. [x] Gradle suffix, manifest labels, debug strings and icon (D1, D2).
2. [x] Tests, test manifest, `android.rs` fixture package (D4).
3. [x] `build-android.sh`, `test-android.sh`, isolated packager (D4).
4. [x] 0009 §2, `crates/qv-app/README.md`, CHANGELOG.
5. [x] Build the debug APK, inspect both manifests, install the dev app on
   the owner's phone next to 1.2.1 (owner request).

## Risks and stop conditions

- A release package with the dev identity: `build-android.sh` refuses it.
- The test APK's instrumentation target must be the dev app: checked with
  `aapt dump xmltree` after the build.

## Execution log

- 2026-11-30: Steps 1–4. The first build kept `org.quickvault.app`:
  tauri-cli removed the hand-written `applicationIdSuffix` and writes its own
  from `bundle.android.debugApplicationIdSuffix`, now set to ".dev". Debug
  APK built and checked by `build-android.sh`: package
  `org.quickvault.app.dev`, label "QuickVault Dev", permissions as plan 0075,
  camera and microphone optional. `aapt` on the test APK: package
  `org.quickvault.app.dev.test`, instrumentation
  `android.test.InstrumentationTestRunner` targeting `org.quickvault.app.dev`,
  provider `org.quickvault.app.dev.test.vault-import`; the APK carries the
  dev icon resources. Icon checked as an SVG mock (circle and rounded-square
  masks, 48 px). Not run: the instrumentation tests, the isolated packager,
  a release build (CI builds the debug pair). Install pending: the phone
  disconnected before it.
- 2026-11-30: Installed `org.quickvault.app.dev` on the owner's phone with
  `adb install` (Success), beside the release `org.quickvault.app` 1.2.1,
  which was not touched. At the owner's request ("uninstall the non
  production stuff that we dont use anymore") the old test packages
  `org.quickvault.app.test`, `org.quickvault.isolated` and
  `org.quickvault.feasibility` were uninstalled; the phone keeps
  `org.quickvault.app` and `org.quickvault.app.dev`.
