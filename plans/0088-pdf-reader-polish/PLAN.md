# Plan 0088 — PDF viewer: reader controls and fixes

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented | 2026-12-18 | 2026-12-18 (owner request; design delegated, standing 2026-11-02) | 0009 §1.8, 0003 §6.4 |

## Intent

Owner feedback on plan 0087 (2026-12-18): Ctrl+scroll does not zoom; the
page indicator changes width as the number grows and pushes the controls;
closing Find also closes the document; Ctrl+F opens the app's command bar
behind the viewer as well; there is no way to go to a page. The owner asked
for the basic features and polish of a PDF reader.

## Scope

**In scope (fixes):**
- Ctrl+wheel zooms (mouse and touchpad), anchored at the pointer.
- Pinch zoom's `change` event did not bubble, so with Leptos's delegated
  events it never reached the page: dispatch it bubbling.
- Fixed-width page and zoom indicators (tabular figures, width from the
  page count).
- Escape closes Find first wherever focus is in the viewer; closing Find
  returns focus to the pages. Find's close and toggle buttons stop the click.
- The viewer keeps Ctrl+F and Ctrl+K from the app's shortcuts (the command
  bar no longer opens behind it).

**In scope (reader features):**
- A floating page bar over the pages (bottom centre): previous and next
  page, a page number field (type a page, Enter), "of N"; zoom out, zoom
  level (click for Fit), zoom in; Fit width / Fit page; Rotate. The zoom
  group leaves the top bar.
- Fit page: the page column is sized so a whole page fits the view
  (the first page's shape); zoom levels apply on top of either fit.
- Rotate the view by 90° steps (all pages; R key); highlights turn with
  the pages; images are requested at the rotated width.
- Zooming keeps the point at the centre of the view (or under the pointer
  for Ctrl+wheel) in place.
- In Fit page, Page Up/Page Down and Space move by whole pages; at the end
  of the document the indicator shows the last page.
- Find: "Searching…" while a query is typed and not answered yet; F3 /
  Shift+F3 and Ctrl+G / Ctrl+Shift+G step through matches.
- Loading pages show their number faintly.

**Out of scope:** an outline/bookmark sidebar, thumbnails, text selection,
links, two-page spreads, remembering a position after closing (the preview
keeps nothing); 0016 Open Question 12 keeps selection and links.

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| Viewer controls per type | 0009 §1.8 | Accepted | Amended in step 1: the PDF reader's controls |
| PDF rendering bounds | 0003 §6.4 | Accepted | Unchanged: rotation is a view transform; image widths stay within 4,096 |

## Decisions needed

None blocking. Delegated choices: controls in a floating bar at the
bottom of the pages (as common web PDF viewers do) rather than a crowded
top bar; on phones the bar keeps page navigation, fit and rotate (zoom is
the pinch); Fit page uses the first page's shape; rotation and fit mode
reset for each file like the zoom.

## Design

Page only (`crates/qv-ui/src/items.rs`, `crates/qv-ui/src/icons.rs`,
`crates/qv-ui-api/src/frame.rs` new icons `FitWidth`, `FitPage`, `Rotate`)
plus `player.js` and `app.css`. No backend, op or format change.

- Rust signals per file: `zoom` (index), `fit_page: bool`, `turn: u8`
  (0–3). The `.v-pdf` element carries `style:--z`, `style:--ar` (first
  page width/height, swapped for odd turns), `data-qv-turn`, class
  `fit-page`. Each page box gets `style:--k` (w/h) and a reactive
  `style:aspect-ratio`; the image, failure text and highlights sit in a
  `.v-sheet` that CSS turns (odd turns: sheet sized `100% × k` by
  `100% / k`, centred, rotated).
- `player.js`: sets `--vh` (view height) for Fit page; tracks the centre
  anchor (page, fraction, horizontal fraction) and restores it, or the
  pointer anchor after Ctrl+wheel, when the column resizes; a
  MutationObserver on `data-qv-turn` restores the anchor and re-requests
  sharper images; `pdfWidth` uses the box height for odd turns. Wires the
  page bar (`.v-pg-prev`, `.v-pg-next`, `.v-pg-in`) and updates it as the
  view scrolls; the field keeps its own keys (Enter goes, Escape restores).
  Ctrl+wheel accumulates deltas (one level per ~60 px or notch) and reuses
  the pinch path: `data-qv-pinch` plus a bubbling `change`.
- Keys in the viewer: Escape (full screen → Find → close), `+`/`-`/`0`,
  `r`, Ctrl+F (stops propagation), Ctrl+K (stopped), F3/Ctrl+G with Shift;
  zoom and rotate keys are ignored when a text field has focus.

**Secrets:** none new; the page bar holds page numbers only.

**Dependencies:** none.

## Steps

### Step 1 — Spec
- [x] 0009 §1.8: PDFs in the viewer list (pages, zoom with fit width/page,
  Ctrl+wheel and pinch, rotation, page navigation, Find). Changelog.

### Step 2 — Fixes
- [x] Escape order, focus return, click stops, Ctrl+F/K stop; bubbling
  pinch `change`; Ctrl+wheel zoom with pointer anchor; centre anchor.
- **Verify:** page Clippy (wasm32), `build.sh`, `node --check player.js`.

### Step 3 — Page bar, fit page, rotate
- [x] Icons, page bar markup and CSS (desktop and phone), JS wiring,
  fit page, rotation, Fit-page paging keys, loading page numbers.
- **Verify:** as step 2; static mock in headless Chromium **with the
  app's CSP** (plan 0087's lesson) for layout, rotation and the bar.

