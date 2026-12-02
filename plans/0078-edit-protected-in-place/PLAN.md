# Plan 0078 — Edit protected values in place

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented — gates run as logged; dev APK built; phone check, CI and fresh-context review pending | 2026-12-01 | 2026-12-01 (owner feedback on the 1.3.0 dev APK; decisions owner-delegated, standing 2026-11-02) | 0008 §4.4, 0009 §1.8 |

## Intent

Owner feedback on the item editor, 2026-12-01 (1.3.0 dev APK):

1. "Why is there a "Change" button in the input field? it takes a lot of
   space and I don't feel it's necessary, considering we are editing the
   item."
2. "The "eye" button in a hidden field, gets close to the text but far from
   the other buttons on the right. Which I feel is odd."
3. "Editing a hidden field will wipe it first, not letting me actually edit,
   instead it just overwrites. I don't see a need for this kind of security,
   considering the user could already unhide the field and even copy the
   field."
4. "Is it really necessary to differ a "generated" field from a non
   generated field?"

Then follow-up: settled points are fixed at once; UX questions are defended
or fixed. None of the four is defensible as is (below), so all are fixed,
for 1.3.0 (not tagged yet).

## Findings

- **F1.** All four come from plan 0040's rule "protected values are never
  prefilled": a saved protected value never reaches the page, so the editor
  can only show "•••••••• Saved" with "Change", which opens an *empty*
  input (× keeps the saved value). A generated value (and a card number
  from the start box) is moved into the field in Rust, so it too has no
  input: it shows as dots with a "Generated" tag, the eye and "Change"
  (`qv-ui/src/editor.rs` `ValueMode::{Saved, Generated}`).
- **F2 (item 2).** In that dots display the eye sits inside `.ie-saved`
  right after the dots, and "Change" has `margin-left:auto`, so the eye
  floats by the text, away from "Change" and the dice (`app.css` `.ie-saved`,
  `.ie-change`). In a typed field the eye is at the right.
- **F3 (item 3, defence considered).** The rule kept saved secrets out of
  the renderer while a form is open. But the item view already reveals
  (30 s) and copies the same values, and the editor already holds every
  *typed* secret in its inputs for the whole edit (0008 §4.4). Loading a
  value into a masked input when the user starts editing *that field* adds
  no new kind of exposure; editing other fields (a title) still loads
  nothing. Not defensible against the cost (no way to edit, only retype).
- **F4 (item 4).** "Generated" told the user that the value lived in Rust
  and not in an input. With values loaded into inputs the distinction has
  no use; the generator popover still shows the exact entropy before "Use
  it".
- **F5.** The frame's `FormRow.shown` sent a revealed replacement to the
  page for 30 s, used only by the dots display. With one input per field,
  Show flips the type of the input that already holds the value (plan
  0077), so `shown` is no longer sent.
- **F6.** Plan 0077 D6 left rows whose index changes (a removal above, a
  move, a type change) rebuilt with an empty input while Rust keeps the
  value. The same fill that loads a saved value can redraw them.

## Decisions (owner-delegated, standing 2026-11-02)

- **D1 One input per protected field.** Every protected one-line field
  (saved, typed, generated, from the start box) is one masked input; the
  card number keeps showing digits. Show (eye), the dice (passwords) sit
  together at the right of the box. "Change", × ("keep the saved value")
  and the "Saved"/"Generated" tags and phone status chips go. Card checks
  stay. Protected multi-line fields work the same way (a textarea cannot be
  masked, so editing one shows it, as typing one always did).
- **D2 Load on touch.** A saved value reaches the page only when the user
  focuses that field's input, or presses Show on it (new act
  `WsAct::LoadSaved(index)`; Show loads first). Until then the input is
  empty with the masked text as placeholder ("••••••••", a card's "•••• 4242").
  Rust copies the saved value into the field's replacement, so the input
  and Rust agree and Save writes back the same value when nothing changed.
  Blank still means "keep the saved value" (unchanged rule); the placeholder
  then shows the dots again.
- **D3 Fill protocol.** Rust puts a value into an input with a *fill*: the
  frame row carries `fill: (serial, value)` while one is pending. The page
  applies each serial once and confirms it (`WsAct::Filled(index, serial)`),
  which drops it from later frames. Typing wins: Rust drops a pending fill
  when the field is typed into, and the page skips a fill if the input was
  typed into since it last gained or lost focus (the only way a fill can be
  older than what is typed: the load runs on focus, every other fill follows
  a click elsewhere). Fills come from: a load (D2), "Use it" and "generate
  into", a start-box card number, and a row whose index changed while it
  holds a value (F6). Two-factor rows and too-large rows never get one.
- **D4 Too large.** A protected value over the editor's bound, or not
  UTF-8, is shown as too large to edit (as plain values already are)
  instead of an input the load could not fill.
- **D5 Spec.** 0008 §4.4 states when the editor puts a protected value into
  an input; 0009 §1.8's editor bullets follow (no Saved/Change, Use it fills
  the input). Wire: page↔backend only, one binary; not a registered format
  (0015).

## Steps

