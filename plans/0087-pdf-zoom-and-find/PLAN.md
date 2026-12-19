# Plan 0087 — PDF viewer: zoom fix and Find

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented | 2026-12-17 | 2026-12-17 (owner request; design delegated, standing 2026-11-02) | 0003 §6.4, 0016 §6 |

## Intent

Owner feedback on plan 0086 (2026-12-17): zoom in does nothing, zoom out
stops at 100 %, and the viewer should find words in a PDF.

## Scope

**In scope:**
- Zoom fix: the app's CSP (`style-src 'self'`) drops inline `style`
  attributes, so the zoom variable `--z` and each page box's `aspect-ratio`
  never applied (the static mock had no CSP). Set both through the CSSOM
  (Leptos `style:` directives), which the CSP allows.
- Zoom levels below Fit: 50 % and 75 % (owner request).
- Find in a PDF: a find bar (search button, Ctrl+F), case-insensitive
  matches across every shown page, highlighted on the pages, "N of M",
  next/previous (Enter, Shift+Enter, buttons), scrolling to the current
  match. Works on OCR text layers (invisible text) too.

**Out of scope:** password-protected PDFs, links, text selection and copy
(0016 Open Question 12 keeps them); diacritic-insensitive or
whole-word matching.

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| PDF preview | 0003 §6.4 | Accepted | Amended in step 1: text extraction for Find, its bounds and where text lives |
| Open Question 12 | 0016 | Accepted (OQ) | Search resolved; protected PDFs, links, selection stay open |

## Decisions needed

None blocking. Delegated choices: matching ignores case (Unicode lower
case) and treats any run of white space as one space, including the gaps
the extractor infers between words and lines; at most 1,000 matches per
search ("1,000+"); queries up to 256 characters; text of at most 100,000
characters per page; extracted text cached in protected memory up to
64 MiB per open PDF.

## Design

**qv-pdf** (key-free, hostile input):

```rust
pub const TEXT_MAX: usize = 100_000;   // characters kept per page
pub const QUERY_MAX: usize = 256;      // query characters
/// A folded search query.
pub struct Query(/* Zeroizing<Vec<char>> */);
impl Query { pub fn new(text: &str) -> Option<Self>; } // None when empty or too long
/// A page's text: folded characters, each with its box in page points
/// (rotated page, origin top left); inferred separators have no box.
pub struct PageText { /* Zeroizing<Vec<char>>, Zeroizing<Vec<[f32; 4]>> */ }
impl PageText {
    pub fn bytes(&self) -> usize;
    /// Up to `limit` non-overlapping matches, each as boxes merged per line.
    pub fn find(&self, query: &Query, limit: usize) -> Vec<Vec<[f32; 4]>>;
}
impl Document { pub fn page_text(&mut self, index: usize) -> Result<PageText, PdfError>; }
```