### Step 4 — Find polish
- [x] "Searching…", F3/Ctrl+G.
- **Verify:** as step 2.

### Step 5 — Docs and gates
- [x] CHANGELOG, plans index, `WEBKIT.md` only if an engine limit shows up.
- **Verify:** `sh scripts/check-spdx.sh`, `cargo fmt --check`, workspace
  Clippy; full workspace tests are left to CI (no Rust logic outside the
  page changed).

## Risks and stop conditions

- WebKitGTK may treat Ctrl+wheel or touchpad pinch as its own page zoom
  before the page sees it; if so, record it in `WEBKIT.md`, no workaround.
- A static mock cannot prove behaviour in the real window; the owner's
  build is the real check.

## Documentation

- [x] 0009 Changelog, `CHANGELOG.md`, `plans/README.md`.

## Revisions

- 2026-12-18 (implementation): Fit page is a toggle (pressed when on)
  rather than a Fit width / Fit page pair; it resets the zoom to Fit. A
  page jump puts the page 8 px below the top of the view, so a fitted page
  stays clear of the bar. The bar holds `Up`/`ChevronDown` for the page
  buttons; only `FitPage` and `Rotate` are new icons.

## Execution log

- 2026-12-18: plan written and approved under the standing delegation
  after the owner's feedback. Causes found: the viewer's Ctrl+F handler
  did not stop propagation, so the root handler opened the command bar;
  Escape on the pages (focus outside the find bar) closed the viewer while
  Find was open; pinch's `change` event did not bubble to Leptos's
  window-level delegated listener.
- 2026-12-18: Steps 1–5 done. Spec 0009 §1.8 lists the PDF reader
  controls (Changelog line). Page (`items.rs`): `fit_page` and `turn`
  signals reset per file; Escape closes Find before the viewer; Find's
  close paths stop the click and focus the pages; Ctrl+F/Ctrl+K stop at
  the viewer; zoom and rotate keys skip text fields; F3/Ctrl+G step
  matches; "Searching…" until the result arrives; the page bar with
  zoom, Fit page and Rotate; page boxes turn with a `.v-sheet` inside.
  `player.js`: centre and pointer anchors restored on column resize (width
  or height), Ctrl+wheel zoom, bubbling pinch `change`, page bar wiring,
  `--vh` for Fit page, render width from the box height when turned,
  Fit-page paging keys. `app.css`: bar, sheet rotation, Fit page, loading
  page numbers, phone rules. Icons `FitPage`, `Rotate` (qv-ui-api).
- 2026-12-18: Checks: page Clippy (wasm32, `-D warnings`) ok;
  `build.sh` ok (after rustfmt); `node --check player.js` ok;
  `cargo fmt --check` ok; `sh scripts/check-spdx.sh` ok; workspace
  `cargo clippy --all-targets --locked -- -D warnings` ok. Mock under the
  app's CSP in headless Chromium, driven in real time over the DevTools
  pipe (virtual time stalls frames, so observers never fire there):
  next page, typed page 7, end of document (last page, next disabled),
  Ctrl+wheel keeps the page point under the pointer (0.352 → 0.351 of
  page 3), a turned page's sheet fills its turned box (880 × 680), Fit
  page with a turned page fits above the bar; desktop and phone
  screenshots looked right. Not tested: the real window (WebKitGTK may
  take Ctrl+wheel or touchpad pinch for its own zoom; see Risks), focus
  and key paths through Leptos (no Rust test harness for the page).
- 2026-12-18: Owner report: while scrolling, some pages went blank (the
  loading number showing) and stayed blank. Cause in `player.js`: after a
  page image loaded, the box kept `data-qv-want`, so when the image was
  cleared from outside the loader (app.js clears viewer images when the
  form epoch changes or a node is reported removed), `showPage` took the
  page as still requested and never asked again; the page came back only
  after leaving the near range and returning, and pages that never left
  it stayed blank. Fix: the pending request carries its width (no
  `data-qv-want`), a finished or dropped request always leaves `pending`,
  and a MutationObserver on the column asks again for any page in `near`
  whose image lost its `src`. What cleared the images in the owner's
  window is not identified: neither the stress test nor the real-wheel run
  in WebKitGTK reproduced it without a clear from outside.
- 2026-12-18: Checks: `node --check player.js` ok. Mock under the app's
  CSP in WebKitGTK (Xvfb) with page loads delayed at random: clearing
  every page image as app.js does left pages 1–4 blank with the old loader
  (still blank after scrolling to the end and back) and reloaded them
  within 1.5 s with the new one; 60 rounds of random scrolling and
  Ctrl+wheel zoom (8 pages) left no page blank; real mouse-wheel
  scrolling at 50 % (xdotool) left no page blank.