1. [x] Specs 0008 §4.4, 0009 §1.8 + changelogs.
2. [x] Rust: `EntryForm.fills`/`fill_serial` replace `generated`/`filled`;
   `LoadSaved`, `Filled`, Show loads; typing drops a fill; fills on use,
   start box, remap/undo; too-large protected values; view and frame rows
   (`fill`, no `shown`/`generated`/`filled`); unit tests.
3. [x] Page: `Input` applies fills (card numbers grouped; `qv-fill` event
   for the card mirror); editor rows without Saved/Generated modes; focus
   loads; CSS cleanup.
4. [x] Flow: stage 4 expects the generated value in its masked input; new
   stage: edit the saved card, the security code loads on focus, is edited
   in place and saved.
5. [x] Docs: CHANGELOG 1.3.0, release notes (and drop the 0077 D6 known
   issue if F6 holds), plans index.
6. [x] Checks: SPDX, fmt, clippy (workspace, wasm, app features), focused
   tests, page build, engine flow; dev APK rebuilt.

## Risks and stop conditions

- A fill must never carry a two-factor URI or a value the page cannot
  edit (D3, D4): the view filters by kind and bound.
- Stop if a spec requirement forbids loading a value into an input after
  an explicit action (none found: 0008 §4.3/§4.4 require masking, bounds,
  clearing on submit/cancel/lock).

## Documentation

0008, 0009 (text, changelogs), CHANGELOG, release notes 1.3.0,
`plans/README.md`.

## Execution log
- 2026-12-01: Plan written from the owner's feedback; F1–F6, D1–D5.
- 2026-12-01: Step 1. 0008 §4.4 (when the editor puts a protected value
  into an input; once, confirmed), 0009 §1.8 (one input per protected
  field; the card-number sentence: a saved number shows its last four until
  focused, a start-box number goes into the input), changelogs.
- 2026-12-01: Step 2. `EntryForm.{loaded, fills, fill_serial}` replace
  `generated`/`filled` (display-only); `EntryForm::fill`. `ops::load_saved`
  (protected, not two-factor, not too large; no-op when already loaded or
  empty), `WsAction::{LoadSaved, Filled}`, Show on a replacement loads
  first; typing drops a pending fill and the `loaded` mark; Save skips
  loaded-untouched values; `UseGenerated`/`GenerateInto` and the start-box
  card number fill; two-factor setups never do. `remap` fills every moved
  replacement, `undo_remove` the restored one (F6). `too_large` now covers
  protected values (over `MULTI_MAX` or not UTF-8), and a replacement
  input to such a row is refused. Views/frame row: `fill` added;
  `generated`, `filled`, `shown` removed. Tests: four updated, two new
  (`a_saved_protected_value_is_edited_in_place_once_its_field_is_touched`,
  `a_protected_value_the_editor_cannot_hold_is_not_loaded`).
- 2026-12-01: Step 3. `Input` takes `fill`: applies each serial once
  (tracked node refs, so a fill that comes with a rebuilt row waits for its
  input), skips it when typed into since the last focus change, groups a
  card number, dispatches `qv-fill` (app.js updates the card mirror) and
  confirms with `Filled`. Editor: `ValueMode::{Saved, Generated}` and the
  `changing` set removed; Protected and Multi rows are one input whose box
  loads on `focusin` from the input; placeholder is the masked text for a
  saved value; eye enabled for saved or replaced values; status chips keep
  only card checks. CSS: `.ie-saved*`, `.ie-st .ico` removed.
- 2026-12-01: Step 4. Flow stage 4 waits for the generated value in
  `#ws-replacement-1` (masked); new stage 60 edits the saved card: both
  inputs empty with dots (number shows its last four), no "Change",
  focusing the security code loads "987" masked and leaves the number
  unloaded, typed "9876", the number loads grouped on focus, saved and
  revealed as "9876".
- 2026-12-01: Step 5. CHANGELOG 1.3.0 entry (and the 0077 entry's open
  case marked fixed), release notes section, review status 0075–0078,
  known issue (0077 D6) removed; plan 0077 log notes the fix.
- 2026-12-01: Step 6 checks: `cargo fmt --check` (after `cargo fmt`),
  `sh scripts/check-spdx.sh`, `sh scripts/check-matrix.sh`, workspace
  `cargo clippy --all-targets --locked -- -D warnings`, `-p qv-app
  --all-targets` with `desktop` and with `validation`, `-p qv-ui --target
  wasm32-unknown-unknown` (all `-D warnings`), `cargo test -p qv-ui-api`
  (8), `cargo test -p qv-app --lib` (127 passed, 1 ignored), `cargo test -p
  qv-app --features validation --lib -- bridge` (15), `sh
  crates/qv-ui/build.sh`, engine flow (`qv-flow-harness` under a private
  Xvfb) with synthetic and real Linux services: "full UI flow passed" both.
  Not run (CI): workspace `cargo test`, the engine boundary test, deny/vet
  (no dependency change), Windows GNU Clippy.
- 2026-12-01: Dev APK rebuilt (`build-android.sh`, page and app
  recompiled): `org.quickvault.app.dev`, 1.3.0 (10300), "QuickVault Dev",
  debuggable, SHA-256 `5eb275d7f440d76aca0215945da568017bea70688393064dd129e2c0587cd47f`.
  Not installed here; the owner installs and tests it. Gradle daemon
  stopped.
