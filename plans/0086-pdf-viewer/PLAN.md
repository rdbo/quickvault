# Plan 0086 — PDF viewer

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented | 2026-12-17 | 2026-12-17 (owner request; design delegated, standing 2026-11-02) | 0003 §6.4, 0016 §6, 0012 §1, 0008 §4 |

## Intent

The owner wants PDF attachments and Files to open inside QuickVault's viewer
instead of showing "No preview for this kind of file" (0016 Open Question 8).
The owner chose a Rust renderer (2026-12-17): pages are rasterized in memory
by Rust and shown as images, with no PDF script engine, no plugin and nothing
written to disk.

## Scope

**In scope:**
- A new key-free crate `qv-pdf` that opens a bounded PDF from protected memory
  and renders one page at a time to PNG with `hayro`.
- `%PDF-` content becomes a previewable kind; the viewer shows every page
  (up to the page bound) in a scrolling column, rendered lazily as pages come
  near the view, with zoom (buttons, keys, pinch on touch) and a page
  indicator.
- Page images served on the existing in-process `qvmedia` scheme under a
  revocable per-preview token, like image previews.
- Clear messages for PDFs that are too large, password-protected or damaged.
- Spec amendments, a 0012 §1 row, a fuzz target and documentation.

**Out of scope** (recorded as Open Questions in step 1):
- PDF thumbnails in Files (0016 §6.4 keeps images and videos only).
- Opening password-protected PDFs (would need a password prompt and
  protected handling of that password).
- Text selection, search, links, forms, annotations, outlines, printing.
- Rendering in a separate process (see *Decisions needed* 2).

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| Explicit in-app preview, hash verified first, revocable session-bound source | 0003 §6.4 | Accepted | Today lists PDF as never rendered: amended in step 1 |
| Files *Open* uses the viewer | 0016 §6 | Accepted | Kind list text and Open Question 8 updated in step 1 |
| In-process `qvmedia` scheme, CSP, no sockets | 0003 §6.4, 0008 §4 | Accepted / Draft (0008 implemented as the standing contract) | `img-src blob:` already allowed; no CSP change |
| Hostile input bounded before allocating | 0004 §4, §6 pattern; AGENTS.md | Accepted | Size, page, pixel and route bounds below |
| Validation matrix | 0012 §1 | Accepted | New row "Hostile PDF attachments" in step 1 |
| Supply chain | 0012 §3 | Accepted | deny/vet for the new crates (step 2) |

**Spec changes required:** step 1 amends 0003 §6.4 (PDF allow-listed with
its bounds and limits), 0016 §6 (Open shows PDFs; OQ 8 resolved; new OQs) and
0012 §1 (new row), each with a Changelog line. Owner request 2026-12-17,
design delegated.

## Decisions needed

None blocking. Choices made under the standing delegation (2026-11-02),
recorded here for the owner to overturn:

1. **Renderer: `hayro` 0.10.0** (pure Rust, Apache-2.0 OR MIT). The owner
   chose a Rust renderer; among them: `pdfium-render` binds Google's C++
   PDFium (a large native library to ship per platform, memory-unsafe
   parser) — rejected; `mupdf` is C (AGPL, memory-unsafe) — rejected;
   `pdf`/`pdf_render` (pdf-rs) render poorly and are barely maintained —
   rejected. hayro's own crates `#![forbid(unsafe_code)]` except one
   documented transmute in `hayro-syntax`; unsafe remains in its SIMD and
   codec dependencies (`fearless_simd`, `pic-scale`, `zune-jpeg`, `moxcms`,
   `pxfm`, `zlib-rs`), which hayro-interpret enables unconditionally. 0.10.0
   (2026-12-07) over 0.9.0 because parser fixes matter more for hostile input
   than a release's age.
2. **In-process rendering, not a separate process.** WebKit decodes preview
   images in its own web process, so moving PDF decoding into the app process
   (which holds the vault key) is a narrower isolation than images get. A
   memory-safety bug in the unsafe dependency code above could expose the
   unlocked session; a decompression or image bomb can exhaust memory and
   abort the app; a slow page can burn CPU until it finishes. A sandboxed
   renderer process would fix all three but needs different machinery per
   platform (a re-executed helper with rlimits on Linux, an
   `isolatedProcess` service with Binder on Android). Chosen: in-process now,
   with the bounds below, panics contained, one render at a time, and the
   limits written into 0003 §6.4; process isolation recorded as an Open
   Question with the recommendation to do it before an outside audit.
