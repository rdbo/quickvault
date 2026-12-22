# Plan 0090 — Formatted notes: bold, italic, larger text, lists and checklists

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — focused gates pass; phone keyboard check and fresh-context review pending | 2026-12-22 | 2026-12-22 (owner request; design delegated, standing 2026-11-02) | 0016 §7, 0008 §4.2, 0004 §4.1 |

## Intent

The owner wants the Notes space's text to be richer to edit (2026-12-22):
bold, italic, bigger text, checklists and the like. Notes were plain text
(plan 0083); 0016 Open Question 10 kept formatting open.

## Scope

**In scope:** bold, italic, strikethrough; two larger text sizes (heading,
subheading); bulleted, numbered and check lists; a toolbar, shortcuts and
typed list markers; undo and redo; cards and search over the text without
its markers; read-only notes shown formatted.

**Out of scope:** nested lists, links, images, tables, colors inside the
text, underline (Markdown has none); formatting in Vault items' notes,
tasks and text files; ticking a checklist from a card; sorting the list by
title (stays in Open Question 10).

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| Note convention, list, actions, bounds | 0016 §7 | Accepted | amended in step 1 |
| Vault text is never raw HTML or executable Markdown | 0008 §4.2 | Implemented contract | kept: the page builds elements and text nodes only |
| Entry limits, `notes` and custom fields | 0004 §4.1, 0015 | frozen | unchanged: no new key, value or format version |

## Decisions needed

None open. Owner-delegated, recorded to overturn:

1. **What is stored.** Light Markdown in the entry's `notes`, marked by a
   text field `Format` = `Markdown`. Rejected: HTML (a hostile-input parser,
   unreadable in older apps), a separate field for styles (the text and its
   styles could diverge in a conflict or an older app's edit).
2. **The marker field.** Without it, `*` or `# ` in notes that already exist
   would turn into formatting. A note without the marker is plain text, and a
   note with no formatting is stored plain and unmarked, so existing notes
   keep their exact text.
3. **An editor that shows the formatting**, not Markdown source with a
   preview: the owner asked for bold and bigger text, not for a syntax.
4. **Own editing model, no dependency.** The text and every edit are plain
   Rust (`qv-ui-api::richtext`), tested without a browser. The page lets the
   webview insert typed text inside one line and does the rest through the
   model; `execCommand` (deprecated, engine-dependent, adds inline styles the
   CSP drops) is not used.
5. **Bounds** stay 32 KiB, counted over the marked text.

## Design

- `qv-ui-api/src/richtext.rs`: `Doc` (blocks of styled runs), `parse`,
  `source`, `from_plain`, `plain`, `is_plain`, and the edits (`set_style`,
  `set_kind`, `insert`, `delete`, `enter`, `join_back`, `join_next`).
  Positions are (block, UTF-16 offset), the DOM's unit. Parsing never fails:
  what is not a marker is text. `parse(source(d)) == d`.
- The page and backend always exchange the marked form; `notes.rs` converts
  on read and save (`qv-ui-api` becomes an unconditional, key-free
  dependency of `qv-app`; it brings no new crate).
- `qv-ui/src/richtext.rs`: the `contenteditable` text, its toolbar and undo
  history. One `div` per line, the kind in `data-b`; list marks are CSS.
  Anything unexpected in the DOM is read as text and drawn again.
- Undo history is page memory (at most 100 steps), dropped with the note.

## Steps

- [x] 1. Specs: 0016 §7, Open Question 10, Changelog.
- [x] 2. Text model with tests.
- [x] 3. Backend conversion, cards and search, with tests.
- [x] 4. Page editor, toolbar, CSS, `app.js` keyboard rule; `build.sh`.
- [x] 5. Real-window check; docs; gates.

## Test plan

- Model: round trips (fixed cases and generated text), literal markers,
  edits over surrogate pairs and across blocks.
- Backend: an existing plain note with markers keeps its exact text; a
  formatted note is marked, listed and searched without markers; removing the
  formatting removes the marker; other fields are kept.
- Real window: typing, toolbar, lists, undo, save and reopen.

## Risks and stop conditions

- Input methods: a composing keyboard owns the DOM until it ends; the page
  must not draw then.
- Lost typing: a value over the bound never replaces a stored one.
- Older versions show and edit a formatted note as its Markdown text.

## Documentation

`CHANGELOG.md`, `README.md`, `crates/qv-app/README.md`, 0016, `plans/README.md`.

## Revisions

None.

## Execution log

- 2026-12-22: Steps 1–4 done. Added beyond the sketch: `typed_mark` (a mark
  typed at a line's start) and `insert_part` (text copied in a note keeps its
  formatting when pasted while the same page is open).
- 2026-12-22: Step 5. Real window (WebKitGTK, Xvfb, synthetic vault): typed
  marks, bold and italic by shortcut and toolbar, lists, ticking, splitting
  and joining lines, replacing a selection across lines, cut and paste, undo
  and redo, reopening, cards, both themes, phone width. Found and fixed: a
  finished save drew the note again and dropped its undo history; the
  toolbar's Undo and Redo were off screen at phone width.
- 2026-12-22: Passed: `qv-ui-api` and `qv-app` tests, Clippy for both
  (headless and `desktop`) and for `qv-ui` (wasm32), `cargo fmt --check`,
  SPDX and matrix checks. `Cargo.lock` unchanged, no new crate.
- Not run here: the full workspace tests and Clippy, `validation`-feature
  tests, Windows and Android targets (CI); an input method or phone
  keyboard, whose composition path no test covers.
- Known limits: a plain note within a few bytes of 32 KiB with many `*`, `~`
  or `\` characters now opens read-only (0016 §7.5); checklist boxes are not
  announced by screen readers.