Extraction runs hayro's interpreter with a device that ignores paths and
images and records glyph runs (all draw modes, so invisible OCR text
counts): each glyph's Unicode (`as_unicode`) and its box, the glyph's
advance by the font's −200..800 em band, mapped by `props.transform ×
glyph.transform()` from the page's `initial_transform(true)`. A baseline
jump of more than half an em adds a line break, a horizontal gap of more
than a quarter em a space. Panics are contained and handled as in
`render_png` (re-parse).

**qv-app:** `WsField::PdfQuery` (QUERY_MAX bytes) and
`WsAction::PdfFind` (sent when typing pauses, like the password rating).
The op reads the query, then on the worker searches page by page, taking
the document lock per page only (renders interleave) and checking the
cancel token and the preview's availability between pages. Page text is
cached in the preview's PDF state (`Arc<PageText>`, 64 MiB budget, least
recently used out); everything drops with the preview. The result
(page index and boxes per match, capped flag, a serial) goes into
`PreviewView.pdf.find` only if the same preview is still open; an empty
query clears it. Opening another preview clears the query input.

**Frame/page:** `PdfPages.find: Option<PdfFind { serial, hits:
Vec<PdfHit { page, rects }>, capped }>`. The page keeps find results out
of the memo that builds the pages (a new result must not rebuild the page
boxes and reload their images); highlights are an SVG per page
(`viewBox` in page points, `rect` attributes, no inline style). The
current match (page signal, reset when the serial changes) is scrolled to
the middle of the view.

**Secrets:** extracted text and the query live in `Zeroizing` containers
in Rust; only match boxes and counts reach the renderer. The query input
follows 0008 §1.1/§4.4 like other workspace inputs.

**Dependencies:** none new.

## Steps

### Step 1 — Specs
- [x] 0003 §6.4: Find (extraction bounds, cache, what reaches the
  renderer); 0016 OQ 12 narrowed. Changelog lines.

### Step 2 — Zoom fix and levels
- [x] `style:--z` and `style:aspect-ratio` via CSSOM; levels
  `[0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4]`, Fit = index 2, in `items.rs` and
  `player.js`.
- **Verify:** page Clippy (wasm32), `build.sh`.

### Step 3 — qv-pdf text and search
- [x] `PageText`, `Query`, `page_text`; tests: words found with boxes on
  the right part of the page, case folding, matches across an inferred
  space and line break, rotated page boxes, invisible text, limits
  (query length, match limit), empty pages.
- **Verify:** `cargo test -j 1 --locked -p qv-pdf`; Clippy.

### Step 4 — App op, cache, frame
- [x] `PdfQuery`, `PdfFind`, cache, result plumbing, frame types; tests:
  a search returns the right pages and boxes, a stale result after close is
  dropped, an empty query clears.
- **Verify:** `cargo test -j 1 --locked -p qv-app --lib -- preview`;
  Clippy headless and `--features validation`.

### Step 5 — Find bar and highlights
- [x] Search button, Ctrl+F, find bar with count and next/previous,
  SVG highlights, scroll to the current match, phone layout.
- **Verify:** page Clippy, `build.sh`, `node --check player.js`.

### Step 6 — Docs
- [x] CHANGELOG, plan logs (0086 for the zoom bug), plans index.

## Risks and stop conditions

- hayro's glyph transform for Type 3 fonts uses the font matrix, not
  1000 units per em: boxes may be off for Type 3 text; record, don't block.
- If extraction of ordinary pages takes more than about 50 ms each on the
  desktop, record it (searching 2,000 pages would then take long).

## Documentation

- [x] `CHANGELOG.md`, 0003 §6.4 and 0016 changelogs, `plans/README.md`.
- [x] `ARCHITECTURE.md` — qv-pdf row mentions text extraction.

## Revisions

- 2026-12-17 (implementation): searches run on a thread of their own
  rather than the workspace's single operation worker, which refuses a
  second operation as Busy while one runs (search as you type would hit
  it). The thread applies its result under the state lock and wakes the
  UI, as the paged list loader does; a generation counter stops an older
  search at its next page, and closing or locking the preview stops it
  too. Box merging works in both directions, so a word on a turned page
  gets one box.

## Execution log

- 2026-12-17: plan written and approved under the standing delegation
  after the owner's feedback.
- 2026-12-17: Steps 1–6 done. Specs: 0003 §6.4 (Find and its bounds),
  0016 OQ 12 narrowed, Changelog lines. Zoom: `style:--z` and
  `style:aspect-ratio` (CSSOM), levels 50 %–400 % with Fit at 100 %, in
  `items.rs` and `player.js`. `qv-pdf`: `text.rs` (`Query`, `PageText`,
  extraction through hayro's interpreter with a text-only device, all
  draw modes so invisible OCR text counts), `Document::page_text`; panic
  handling shared with `render_png` (`guarded`). App: `WsField::PdfQuery`,
  `WsAction::PdfFind` (sent when typing pauses), `preview::find` with a
  64 MiB page-text cache, `PdfFind` in the frame. Page: search button,
  Ctrl+F, find bar (count, ↑/↓, Enter/Shift+Enter, Escape closes the bar
  only), SVG highlights per page, the current match scrolled to the
  middle; find results kept out of the memo that builds the pages so a
  result never rebuilds page boxes or reloads their images.
- 2026-12-17: Checks: `cargo test -j 1 --locked -p qv-pdf`: 5 unit + 14
  integration passed (new: words with boxes, case, across lines,
  invisible text, rotated page, empty page, query bounds, merge in both
  directions, text bound). `cargo test -p qv-app --lib -- preview`: 9
  passed (new: matches by page, cache reuse, the 1,000 cap, empty and
  long queries, superseded search, closed preview). Clippy: qv-pdf,
  qv-app headless and `--features validation`, qv-ui wasm32: ok.
  `build.sh` ok, `node --check player.js` ok. Static mocks of the find
  bar and highlights (desktop and phone) in headless Chromium looked
  right; the zoom bug shows such mocks cannot stand in for the real
  window, so the owner's build is the real check. Not tested: the op
  thread end to end (needs a running controller loop), Type 3 font boxes
  (approximate, see Risks).
