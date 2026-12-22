# Security audits

Every security audit of QuickVault, what it covered, each finding and what
was done about it. Add an entry when an audit arrives and update it as
findings are fixed. An audit with no remaining findings doesn't prove that
QuickVault is secure (spec 0012); it shows what was looked at and what was
found.

| # | Date | Auditor | Scope | Findings | Status |
|---|------|---------|-------|----------|--------|
| [1](#1-outside-ai-run-audit) | 2026-11-08 | An outside reviewer running many DeepSeek agent instances | Whole codebase before 1.0 | 32 | All answered; one device check open |
| [2](#2-lan2-review) | 2026-11-16 | A separate QuickVault agent session (Codex) | LAN/2 authentication, framing, exchange and enrollment | 2 | Both fixed |

Routine checks that aren't audits are listed under
[Continuous checks](#continuous-checks), and the code no audit has looked at
yet is under [Not yet audited](#not-yet-audited).

## 1. Outside AI-run audit

- **Auditor:** an outside reviewer, not a QuickVault developer, who ran many
  DeepSeek agent instances against the code.
- **Code:** the source as of 2026-11-08, before 1.0 and the Tauri + Leptos
  app. Commit `688cbf2` is the last one before the first repairs.
- **Report:** a findings register, a written assessment, a remediation plan
  and proof-of-concept tests. The report itself is not in the repository; the
  [findings ledger](../plans/0046-audit-remediation/FINDINGS.md) records how
  each finding was handled. The audit's harnesses and evidence weren't
  included, so the proofs of concept were not rerun against later code.
- **Fixes:** plans [0046](../plans/0046-audit-remediation/PLAN.md) (first
  batch), [0047](../plans/0047-audit-policy-and-lan-auth/PLAN.md) (LAN
  enrollment redesign, large vaults, file-system policy) and
  [0050](../plans/0050-complete-audit-remediation/PLAN.md) (the rest).

| ID | Area | Outcome | Plan |
|----|------|---------|------|
| QV-001 | Build checks ignored `git` errors | Fixed: the check fails closed | 0046 |
| QV-002 | Environment could override the bundled SQLite build flags | Fixed: the committed flags always apply | 0046 |
| QV-003 | LAN address checks missed IPv4-mapped addresses | Fixed: one shared address policy | 0046 |
| QV-004 | Two deletes at the same time shared one identity | Fixed: random encrypted delete IDs | 0050 |
| QV-005 | LAN enrollment admission and key handover | Fixed: LAN/2 redesign | 0047 |
| QV-006 | LAN failure limit could disturb an accepted session | Fixed: the limit applies before admission only | 0047 |
| QV-007 | Typed LAN addresses didn't replace QR hints | Fixed to spec 0014 §6.4 | 0046 |
| QV-008 | Docs described a removed LAN key schedule | Fixed docs | 0046 |
| QV-009 | LAN listener lifetime and deadline | Fixed | 0047 |
| QV-010 | X-Wing low-order X25519 rejection | Docs clarified; no code change (a change needs its own crypto review) | 0046 |
| QV-011 | Destructive operations ran without a recovery copy | Fixed; later replaced by snapshots inside the vault | 0050, 0059 |
| QV-012 | Dependency versions, `cargo vet` exemptions and a build tool | Fixed; exemptions are documented, see [Not yet audited](#not-yet-audited) | 0050 |
| QV-013 | A vault directory swapped before QuickVault starts | Accepted limitation (owner decision), documented | 0047 |
| QV-014 | `verify` help suggested it repairs vaults | Fixed help and docs | 0046 |
| QV-015 | LAN sessions lacked an absolute deadline | Fixed | 0047 |
| QV-016 | Opening a vault could change a foreign journal or hard-linked file | Fixed: read-only identification first | 0050 |
| QV-017 | Anchors kept in risky places, such as inside the vault folder | Fixed: warnings in the CLI and the app | 0050 |
| QV-018 | Terminal echo came back before secret input ended | Fixed | 0046 |
| QV-019 | Media previews sent whole decrypted files | Fixed: bounded range streaming (now an in-process scheme, 1.2) | 0050 |
| QV-020 | Raw file copies share a replica identity and anchor | Documented; archives and snapshots are the supported copies | 0046 |
| QV-021 | Temporary files could be cleaned up while in use | Fixed: file leases | 0050 |
| T3-01 | Decoded preview pixels may stay in the web engine after lock | No change: the preview is removed on lock; engine limit recorded | 0046 |
| T3-02 | Media playback transport | Fixed; **Android playback check open** | 0050 |
| T3-03 | Clipboard delivery on X11 | Fixed: completed delivery is tracked | 0050 |
| T3-04 | Control and direction characters in displayed text | Fixed: display-only escapes | 0050 |
| T3-05 | Docs overstated memory clearing (HKDF/HMAC state) | Fixed docs | 0046 |
| T3-06 | Damaged external anchors | Fixed: separate status, read-only inspection and recovery guidance | 0050 |
| T3-07 | Full disk and quota errors looked like other failures | Fixed: their own error category | 0050 |
| T3-08 | Large-vault memory use in search and views | Fixed: bounded pages and search | 0047 |
| T3-09 | Version-vector clock limits | Fixed: refused before acceptance, causality kept | 0050 |
| T3-10 | Recovery entries and their files | Fixed: file leases and verified copies | 0050 |
| VW-02 | A save whose anchor update was pending looked like a failure | Fixed: the saved state is reported | 0050 |

## 2. LAN/2 review

- **Auditor:** a separate agent session that hadn't written the LAN code; it
  also wrote the two repairs.
- **Code:** commit `e177ba1` (2026-11-16) plus the 1.0 repairs, pinned in
  `SOURCE-BASELINE.sha256`.
- **Record:** [LAN/2 review](../plans/0065-release-review-repairs/LAN-REVIEW.md).

| # | Finding | Outcome | Plan |
|---|---------|---------|------|
| 1 | Medium: a sync started from an existing copy didn't bound local processing by its deadline | Fixed, with a regression test | 0065 |
| 2 | Medium: transfer progress was counted with a quadratic scan | Fixed, with a regression test | 0065 |

## Continuous checks

- Every plan that changes code gets a fresh-context agent review
  (`REVIEW.md` in the plan). Findings are fixed in that plan or a later one;
  the [plan index](../plans/README.md) shows which reviews are still pending.
- `cargo deny` and `cargo vet` run in CI. A `cargo vet` exemption is not an
  audit.
- CI fuzzes every decoder for 60 seconds on each push; 30-minute campaigns
  run on demand.
- The offline threat-model tests in spec 0012 §1 are checked by
  `scripts/check-matrix.sh`.

## Not yet audited

- **LAN/2 by an outside auditor.** Audit 1 predates the LAN/2 redesign;
  only audit 2 has looked at it (0012 §3, D12).
- **Code since 1.0,** including the Tauri + Leptos app (1.2.0, plans
  0070–0071), two-factor codes (0073), fingerprint unlock for each vault (0074), in-app
  capture (0075), editing protected values in place (0078), the Android
  autofill exclusion (0079), the 2.0 spaces (0080 Tasks and Canvas with
  the board scene parser, 0082 Files with thumbnails decoded without a
  per-file action, 0083 Notes), the 30-day quick unlock (0081), 2.1's
  task duplicates and times (0084, which copies field values between
  protected containers) and 2.2's Android screenshot setting (0085, which
  clears `FLAG_SECURE` on request and changes the lock watcher's
  protection rule) and the PDF viewer (0086: hostile PDFs parsed and
  rendered in the app process by `hayro`, whose SIMD and codec dependencies
  use `unsafe`) and archive browsing (0089: hostile ZIP and TAR archives
  parsed by QuickVault's own readers and decompressed in the app process
  by `flate2`, `lzma-rust2`, `ruzstd` and `libbz2-rs-sys`, which use
  `unsafe`; files added to Files from an archive) and formatted notes
  (0090: note text from the vault parsed as light Markdown and drawn as
  elements, never as markup). Their fresh-context reviews are pending.
- **Dependencies** with no audit for the pinned version: the OPAQUE family
  (`opaque-ke`), `libcrux-kem` (X-Wing), `rusqlite` with its bundled SQLite,
  and the RustCrypto AEAD, hash, HKDF and Argon2 crates.
- **Attended device checks** on the phone and native Windows; see the
  release notes of each version.
