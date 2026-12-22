# Plan 0091 — Release 2.3.0

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — commit, CI, tag and push are the owner's | 2026-12-22 | 2026-12-22 (owner request: "make a new release, v2.3.0"; choices delegated, standing 2026-11-02) | 0012 §3, 0015 |

## Intent

Release what followed 2.2.0: the PDF viewer (0086–0088), archives as
folders (0089), formatted notes (0090) and their fixes.

## Scope

**In scope:** version, changelog, release notes, project status; the
dependency updates that `cargo deny` requires before a release.

**Out of scope:** commit, tag and push (the owner); any behaviour change.

## Spec basis

0012 §3 (release gates, supply chain). Formats are unchanged (0015).

## Decisions needed

None open. Owner-delegated:

1. **Patch updates instead of ignores** for the advisories and yanked
   versions plan 0086 found and left: `serde_json` 1.0.154 → 1.0.157
   (RUSTSEC-2026-0649, -0650, -0659), `url` 2.5.8 → 2.5.9
   (RUSTSEC-2026-0592; brings `form_urlencoded` 1.2.3), `cookie` 0.18.2 →
   0.18.4 (RUSTSEC-2026-0594), `serde`, `serde_core` and `serde_derive`
   1.0.229 → 1.0.230 and `pin-project-lite` 0.2.17 → 0.2.19 (yanked). No new
   crate.
2. **RUSTSEC-2026-0620** (`curve25519-dalek` 4.1.3) is ignored with its
   reason in `deny.toml`: 4.x compiles the faulty AVX-512 backend only with
   a nightly compiler, and every shipped build uses the pinned stable
   toolchain. The fix is 5.1.0, which no stable `opaque-ke` accepts.
   Rejected: a pre-release `opaque-ke`, a cryptographic change (0002, 0005)
   no release should carry in passing.

## Steps

- [x] 1. Version 2.3.0 in both workspaces and lock files.
- [x] 2. Dependency updates, `deny.toml`, `supply-chain/config.toml`.
- [x] 3. Page build, Clippy, tests of the crates that use what changed,
  deny and vet.
- [x] 4. `CHANGELOG.md`, `docs/release-notes/2.3.0.md`, `README.md`,
  `docs/SECURITY-AUDITS.md`, plans index.

## Risks and stop conditions

- An advisory that affects a shipped build and has no compatible fix.

## Documentation

As in step 4.

## Revisions

None.

## Execution log

- 2026-12-22: Steps 1, 2 and 4 done. `fuzz/Cargo.lock` had missed
  `qv-app`'s dependency on `qv-ui-api` (plan 0090), which would have failed
  CI's locked fuzz build; the update adds it.
- 2026-12-22: Step 3 done; results are in `docs/release-notes/2.3.0.md`.
  Not run locally: the full workspace tests, other targets, `validation`
  tests and fuzzing (CI).