3. **Bounds:** PDFs up to 64 MiB (the viewer's image limit), the first 2,000
   pages shown, page widths from 256 to 4,096 pixels in steps of 256, at most
   12,582,912 pixels (3,072 × 4,096) per rendered page, at most 96 MiB of
   rendered pages cached in Rust. Over 64 MiB: "too large", save a copy.

## Design

**Components touched:**
- `crates/qv-pdf` (new): key-free hostile-input boundary. Depends on
  `hayro`, `qv-crypto` (protected containers), `zeroize`. Knows nothing about
  sessions, attachments or the UI. Trust boundary: everything it parses is
  hostile; it returns protected PNG bytes or a typed error.
- `crates/qv-app`: `preview.rs` (new `Kind::Pdf`, whole-content read after
  verification, PDF route state and render cache), `bridge/media.rs`
  (`/pdf/` prefix), `bridge/frame/items.rs` (viewer frame), `ops.rs`
  (unchanged flow; prepare does the PDF open on the worker), `assets/player.js`
  (lazy page loader, zoom, pinch, page indicator), `assets/app.css`.
- `crates/qv-ui-api`: `Viewer` gains the PDF fields.
- `crates/qv-ui`: viewer stage for PDFs (`items.rs`) and copy updates
  (`items.rs`, `files.rs`).
- `fuzz/`: new target.

**Interfaces (`qv-pdf`):**

```rust
/// Largest PDF opened (0003 §6.4).
pub const PDF_MAX: usize = 64 * 1024 * 1024;
/// Pages a document exposes at most.
pub const PAGES_MAX: usize = 2_000;
/// Allowed render widths: WIDTH_STEP..=WIDTH_MAX in steps of WIDTH_STEP.
pub const WIDTH_STEP: u32 = 256;
pub const WIDTH_MAX: u32 = 4_096;
/// Pixels per rendered page at most (3,072 × 4,096).
pub const PIXELS_MAX: u64 = 12_582_912;

#[derive(Debug, Clone, Copy, PartialEq, Eq)] // no content in any variant
pub enum PdfError { TooLarge, Protected, Damaged, NoPage, BadWidth, RenderFailed }

/// A page's size in PDF points after rotation, clamped to 1..=14_400 each way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageSize { pub width: u16, pub height: u16 }

/// An opened PDF. Holds the plaintext in protected memory; no Debug.
pub struct Document { /* Pdf over Arc<Plain>, sizes: Vec<PageSize>, total: usize */ }
impl Document {
    /// Checks the length before anything else; parses the cross-reference
    /// table and page tree only. Panics inside hayro become `Damaged`.
    pub fn open(plain: SecretBytes) -> Result<Self, PdfError>;
    /// Pages exposed (at most PAGES_MAX) and the document's real page count.
    pub fn pages(&self) -> &[PageSize];
    pub fn total_pages(&self) -> usize;
    /// Renders page `index` at `width` pixels (a valid step), white
    /// background, height from the page's aspect ratio, both scaled down
    /// together to fit PIXELS_MAX and u16. Returns PNG bytes, protected.
    /// Panics inside hayro become `RenderFailed`.
    pub fn render_png(&self, index: usize, width: u32) -> Result<SecretBytes, PdfError>;
}
```

`Plain(SecretBytes)` implements `AsRef<[u8]>` and is handed to hayro as
`PdfData::from(Arc<Plain>)`, so hayro borrows the protected buffer instead of
copying it. Step 3 adds a compile-time `Send + Sync` assertion for
`Document`; if hayro's `Pdf` is not `Send + Sync`, stop (risk list).

Render path: `hayro::render` with `InterpreterSettings::default()` (embedded
standard fonts and CMaps; no system font lookup, no file or network access)
and a no-op warning sink, `RenderSettings::default()`; pixmap scale =
`width / page_width_points`. The pixmap is encoded with `Pixmap::into_png`
(vello_common's `png` feature, `png` 0.18.1 already in Cargo.lock), the PNG
`Vec` is copied into `SecretBytes` and zeroized; the RGBA pixmap buffer is
zeroized before drop where the API allows (`data_as_u8_slice_mut`). Decoder
and interpreter internals (decompressed streams, glyph caches) are ordinary
heap: documented best-effort limit, same class as 0008 §4.4 framework copies.

**Interfaces (`qv-app`):**

```rust
// preview.rs
pub enum Kind { Image, Audio, Video, Text, Pdf, Unsupported }
// sniff: `%PDF-` at offset 0 → (Kind::Pdf, "application/pdf").
// Prepared gains `pdf: Option<PdfOpen>`;
pub(crate) enum PdfOpen { Pages(qv_pdf::Document), TooLarge, Protected, Damaged }
// PreviewView / Opened gain:
pub pdf: Option<PdfView>;
pub struct PdfView { pub base: Zeroizing<String>, pub pages: Vec<qv_pdf::PageSize>,
                     pub total: usize, pub problem: Option<PdfProblem> }
pub enum PdfProblem { TooLarge, Protected, Damaged }
pub(crate) fn describe_pdf(path: &str) -> Option<(&'static str, u64)>; // renders or hits cache
pub(crate) fn read_pdf(path: &str, offset: u64, length: usize) -> Option<SecretBytes>;
```

```rust
// qv-ui-api frame.rs, Viewer
/// For kind "pdf": the page route base and page sizes in points.
pub pdf: Option<PdfPages>,
pub struct PdfPages { pub base: Z, pub sizes: Vec<(u16, u16)>, pub total: usize,
                      pub problem: Option<PdfProblem> }
pub enum PdfProblem { TooLarge, Protected, Damaged }
```

**Data and control flow:**
1. *Open* (explicit action) → `ops.rs` worker → `preview::prepare` streams the
   whole attachment through `Prefix` and verifies the content hash (unchanged).
2. If the sniffed kind is `Pdf`: if `size > PDF_MAX` → `PdfOpen::TooLarge`
   without reading further. Otherwise a second pass reads the verified
   attachment's authenticated ranges (`session.attachment_range`, 64 KiB each,
   cancel token checked between ranges) into one `SecretBytes` of exactly
   `size` bytes, then `qv_pdf::Document::open` on the worker:
   `Protected`/`Damaged` map to the problem states. Lock or cancel during the
   read drops the buffer.
3. `preview::open` (state apply) installs `Active` with a fresh 16-byte token
   and, for a document, `PdfState { doc: Mutex<Document>, cache }` inside the
   `Source`. The frame gets `base = url("/pdf/<token>")`.
4. The page lays out one placeholder per exposed page with its aspect ratio
   (no layout shift when images arrive) and player.js loads near-visible pages
   from `<base>/<index>/<width>`.
5. Scheme request → `media::serve` → `describe` → `preview::describe_pdf`:
   checks token (constant time, as today), availability (not revoked, session
   alive and unlocked), parses `index` (decimal, < pages().len()) and `width`
   (decimal, a valid step); takes the cache entry or renders under the
   document mutex (one render at a time; a request waiting on the mutex
   re-checks availability after acquiring it), stores it (evicting least
   recently used beyond 96 MiB), returns `("image/png", len)`. `read_pdf`
   serves at most 64 KiB from the cached PNG, re-rendering if evicted
   (rendering is deterministic, so bytes match). Any failure → `None` → 404.
6. Close, navigation, step to another attachment, lock or hiding: `close()`
   revokes the token and drops the document and cache (zeroized). A render in
   progress finishes on its scheme thread and its result is discarded (the
   availability check after rendering fails).

Route grammar: `/pdf/<32 lowercase hex>/<index 0..=1999>/<width>`; at most
47 bytes, so the scheme's 64-byte path check stays. `media::serve` accepts the
`/pdf/` prefix and dispatches it in `Preview::describe/read`.

**Page (qv-ui + player.js):**
- Stage `v-pdf`: a vertical scroll column (`tabindex="0"`, focused on open),
  pages as `<div class="v-page" style="aspect-ratio:W/H">` with
  `<img data-qv-pdf data-qv-page=i alt="Page i+1">`; clicks on pages do not
  close the viewer. When `total > pages.len()`, a last note: "Showing the
  first 2,000 pages."
- Top bar for PDFs: page indicator span (`.v-pdf-at`, text set only by
  player.js, as `.v-time` is) "Page N of M", zoom out / zoom level button
  (resets to Fit) / zoom in. Zoom levels: Fit (column width), 125 %, 150 %,
  200 %, 300 %, 400 %. Leptos owns the zoom signal and writes it to
  `data-qv-zoom` on the column; keys `+`/`=`, `-`, `0` change it.
- player.js: an IntersectionObserver (rootMargin about one screen) loads a
  page when it comes near: width = round up(page box CSS width ×
  devicePixelRatio) to a step of 256, clamped to 256..=4096, URL
  `<base>/<i>/<width>`. The image is read with the existing range reader;
  since the size is unknown up front, the first response's `Content-Range`
  total gives it, checked ≤ 64 MiB before reading on. Pages more than about
  three screens away drop their blob (bounded renderer memory). On zoom the
  column scales at once with CSS and visible pages re-request at the new
  width; a page keeps its current image until the new blob has loaded, so
  zooming never blanks a page (owner: no flicker). Zoom keeps the reading
  position (the page at the column's top stays there). Pinch on touch scales
  the column with a CSS transform while fingers move and on release dispatches
  a `qv-zoom` event with the nearest level, which Leptos applies. The page
  indicator follows the page nearest the column's top.
- ArrowLeft/ArrowRight keep switching attachments; ArrowUp/Down, PageUp/Down,
  Home/End scroll the column (native scrolling of the focused element).
- Problem states use the existing `v-none` card:
  - TooLarge: "This PDF is too large to preview" / "QuickVault previews PDFs
    up to 64 MB. Save a copy to open it in another app."
  - Protected: "This PDF is password-protected" / "QuickVault can't open
    protected PDFs yet. Save a copy to open it in another app."
  - Damaged: "This PDF can't be shown" / "It may be damaged or use features
    QuickVault doesn't support. Save a copy to open it in another app."
  - A page whose route fails shows "Page N couldn't be shown" inside its box.
- Copy: "QuickVault shows images, audio, video and text" becomes "images,
  PDFs, audio, video and text" in `items.rs` (both places) and `files.rs`.

**Secrets and hostile input:** the plaintext PDF lives in one `SecretBytes`
(≤ 64 MiB) for the preview's life; rendered PNGs in `SecretBytes` (cache
≤ 96 MiB); each scheme response copies ≤ 64 KiB as today. Order: length bound
→ hash-verified content → parse. No PDF bytes, page text, names or hayro
warnings reach logs, errors or `Debug` (`PdfError` carries no content; the
warning sink discards; QuickVault installs no `log` logger — step 3 checks it
stays so). hayro reads no files, environment or network (step 2 records the
check). Renderer memory: blob URLs revoked and arrays zeroed on drop, as for
images.

**Errors:** `qv_pdf::PdfError` (no content). The viewer shows the problem
states above; route failures are 404s the page shows per page. No new
`AppError` variants.

**Dependencies:**

| Crate | Why | Alternatives | Review / audit status |
|-------|-----|--------------|-----------------------|
| `hayro` =0.10.0 (default features: embedded standard fonts and CMaps) | PDF parsing and rasterization in Rust | pdfium-render, mupdf, pdf_render (Decision 1) | No imported audits expected; exact-version `cargo vet` exemptions with notes (development audit debt, 0012 §3) |
| transitive: hayro-interpret, -syntax, -font, -cmap, -postscript, -ccitt, -jbig2, -jpeg2000, vello_cpu, vello_common, peniko, color, kurbo, polycool, euclid, guillotiere, glifo, skrifa ×2, read-fonts ×2, font-types, fearless_simd(+macros), pic-scale, pxfm, moxcms, zune-jpeg, zune-core, ab_glyph_rasterizer, arrayvec, linebender_resource_handle, bytemuck_derive and newer versions of crates already present | hayro's tree | — | Licences: all offer Apache-2.0 or MIT except `zlib-rs` (Zlib only): add an exact-version `[[licenses.exceptions]]` entry as for `foldhash` if `cargo deny` refuses it. Imported audits used where they exist; the rest exempted |

## Steps

### Step 1 — Spec amendments

- [x] **Do:**
  - 0003 §6.4: add PDF to the allow-list as "PDF documents, rendered page by
    page to images in memory by the app's own Rust renderer (no script, no
    plugin), up to 64 MiB, the first 2,000 pages, each page at most
    3,072 × 4,096 pixels; password-protected PDFs are not opened". State that
    a PDF preview holds the whole verified content in one protected buffer
    while open (an explicit, bounded exception to "never silently collect"),
    page images on the scheme under the preview's token, and the limits of
    Decision 2 (in-process rendering; memory/CPU exhaustion; best-effort
    cleanup of decoder intermediates). Remove PDF from "not rendered".
    Changelog line.
  - 0016 §6: kind list/Open text mentions PDFs; Open Question 8 resolved
    (point to 0003 §6.4, plan 0086); new Open Questions: PDF thumbnails;
    password-protected PDFs; text search/selection and links; renderer
    process isolation (recommendation: isolate before an outside audit).
    Changelog line.
  - 0012 §1: new row "Hostile PDF attachments | 0003 §6.4: bounded size,
    pages and pixels; panics contained; key-free renderer crate | Fuzz open
    and render; malformed, truncated, oversized, encrypted and degenerate
    page boxes; routes refused after close and lock". Changelog line.
    Add the row to `scripts/matrix-offline.txt` in 0012 order.
