# Plan 0081 — Quick unlock lasts 30 days

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — focused checks pass; dev APK built; phone install, full gates and fresh-context review pending | 2026-12-12 | 2026-12-12 (owner request) | 0002 §5.4 |

## Intent

Owner request, 2026-12-12: "can you increase the vault fingerprint unlock
to 30 days? my password is too hard for me to type every week." The
maximum age of a quick-unlock enrollment goes from seven days to thirty.

## Findings

- The age is one constant, `qv_platform::quick_unlock::MAX_AGE`, checked
  against the boot clock (`Slot::expired`, and on load of the persisted
  state). The state file stores the enrollment's boot uptime, not a
  deadline, so the file format (0015) is unchanged and existing
  enrollments get the longer limit, counted from their enrollment.
- The Android keystore key carries no validity period of its own (each
  use needs a Class 3 biometric, 0002 §5.2); nothing else expires.
- Unchanged: a phone restart, three failed attempts, a password change or
  rotation, and loss of trusted policy state still require the master
  password (0002 §5.4).

## Security impact

A longer limit only matters while the phone runs without a restart. It
widens the window in which a lost, still-running phone needs only an
enrolled fingerprint rather than the password, and the time in which the
owner never types the master password (more risk of forgetting it). The
per-use biometric (Class 3, invalidated by new enrollments) and the restart
rule are unaffected. No claim that this is safe is made from the spec or
the tests (0012).

## Decisions needed

None: the owner chose the value.

## Steps

- [x] 1. Spec: 0002 §5.4 "seven-day" → "thirty-day maximum age" (owner,
  2026-12-12, plan 0081), Changelog line.
- [x] 2. Code: `MAX_AGE` = 30 days; user-visible texts (`qv-ui` pages
  quick-unlock hint, `qv-app` ops enable notice) and test comments.
  Tests already use `MAX_AGE`, so they cover the new limit unchanged.
  Verify: `cargo test -p qv-platform`, Clippy for qv-platform and qv-app
  (desktop), qv-ui wasm Clippy and `build.sh`.
- [x] 3. Docs: `CHANGELOG.md` Unreleased, `crates/qv-app/README.md`. Past
  release notes stay as released.

## Test plan

Focused: `cargo test -p qv-platform --locked` (the expiry tests compute
their times from `MAX_AGE`), Clippy as above, `cargo fmt --check`, SPDX.
Full gates and the fresh-context review are owner actions (the owner asked
not to rerun everything now).

## Documentation

0002 §5.4 + Changelog, `CHANGELOG.md`, `crates/qv-app/README.md`,
`plans/README.md` row.

## Execution log
- 2026-12-12: Steps 1–3 done as planned. Checks: `cargo test -p
  qv-platform --locked` (54 passed; the expiry tests use `MAX_AGE`), Clippy
  `-D warnings` for qv-platform (all targets), qv-app (desktop, all targets)
  and qv-ui (wasm32), `build.sh`, `cargo fmt --check`, SPDX: all pass. Dev
  APK built. Not run: the full workspace tests, validation and
  instrumentation tests (owner asked not to rerun everything). Found, not
  fixed: the released app keeps seven days until the next release.