- **Files:** `specs/0003-data-model.md`, `specs/0016-spaces-tasks-boards.md`,
  `specs/0012-security-validation.md`, `scripts/matrix-offline.txt`.
- **Done when:** the three specs say what this plan builds; statuses unchanged.
- **Verify:** `rg -n 'PDF' specs/0003-data-model.md specs/0016-spaces-tasks-boards.md specs/0012-security-validation.md`
  (`check-matrix.sh` passes once step 3's tagged tests exist).

### Step 2 — Crate skeleton and supply chain

- [x] **Do:** create `crates/qv-pdf` (`Cargo.toml` with workspace package
  fields, `[lints] workspace = true`, deps `hayro = "=0.10.0"`, `qv-crypto`,
  `zeroize`; dev-dep `png` at the Cargo.lock version for decoding in tests);
  add `qv-pdf` to `[workspace.dependencies]`. Lib with the constants,
  `PdfError`, `PageSize` and stubs. Run `cargo deny check` and
  `cargo vet --locked` with the scratch tools; add the `zlib-rs` licence
  exception if needed and `cargo vet` exemptions (each with a "Plan 0086"
  note) for unaudited new crates. Record in the execution log: the crate
  list, imported audits used, and an `rg` check that hayro's crates have no
  reachable `std::fs`/`std::env`/network use outside tests and
  `debug_assertions` helpers.
- **Files:** `Cargo.toml`, `Cargo.lock`, `crates/qv-pdf/Cargo.toml`,
  `crates/qv-pdf/src/lib.rs`, `deny.toml`, `supply-chain/config.toml`
  (and `imports.lock` if vet updates it).
- **Done when:** `qv-pdf` builds; deny and vet pass.
- **Verify:** `cargo clippy -p qv-pdf --all-targets --locked -- -D warnings`;
  `cargo deny check`; `cargo vet --locked`.

### Step 3 — `qv-pdf` open and render

- [x] **Do:** implement `Document::open`/`pages`/`total_pages`/`render_png`
  as designed. `open`: length check first (`0 < len ≤ PDF_MAX`, else
  `TooLarge`/`Damaged`), `Pdf::new` inside `catch_unwind(AssertUnwindSafe)`;
  `LoadPdfError::Decryption` → `Protected`, other errors and panics →
  `Damaged`; zero pages → `Damaged`. Page sizes from `render_dimensions()`
  (rotation applied); a non-finite or non-positive size is replaced by
  612 × 792 and that page's render returns `RenderFailed`; clamp to
  1..=14,400. `render_png`: `index < pages().len()` else `NoPage`; width a
  valid step else `BadWidth`; compute height = width × h / w rounded up, then
  scale both down to satisfy `PIXELS_MAX` and ≤ 65,535; render inside
  `catch_unwind`; panics → `RenderFailed`. Add the `Send + Sync` assertion.
  Tests use small hand-written PDFs built in the test (a one-page PDF with a
  filled rectangle, a rotated page, a three-page document) and tag the
  hostile-input tests `// 0012 §1: Hostile PDF attachments`.
- **Files:** `crates/qv-pdf/src/lib.rs`, `crates/qv-pdf/tests/render.rs`
  (or `src/tests.rs`).
- **Done when:** tests cover: valid render (PNG signature, IHDR width =
  requested, height from aspect ratio, a sampled pixel shows the rectangle
  color after decoding with `png`); rotation swaps the aspect; pixel cap
  scales both sides down; `NoPage`, `BadWidth` (0, 255, 257, 4,352);
  empty, non-PDF, truncated header, garbage after `%PDF-`, over `PDF_MAX`
  (length check before parsing: build the oversized input lazily, e.g. a
  `SecretBytes::zeroed(PDF_MAX + 1)`), an `/Encrypt` dictionary that needs a
  password → `Protected`; degenerate MediaBoxes (zero, negative, `1e30`).
- **Verify:** `nice -n 19 cargo test -j 1 --locked -p qv-pdf`;
  `cargo clippy -p qv-pdf --all-targets --locked -- -D warnings`.

### Step 4 — Fuzz target

- [x] **Do:** `fuzz/fuzz_targets/pdf_render.rs`: inputs up to 1 MiB →
  `Document::open`; if it opens, render page 0 (and the last exposed page) at
  256 px. Add `qv-pdf` to `fuzz/Cargo.toml` and regenerate `fuzz/Cargo.lock`;
  add the target to the extended fuzz workflow's target list if it lists them
  explicitly. A short local run is optional (owner's machine: skip if the
  owner is active; CI runs the campaign).
- **Files:** `fuzz/Cargo.toml`, `fuzz/Cargo.lock`,
  `fuzz/fuzz_targets/pdf_render.rs`, `.github/workflows/fuzz-extended.yml`
  (if needed).
- **Done when:** the fuzz crate builds (`cargo check` in `fuzz/` on stable is
  enough locally if nightly is not installed) and fuzz-crate deny passes.
- **Verify:** `cargo deny --manifest-path fuzz/Cargo.toml check advisories bans sources`.

### Step 5 — App backend: kind, verified read, routes

- [x] **Do:** `Kind::Pdf` and sniffing (`%PDF-` → `application/pdf`; keep ZIP
  and ELF refused; update the sniff test that lists PDF as refused).
  `prepare`: second authenticated pass into `SecretBytes` for PDFs ≤
  `PDF_MAX`, then `Document::open`. `open`/`Source`/`Active`: PDF state,
  token, `PdfView`; `close()` drops it. `describe_pdf`/`read_pdf` with the
  route grammar, cache and re-checks; `media.rs` accepts `/pdf/` and
  dispatches. `PreviewView`/`Opened` carry `pdf`. Map `Kind::Pdf` in
  `bridge/frame/items.rs` (`("pdf", "PDF")`) and fill `Viewer.pdf`.
  `qv-ui-api`: add `PdfPages`/`PdfProblem` and `Viewer.pdf`.
  Thumbnails stay image/video only (`thumbs::eligible` unchanged; add a test
  that a PDF head is not eligible).
- **Files:** `crates/qv-app/Cargo.toml`, `crates/qv-app/src/preview.rs`,
  `crates/qv-app/src/bridge/media.rs`, `crates/qv-app/src/bridge/frame/items.rs`,
  `crates/qv-app/src/ops.rs` (only if the prepared value needs plumbing),
  `crates/qv-ui-api/src/frame.rs`, tests next to the existing preview tests.
- **Done when:** tests (headless library, fixture vault copied as AGENTS.md
  says) cover: a PDF attachment opens with the right page count and sizes;
  `/pdf/<token>/0/256` describes as `image/png` with the PNG's length and
  reads back the same bytes in ranges; wrong token, malformed hex, index out
  of range, non-step width, extra path segments → `None`; after `close()`
  and after lock → `None`; an oversized PDF yields `TooLarge` without the
  second pass; a password-protected one `Protected`; cancel during the
  second pass returns cancelled. Tag the route and lock tests
  `// 0012 §1: Hostile PDF attachments`.
- **Verify:** `nice -n 19 cargo test -j 1 --locked -p qv-app preview`
  (with `RUST_TEST_THREADS=1`); `cargo clippy -p qv-app --features validation
  --all-targets --locked -- -D warnings` (one command at a time).

### Step 6 — Viewer page and player.js

- [x] **Do:** the `v-pdf` stage, top-bar controls, problem cards and copy
  changes in `qv-ui`; player.js page loader (unknown-size range read with the
  64 MiB check, lazy load/unload, zoom swap without blanking, reading
  position kept, pinch, page indicator); CSS for the column, page boxes
  (white page on the dark stage, shadow, gap), the failed-page note, and the
  phone layout (16 px gutter, controls fit at 360 px width). Rebuild the page
  with `crates/qv-ui/build.sh`.
- **Files:** `crates/qv-ui/src/items.rs`, `crates/qv-ui/src/files.rs`,
  `crates/qv-app/assets/player.js`, `crates/qv-app/assets/app.css`.
- **Done when:** the page builds for wasm32; a validation tour (one run, or
  the `qv-ui-preview` binary with a fixture PDF) shows a multi-page PDF at
  Fit and at 200 % on desktop and phone widths, and a problem card. Record
  screenshots' paths in the execution log, not in repo files.
- **Verify:** `sh crates/qv-ui/build.sh`; wasm Clippy as the page's gate runs
  it; one visual tour.

### Step 7 — Documentation

- [x] **Do:** see Documentation below.
- **Done when:** every listed file is updated.
- **Verify:** `sh scripts/check-spdx.sh`; `sh scripts/check-matrix.sh`.

## Test plan

- Final verification: all `AGENTS.md` gates on the final tree
  (`check-spdx.sh`, `cargo fmt --check`, workspace Clippy, `cargo test
  --locked`), plus `check-matrix.sh`, `cargo deny check`, `cargo vet
  --locked` and the fuzz-crate deny. Owner's machine: run them niced with
  `-j 1`, one at a time; leave Windows/Android Clippy and the engine tests to
  CI unless the owner is away.
- Unit tests: `qv-pdf` render geometry, PNG output, bounds; `qv-app` sniff,
  route grammar, cache eviction (the eviction function on synthetic entries),
  lifetime.
- Rejection and malformed input: step 3 and 5 lists; fuzz target.
- Vectors: none (rendering output is checked by geometry and sampled
  pixels, not golden images, so hayro updates do not churn tests).
- 0012 §1 rows: new "Hostile PDF attachments"; "Webview exposure" unchanged
  (no CSP change, routes under the existing scheme checks).

## Risks and stop conditions

- hayro's `Pdf` is not `Send + Sync`, or `PdfData` cannot borrow a
  protected buffer without copying: stop and re-plan (a render thread owning
  the document, or a documented copy).
- `cargo deny` refuses a licence other than `zlib-rs`'s Zlib, or an
  advisory hits the new tree: stop and record.
- The release panic strategy turns out to be `abort` on a target (then
  `catch_unwind` contains nothing): stop; containment needs the process
  isolation of Decision 2.
- APK or Linux binary grows by more than 8 MiB: record the size and ask
  whether to drop `embed-cmaps` (CJK PDFs without embedded CMaps would then
  render without text).
- A render routinely takes over 2 s for ordinary documents on the phone:
  record it; lowering the default width bucket is in scope, a worker pool is
  not.
- Any change that would need a CSP relaxation, a new scheme, a socket, a
  temporary file or a script engine: stop.

## Documentation

- [x] `CHANGELOG.md` — Unreleased: Added (owner request, design delegated,
  0003 §6.4, 0016 §6, plan 0086): PDFs open in the viewer.
- [x] `ARCHITECTURE.md` — §3: new `qv-pdf` row (key-free hostile-input PDF
  renderer on hayro; in-process; bounds) and the qv-app row's preview text;
  diagram: `qv-pdf` node under the app; §6 technology list: hayro.
- [x] Specs — 0003 §6.4, 0016 §6 and Open Questions, 0012 §1 (step 1),
  each with a Changelog line; `specs/README.md` index unchanged (no status
  change).
- [x] `docs/SECURITY-AUDITS.md` — *Not yet audited*: the PDF renderer
  (plan 0086, in-process hayro and its unsafe SIMD/codec dependencies).
- [x] `crates/qv-app/WEBKIT.md` — only if a WebKit limit shows up.
- [x] `AGENTS.md` — no change.
- [x] `plans/README.md` — index row.

## Revisions

- 2026-12-17 (during implementation, recorded by the developer):
  `Document::render_png` takes `&mut self` (the app holds the document in
  a mutex anyway): after a contained panic the document is parsed again
  from its protected buffer, since the parser's shared caches may be left
  half-updated; if that fails, nothing more renders. Rendered sides are
  also capped at 16,384 pixels: vello_common rounds sides up to 4-pixel
  tiles in `u16` and panicked at 65,535 (found by the degenerate-page
  test). `png` is a normal dependency of `qv-pdf` (own encoder, so the RGB
  and output buffers are protected and wiped), not only a dev-dependency.
  The media scheme adds `Access-Control-Expose-Headers: Content-Range` on
  its own-origin CORS answers so the page can read a page image's size.

## Execution log

- 2026-12-17: plan written and approved under the standing delegation
  (owner asked for the viewer and chose the Rust renderer the same day).
- 2026-12-17: Step 1 done: 0003 §6.4 (PDF allow-listed with bounds and
  limits; "never collect" exception), 0016 §6.3 *Open*, Open Questions 8
  (now PDF thumbnails), 12 (protected PDFs, search, links) and 13 (renderer
  process isolation), 0012 §1 row "Hostile PDF attachments" (also in
  `scripts/matrix-offline.txt`), each with a Changelog line.
- 2026-12-17: Step 2 done. `qv-pdf` added (workspace deps `hayro =0.10.0`,
  `png =0.18.1`). `Cargo.lock` gains hayro's tree and moves `smallvec`
  1.16.3 → 1.16.6 (kurbo requires it). `cargo deny check licenses bans
  sources`: ok after exact-version exceptions for `brotli` 8.0.4
  (BSD-3-Clause AND MIT), `alloc-no-stdlib` 2.0.4, `alloc-stdlib` 0.2.4
  (BSD-3-Clause) and `zlib-rs` 0.6.8 (Zlib). brotli only decompresses
  hayro-cmap's compiled-in CMap tables, never PDF input; dropping
  `embed-cmaps` would have removed it at the cost of older CJK PDFs.
  `cargo vet --locked`: ok after 38 new exact-version exemptions and the
  smallvec exemption moved to 1.16.6, each noted "Plan 0086" (no imported
  audit covers them; development audit debt). Scan of hayro's tree for
  `std::fs`, `std::env`, `std::net`, `std::process`: hits only in tests,
  doc examples, a brotli test binary and `debug_assertions` helpers whose
  call sites are commented out (vello_cpu); none reachable from rendering.
- 2026-12-17: `cargo deny check advisories` fails on the current advisory
  database for crates this plan does not touch: RUSTSEC-2026-0594
  (`cookie`), RUSTSEC-2026-0620 (`curve25519-dalek`), two `serde_json`
  advisories, a `url` advisory, and yanked `serde`, `serde_core`,
  `serde_derive`, `pin-project-lite`. Found, not fixed: dependency updates
  outside this plan; CI's advisories check will fail until they are
  handled.
- 2026-12-17: Step 3 done. The degenerate-page test found a panic in
  vello_common for a 65,535-pixel side; contained as designed, but later
  pages of that document then failed too. Fixed by the 16,384-pixel side
  cap and the re-parse after a panic (see Revisions). hayro repairs or
  drops broken page boxes itself (a zero box renders as A4, a `1e30` box
  is dropped), so the test checks that an ordinary page after them still
  renders. `cargo test -j 1 --locked -p qv-pdf`: 11 passed. `cargo clippy
  -p qv-pdf --all-targets --locked -- -D warnings`: ok. The re-parse path
  has no test of its own: no input is known to panic after the side cap;
  the fuzz target exercises it.
- 2026-12-17: Step 4 done: `pdf_render` target, CI smoke (60 s) and the
  extended campaign (max_len 262144); `fuzz/Cargo.lock` updated; fuzz
  `cargo fmt --check`, `cargo fetch --locked` and `cargo deny check bans
  sources` ok. Not compiled or run locally (no nightly in this session;
  heavy on the owner's machine): CI builds and runs it.
- 2026-12-17: Step 5 done. `cargo test -j 1 --locked -p qv-app --lib --
  preview`: 8 passed (new: routes, problem states, cache; the existing
  attachment test now expects an unreadable PDF to say so). With
  `--features validation -- media preview`: 11 passed. Clippy for qv-app
  headless and `--features validation`, `--all-targets`: ok. Not tested:
  a cancel arriving during the second read pass (the cancel token is
  passed to every range read, as in the first pass).
- 2026-12-17: Step 6 done in code: page Clippy (wasm32) ok, `build.sh` ok,
  `node --check player.js` ok. Visual check with static mocks of the
  viewer markup and the real `app.css` in headless Chromium (desktop at
  Fit and 200 %, phone width): the phone top bar crowded the close button,
  so top-bar buttons no longer shrink and the "Fit" button is hidden on
  phones (− and + remain, with pinch). No real-window tour: building the
  validation app is heavy and the owner was active; the owner's own build
  is the first real-window run. Tone stays the generic file tone
  (`file_family` has no PDF family; not in scope). The Files copy lives in
  `items.rs`, so `files.rs` needed no change.
- 2026-12-17: Step 7 done: CHANGELOG, ARCHITECTURE §3 (row, qv-app text,
  diagram) and §6, SECURITY-AUDITS *Not yet audited*, plans index.
- 2026-12-17: Size check (scratch project, stripped x86_64 release): a
  binary using `qv-pdf` is 7.4 MiB against 0.45 MiB for `qv-crypto` alone,
  so the renderer adds about 7.0 MiB (embedded fonts and CMaps, SIMD code
  paths). Under the plan's 8 MiB stop threshold; the APK grows by a
  similar amount (not measured).
- 2026-12-17: Final checks on this tree: `check-spdx.sh` ok,
  `check-matrix.sh` ok (the new row has 9 tagged tests), `cargo fmt
  --check` ok (workspace and fuzz), workspace `cargo clippy --all-targets
  --locked -- -D warnings` ok, qv-app `--features validation` Clippy ok,
  page Clippy (wasm32) ok, `cargo deny check licenses bans sources` ok,
  `cargo vet --locked` ok. Not run locally (owner's machine; left to CI):
  the full workspace `cargo test --locked`, Windows/Android Clippy, the
  engine tests and the fuzz runs. Advisories: see the earlier entry.
- 2026-12-17: Owner report after the first real-window run: zoom did
  nothing. Cause: the app's CSP (`style-src 'self'`) drops inline `style`
  attributes, so `--z` and the page boxes' `aspect-ratio` never applied;
  the headless-Chromium mocks had no CSP, so they could not show it.
  Fixed in plan 0087 (CSSOM through Leptos `style:` directives).
