# Plan 0089 — Open archives as folders

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented | 2026-12-19 | 2026-12-19 (owner request "go ahead … execute"; design delegated, standing 2026-11-02) | 0003 §6.4, 0016 §6.3, 0009 §1.8, 0012 §1 |

## Intent

The owner wants archives stored in the vault to open like folders
(2026-12-19): browse a ZIP or TAR-family archive inside the viewer, open
one of its files in the viewer, save one file, or add the whole archive's
contents to Files as a folder. Today an archive shows "No preview" and the
only way in is to save the whole archive to disk, decrypted. RAR is
excluded by owner decision (2026-12-19: never supported).

## Scope

**In scope:**
- A new key-free crate `qv-archive`: bounded readers for ZIP (stored and
  deflate entries, ZIP64) and TAR (ustar, GNU and PAX), plain or inside a
  gzip, xz, bzip2 or zstd stream; a single compressed file (gzip, xz,
  bzip2 or zstd stream that is not a TAR) shows as a one-file archive.
- Archives as a previewable kind: the viewer lists one archive folder at a
  time (folders first, then files), with a path inside the archive whose
  parts lead back.
- Opening an archive file in the viewer: it is decompressed into protected
  memory (at most 64 MiB) and shown as images, audio, video, text and PDFs
  are today; ←/→ step between the files of that archive folder; Back (and
  Escape) returns to the listing.
- *Save a copy* of one archive file.
- *Add to Files*: the archive's folders and files become a new folder in
  Files.
- Spec amendments, a 0012 §1 row, a fuzz target, documentation.

**Out of scope:**
- RAR (owner decision 2026-12-19: never).
- 7z (next plan, owner-approved order), creating or exporting archives,
  password-protected ZIP entries (listed with a lock, not opened), split or
  multi-disk archives, ZIP methods other than stored and deflate (listed,
  not opened), archives inside archives (listed as files; Save a copy or
  Add to Files, then open), archive thumbnails.
- ZIP-based documents (Word/Excel/PowerPoint `.docx`-style files,
  OpenDocument, EPUB) keep "No preview": they are documents, not folders.
- Renderer process isolation (0016 Open Question 13 covers it for PDFs and
  is widened to archives).

## Spec basis

| Behaviour | Spec | Spec status | Notes |
|-----------|------|-------------|-------|
| Explicit preview, hash first, revocable session-bound source, allow-list by content | 0003 §6.4 | Accepted | Amended in step 1: archives, their bounds, the in-memory file exception |
| Files *Open* and *Add* | 0016 §6.3 | Accepted | Amended in step 1: archives open as folders; *Add to Files* |
| Viewer per type | 0009 §1.8 | Accepted | Amended in step 1: archives in the viewer list |
| Entry and attachment bounds | 0004 §4.1, 0003 §6.3 | Accepted | 2 GiB per attachment; 50,000 records; 8 GiB ciphertext: Add to Files stops at a core error and reports it |
| Hostile input bounded before allocating | 0004 §4 pattern; AGENTS.md | Accepted | Bounds below |
| Secret handling | 0008 §1.1/§4.4 | Implemented contract | Names and contents are vault content; decompressor internals are best-effort heap |
| Validation matrix | 0012 §1 | Accepted | New row "Hostile archive attachments" (step 1) |
| Supply chain | 0012 §3 | Accepted | deny/vet for the new crates (step 2) |

**Spec changes required:** step 1 amends 0003 §6.4, 0016 §6.3 and Open
Questions, 0009 §1.8 and 0012 §1, each with a Changelog line.

## Decisions needed

None blocking. Choices under the standing delegation (2026-11-02), recorded
for the owner to overturn:

1. **Own ZIP and TAR readers, decompressors from crates.** `zip` 9.x pulls
   `nix`, `getrandom`, `typed-path`, `indexmap` and `windows-sys` for
   extraction to disk and ships a major version every few weeks; `rc-zip`
   brings `chardetng`, `encoding_rs`, `oem_cp`, `chrono`, `tracing` and
   `winnow`. A read-only central-directory reader and a TAR header walker
   are small, fully bounded and fuzzed here. Decompression (the hard part)
   comes from crates: `flate2` (already in the tree), `lzma-rust2`
   (Apache-2.0, pure Rust, also the base a later 7z reader would use),
   `ruzstd` (MIT, pure Rust) and `bzip2` with its pure-Rust backend
   `libbz2-rs-sys`.
2. **`libbz2-rs-sys` licence.** It carries the `bzip2-1.0.6` licence
   (permissive, BSD-style), outside the allow-list: an exact-version
   `[[licenses.exceptions]]` entry, as for `zlib-rs` and `brotli` (plan
   0086). Alternative: drop `.tar.bz2`/`.bz2` support. Chosen: the
   exception; the crate comes from the same maintainers as `zlib-rs`.
3. **Bounds** (constants in `qv-archive` unless noted):
   - at most 20,000 listed entries (`ENTRIES_MAX`) and 4 MiB of names
     (`NAMES_MAX`); more → the listing is cut and says so;
   - a path at most 4,096 bytes, a name part at most 255 bytes; longer
     ones, `..` parts, links, devices and FIFOs are not listed (counted
     as "not shown");
   - ZIP central directory at most 64 MiB; TAR GNU long names at most
     4,096 bytes, PAX headers at most 64 KiB; at most 80,000 TAR headers
     walked per pass;
   - at most 16 GiB decompressed per pass through a compressed stream
     (`STREAM_MAX`); a listing that reaches it is cut;
   - a file opened in the viewer at most 64 MiB (`ENTRY_PREVIEW_MAX`,
     qv-app), the same as a PDF or an image; larger: "Too large to
     preview here", with Save a copy and Add to Files;
   - Save a copy and Add to Files: each file at most 2 GiB (0003 §6.3);
     Add to Files takes at most 5,000 files and 2,000 folders (the Files
     space's read limits) and asks first above 256 MiB in total, as *Add*
     does.
4. **Names.** ZIP names flagged UTF-8 are UTF-8 (invalid bytes replaced);
   other names that are not ASCII are read as code page 437, the ZIP
   default. `\` and `/` both separate parts; empty and `.` parts are
   dropped; control characters become U+FFFD. Entries under a top-level
   `__MACOSX/` folder (macOS resource forks) are hidden.
5. **ZIP-based documents** are detected after the central directory is
   read: a top-level `[Content_Types].xml` (Office Open XML) or a first
   entry named `mimetype` (OpenDocument, EPUB) → the preview shows "No
   preview" as today. JAR and APK files browse as archives.
6. **Where Add to Files puts the folder:** in the Files space, in the
   shown folder (where the archive file is); from a Vault item's
   attachment, at the top level of Files. The new folder is named after
   the archive without its archive extension (`photos.tar.gz` → `photos`;
   empty → `Archive`). Each folder and each file is its own transaction,
   as *Add* does: a failure, a cancel or a crash leaves what was added so
   far, and the notice says so.
7. **Where Save a copy goes:** desktops with the save dialog and Android's
   document picker save one archive file; on desktops without a save
   dialog (where attachments save from the item's files screen) Save a
   copy of an archive file is not offered and Add to Files is.

## Design

**Components touched:**
- `crates/qv-archive` (new): key-free hostile-input boundary. Depends on
  `flate2`, `crc32fast`, `lzma-rust2`, `ruzstd`, `bzip2`, `zeroize`.
  Knows nothing about sessions, attachments or the UI; reads through a
  caller-supplied `Read + Seek`.
- `crates/qv-app`: new `archive.rs` (the authenticated reader, listing to
  view, open/back/folder/step, save, add to Files), `preview.rs`
  (`Kind::Archive`, sniffing, sources held in memory, the archive in
  `Active`), `ops.rs`/`workspace.rs` (actions), `bridge/dispatch.rs`,
  `bridge/frame/items.rs`, `files.rs` (only `FileKind::of` reused).
- `crates/qv-ui-api`: `Viewer.archive`, new acts and picks.
- `crates/qv-ui`: archive stage and the viewer's back control (`items.rs`).
- `crates/qv-app/assets/app.css`: archive list.
- `fuzz/`: new target.

**Interfaces (`qv-archive`):**

```rust
pub const ENTRIES_MAX: usize = 20_000;
pub const NAMES_MAX: usize = 4 * 1024 * 1024;
pub const PATH_MAX: usize = 4_096;
pub const PART_MAX: usize = 255;
pub const STREAM_MAX: u64 = 16 * 1024 * 1024 * 1024;

/// The container, from the first bytes (`detect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container { Zip, Tar, Gzip, Xz, Bzip2, Zstd }
pub fn detect(head: &[u8]) -> Option<Container>; // head ≥ 512 bytes for TAR

/// What an opened archive is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format { Zip, Tar, TarGz, TarXz, TarBz2, TarZst, Gz, Xz, Bz2, Zst }

#[derive(Debug, Clone, Copy, PartialEq, Eq)] // no content in any variant
pub enum ArchiveError { Damaged, Split, Document, Cancelled, Read, TooLarge }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State { Ok, Protected, Unsupported }

/// A folder, explicit or implied by a path; folder 0 is the top.
pub struct Folder { pub name: Zeroizing<String>, pub parent: u32 }
/// A file entry. No Debug (names are vault content).
pub struct File {
    pub name: Zeroizing<String>,   // last part
    pub folder: u32,
    pub size: Option<u64>,         // None: a single stream of unknown size
    pub state: State,
    /* location: private */
}
pub struct Index { /* format, folders, files, cut, hidden */ }
impl Index {
    /// Reads the directory (ZIP) or walks the headers (TAR, through the
    /// decompressor for streams). `cancel` is polled between reads.
    pub fn open<R: Read + Seek>(r: &mut R, len: u64, cancel: &dyn Fn() -> bool)
        -> Result<Index, ArchiveError>;
    pub fn format(&self) -> Format;
    pub fn folders(&self) -> &[Folder];
    pub fn files(&self) -> &[File];
    /// Entries not listed (links, devices, unsafe or overlong names).
    pub fn hidden(&self) -> usize;
    /// The listing stopped at a bound.
    pub fn cut(&self) -> bool;
    /// Writes file `i`'s content to `out`, failing with `TooLarge` past
    /// `limit` bytes and `Damaged` when the content does not match its
    /// declared size or ZIP CRC-32. Returns the bytes written.
    pub fn read<R: Read + Seek>(&self, r: &mut R, i: usize, out: &mut dyn Write,
        limit: u64, cancel: &dyn Fn() -> bool) -> Result<u64, ArchiveError>;
    /// Every file with state Ok, in archive order, in one pass (TAR streams
    /// are decompressed once): `f(i, reader)`; the reader enforces `limit`.
    pub fn each<R: Read + Seek, E: From<ArchiveError>>(&self, r: &mut R, limit: u64,
        cancel: &dyn Fn() -> bool,
        f: &mut dyn FnMut(usize, &mut dyn Read) -> Result<(), E>) -> Result<(), E>;
}
```

ZIP reader (APPNOTE 6.3.x subset):
- The end of central directory record is searched in the last
  22 + 65,535 bytes, last candidate whose comment length reaches the end
  exactly; a ZIP64 locator before it leads to the ZIP64 record. Disk
  numbers other than 0 → `Split`. Central directory offset + size within
  the archive and ≤ 64 MiB, entry count ≤ the record's count.
- Each central header: signature, fixed fields, name, extra (ZIP64 extra
  `0x0001` replaces saturated sizes and offset), comment. General purpose
  bit 0 or method 99 → `Protected`; methods other than 0 and 8 →
  `Unsupported`. Name ending in `/` → a folder. Unix external attributes
  with a link, device or FIFO type → hidden.
- Overlap check at listing: sorted by local header offset, each entry
  starts at or after the previous offset + 30 + its compressed size, and
  every entry ends before the central directory (rejects overlapping-entry
  bombs); otherwise `Damaged`.
- Reading: the local header (signature, name and extra lengths) gives the
  data start; data end ≤ the next entry's offset (or the directory);
  stored → copy; deflate → `flate2::read::DeflateDecoder`; output must
  equal the declared size and its CRC-32 (`crc32fast`) the declared CRC.

TAR reader: 512-byte headers, checksum checked (unsigned, and the signed
variant some writers use); end at two zero blocks or at end of data.
Sizes octal or GNU base-256, at most 2^40. Types: `0`/NUL regular, `5`
folder, `L` GNU long name, `x` PAX (`path`, `size`), `g` ignored; links,
devices, FIFOs, GNU sparse (`S`, as `Unsupported`) and unknown types are
hidden or unsupported. ustar `prefix/name`. A plain TAR is walked with
seeks; a compressed one is decompressed once, content skipped by reading.
`detect` on a stream: the first decompressed 512 bytes are a valid TAR
header → TAR stream, else a single file (named from gzip's FNAME field,
bounded to `PART_MAX` and sanitized, else by the caller from the archive
name; size unknown).

**Interfaces (`qv-app`):**

```rust
// preview.rs
pub enum Kind { Image, Audio, Video, Text, Pdf, Archive, Unsupported }
// sniff: ZIP local header or empty-archive record, "ustar" at 257,
// gzip/xz/bzip2/zstd magic → (Kind::Archive, "application/octet-stream");
// ELF stays refused.
pub(crate) const ENTRY_PREVIEW_MAX: u64 = 64 * 1024 * 1024;
// Source gains an origin: the attachment (today) or protected memory
// (an archive file being shown):
enum Origin { Attachment(qv_core::AttachmentHandle), Memory(SecretBytes) }
// Active gains the open archive, kept while one of its files is shown:
struct Active { token: SecretBytes, source: Arc<Source>, archive: Option<Arc<OpenArchive>> }

// archive.rs
/// Read + Seek over an attachment's individually authenticated 64 KiB
/// ranges (one chunk kept, protected); checks availability and the cancel
/// token on every read.
pub(crate) struct AttachmentReader { /* Weak<Session>, handle, total, pos, chunk */ }
pub(crate) struct OpenArchive { index: qv_archive::Index, handle, total, serial: u64 }
/// The renderer's view of an open archive.
pub struct ArchiveView {
    pub name: Zeroizing<String>,                // the archive's name
    pub folder: u32,                            // the folder listed
    pub path: Vec<(u32, Zeroizing<String>)>,    // from the top to `folder`
    pub rows: Vec<ArchiveRow>, pub more: usize, // at most 5,000 rows listed
    pub files: usize, pub folders: usize, pub bytes: u64,
    pub hidden: usize, pub cut: bool,
    pub open: Option<u32>,                      // the file shown
    pub too_large: bool,                        // the file shown is over 64 MiB
    pub problem: Option<ArchiveProblem>,        // Damaged | Split
}
```

`PreviewView` gains `archive: Option<ArchiveView>`. While the listing
shows, `kind` is `Archive`; when a file is open, `kind`, `mime`, `src`,
`text`, `cut`, `image_load`, `pdf`, `name`, `size`, `index` and `count`
describe that file (index/count among the folder's openable files) and
`archive.open` names it, so the viewer's stages stay as they are.
`handle` stays the archive's attachment.

Workspace actions: `ArchiveFolder(AttachmentHandle, u32)`,
`ArchiveOpen(AttachmentHandle, u32)` (an op), `ArchiveBack`,
`PreviewStep` (inside an archive: its folder's openable files),
`SaveArchiveFile(AttachmentHandle, u32)` (confirm `SaveAttachment`,
then an op), `ArchiveToFiles(AttachmentHandle)` (confirm
`LargeAttachment` above 256 MiB declared, then an op). Each checks that
the open preview is that archive (handle and the archive's serial) before
acting and applies its result only if it still is.

Frame/page: `Viewer.archive: Option<ArchiveView>` (rows: `id`, `name`,
`folder`, `size`, `items` for folders, `state`, `kind: FileKind` from
`FileKind::of` for the icon); `Viewer.kind` `"archive"`, kind name
"Archive"; `Viewer.key` gains the open file's id so the viewer resets per
file. Acts `WsAct::{ArchiveFolder(Ref, u32), ArchiveOpen(Ref, u32),
ArchiveBack, ArchiveToFiles(Ref)}`, `Pick::SaveArchiveFile(Ref, u32)`,
`AndroidPick::SaveArchiveFile(Ref, u32)`.

**Data and control flow:**
1. *Open* an archive attachment (explicit action) → `prepare` verifies the
   whole hash as today; the sniffed kind is `Archive`; a second pass
   through `AttachmentReader` runs `Index::open` on the worker (cancel
   checked). `Document` → `Kind::Unsupported`; `Damaged`/`Split` → the
   problem card.
2. `preview::open` keeps the `OpenArchive` in `Active` (no route: the
   listing is frame data).
3. Folder clicks and Back change `ArchiveView` under the state lock only.
4. *Open* a file (op): `Index::read` into one `SecretBytes` of the
   declared size (≤ 64 MiB, `limit` = that size; unknown size: limit
   64 MiB, then shrunk); then the same sniff and preparation as an
   attachment (text prefix, image dimension check, PDF open), and a new
   `Source` with `Origin::Memory` under a fresh token; the previous file's
   source is revoked and dropped. Over 64 MiB declared: `too_large`, no
   read. A nested archive shows "No preview".
5. Save a copy of a file: op; `Index::read` into the output sink with
   `limit` = 2 GiB; any failure gives today's "Saving failed …" notice.
6. Add to Files: op; folders and files counted first (refuse above 5,000
   files or 2,000 folders); the top folder, then archive folders as they
   are first needed (`files::new_item` + `save_entry`), each file through
   `file_ops::create_file` fed by `Index::each` (limit 2 GiB per file;
   larger and non-Ok files skipped). Cancel stops between files. Notice;
   on the Files screen the new image and video files queue for
   thumbnails as after *Add*.
7. Close, navigation, stepping to another attachment, lock or hiding:
   `close()` revokes the shown source and drops the archive index and the
   memory content (zeroized).

**Secrets and hostile input:** archive bytes are read only as
authenticated ranges after the whole hash is verified; parsing is bounded
before allocating (counts, lengths, sizes checked against the bounds and
the archive's length before any buffer is made). Names are kept in
`Zeroizing` strings; a shown file's content in one `SecretBytes`
(≤ 64 MiB) for as long as it is shown; the reader's chunk in a
`SecretBytes`. Decompressor state and buffers (flate2, lzma-rust2, ruzstd,
libbz2-rs-sys) are ordinary heap: best-effort cleanup, as hayro's
(0008 §4.4). `ArchiveError` carries no content; no names or bytes reach
logs, errors or `Debug`. A bomb can cost CPU time up to `STREAM_MAX` per
pass (cancellable), never memory beyond the bounds. Decompression and
parsing run in the app process (as for PDFs; 0016 Open Question 13).

**Errors:** `ArchiveError` (no content). User-visible text:
- Damaged: "This archive can't be opened" / "It may be damaged or use
  features QuickVault doesn't support. Save a copy to open it in another
  app."
- Split: "This is one part of a split archive" / "QuickVault can't open
  split archives. Save a copy to open it in another app."
- A file over 64 MiB: "Too large to preview here" / "QuickVault previews
  files in archives up to 64 MB. Save a copy, or add the archive to
  Files."
- A protected row: "Password-protected"; an unsupported row: "Can't be
  opened here". Hidden entries: "N items aren't shown (links or unsafe
  names)."; a cut listing: "The archive is too large to list in full."
- A file that fails to read: the existing preview error ("This file can't
  be previewed").
- Add to Files: "Added to Files.", "Added to Files; some items couldn't be
  added.", "Adding stopped; what was added stays in Files.", and above the
  limit "This archive holds more than 5,000 files or 2,000 folders, more
  than Add to Files takes at once." (new `AppError` variant
  `ArchiveTooBig`).

**Dependencies:**

| Crate | Why | Alternatives | Review / audit status |
|-------|-----|--------------|-----------------------|
| `flate2` (in tree, 1.1.x; rust backend) | gzip and raw deflate | — | already vetted |
| `crc32fast` (in tree) | ZIP CRC-32 | — | already vetted |
| `lzma-rust2` (latest 0.26.x; features `std`, `xz`, no encoder outside tests) | xz streams | `lzma-rs` (unmaintained since 2023), `xz2`/`liblzma` (C) | exact-version vet exemption, "Plan 0089" |
| `ruzstd` (latest 0.9.x) | zstd streams | `zstd` (C bindings) | exemption |
| `bzip2` 0.6.x with the `libbz2-rs-sys` backend | bzip2 streams | `bzip2-sys` (C), `bzip2-rs` (unmaintained) | exemptions; licence exception for `libbz2-rs-sys` (Decision 2) |

## Steps

### Step 1 — Spec amendments

- [x] **Do:**
  - 0003 §6.4: add archives to the allow-list: ZIP (stored and deflate),
    TAR plain or in gzip, xz, bzip2 or zstd, and single compressed files,
    listed by the app's own key-free reader after the hash check, with the
    bounds of Decision 3; a file opened from an archive is decompressed
    into one protected buffer of at most 64 MiB while it is shown (the
    second bounded exception, made only on the explicit action of opening
    it) and then shown under the allow-list; ZIP-based documents are not
    listed; RAR is not supported (owner decision); the limits (in-process
    decompression, CPU up to 16 GiB per pass, best-effort decompressor
    buffers). Changelog line.
  - 0016 §6.3: *Open* lists archives as folders in the viewer; a new
    *Add to Files* action with Decision 6's placement, per-item
    transactions, limits and the large-total question. Open Questions:
    7z archives (planned next); exporting a folder as an archive, with or
    without a password (owner idea 2026-12-19); OQ 13 widened to archive
    decompression. Changelog line.
  - 0009 §1.8: the viewer list gains archives. Changelog line.
  - 0012 §1: new row "Hostile archive attachments | 0003 §6.4: bounded
    entries, names, sizes and decompression; no link or `..` paths; key-free
    reader crate | Fuzz listing and reading; truncated, overlapping,
    oversized, protected, split and unsafe-name archives; routes refused
    after close and lock". Changelog line; the row in
    `scripts/matrix-offline.txt`.
- **Files:** `specs/0003-data-model.md`, `specs/0016-spaces-tasks-boards.md`,
  `specs/0009-clients-and-platforms.md`, `specs/0012-security-validation.md`,
  `scripts/matrix-offline.txt`.
- **Done when:** the specs say what this plan builds; statuses unchanged.
- **Verify:** `rg -n -i 'archive' specs/0003-data-model.md specs/0016-spaces-tasks-boards.md`.

### Step 2 — Crate skeleton and supply chain

- [x] **Do:** create `crates/qv-archive` (workspace package fields,
  `[lints] workspace = true`), workspace dependencies for the crates
  above, lib with constants, error and types, stubs. `cargo deny check
  licenses bans sources` and `cargo vet --locked` with the scratch tools;
  add the licence exception and exact-version vet exemptions ("Plan
  0089"). Record in the log: new crates and an `rg` check of the new
  crates for `std::fs`, `std::env`, `std::net`, `std::process` reachable
  from decoding.
- **Files:** `Cargo.toml`, `Cargo.lock`, `crates/qv-archive/Cargo.toml`,
  `crates/qv-archive/src/lib.rs`, `deny.toml`, `supply-chain/config.toml`.
- **Done when:** the crate builds; deny (licences, bans, sources) and vet pass.
- **Verify:** `cargo clippy -p qv-archive --all-targets --locked -- -D warnings`;
  `cargo deny check licenses bans sources`; `cargo vet --locked`.

### Step 3 — ZIP reader

- [x] **Do:** `zip.rs` and the shared name rules and folder tree as
  designed; code page 437 table. Fixtures made by independent tools
  (Info-ZIP `zip`, Python's `zipfile` with ZIP64 forced, an empty
  archive) by a checked-in generator script, small binaries under
  `crates/qv-archive/tests/data/`; hostile variants built in the tests.
- **Files:** `crates/qv-archive/src/{lib,zip,names}.rs`,
  `crates/qv-archive/tests/{zip.rs,data/*,data/make.sh}`.
- **Done when:** tests cover: listing and reading stored, deflate and ZIP64
  entries with the right folders, sizes and bytes; UTF-8 and CP437 names;
  `\` separators; folders implied by paths; `__MACOSX` hidden; protected
  and unsupported entries listed but not read; Office/EPUB detection;
  rejected: truncated, no end record, comment length mismatch, split,
  directory past the end or over 64 MiB, overlapping entries, data running
  into the next entry, wrong CRC, size mismatch, `..` and overlong names
  (hidden), link entries (hidden), a deflate bomb over `limit`
  (`TooLarge`), more than `ENTRIES_MAX` entries (cut). Hostile tests
  tagged `// 0012 §1: Hostile archive attachments`.
- **Verify:** `nice -n 19 cargo test -j 1 --locked -p qv-archive`; Clippy.

### Step 4 — TAR, streams and single files

- [x] **Do:** `tar.rs`, `stream.rs` (gzip multi-member, xz, bzip2, zstd
  readers with the `STREAM_MAX` limit), single-file archives, `each`.
  Fixtures from GNU tar (`--format=gnu`, `--format=pax`, `ustar`) with
  long names, compressed with gzip, xz, bzip2 and zstd, and single
  compressed text files, by the generator script.
- **Files:** `crates/qv-archive/src/{tar,stream}.rs`,
  `crates/qv-archive/tests/{tar.rs,data/*}`.
- **Done when:** tests cover: every format lists and reads the same tree
  and bytes; GNU long names and PAX paths and sizes; base-256 sizes;
  `each` visits files in order once; single files (gzip name, unknown
  size); rejected or hidden: bad checksum, truncated content, a size past
  the end, links and devices, `..` names, an oversized PAX header or long
  name, sparse files (unsupported), a stream over `STREAM_MAX` (cut, by a
  test-only smaller limit), garbage after a valid stream start. Tagged
  as in step 3.
- **Verify:** as step 3.

### Step 5 — Fuzz target

- [x] **Do:** `fuzz/fuzz_targets/archive_read.rs`: input ≤ 1 MiB →
  `Index::open` over a cursor; if it opens, `read` every file with a
  1 MiB limit and run `each`. `fuzz/Cargo.toml`, `fuzz/Cargo.lock`, the
  CI smoke and extended campaign lists.
- **Files:** `fuzz/Cargo.toml`, `fuzz/Cargo.lock`,
  `fuzz/fuzz_targets/archive_read.rs`, `.github/workflows/ci.yml`,
  `.github/workflows/fuzz-extended.yml`.
- **Done when:** the fuzz crate resolves and its deny passes.
- **Verify:** `cargo deny --manifest-path fuzz/Cargo.toml check bans sources`.

### Step 6 — App: archive preview, files from archives

- [x] **Do:** `Kind::Archive` and sniffing (update the sniff test that
  refuses ZIP); `AttachmentReader`; listing in `prepare`; `Origin` and
  memory sources (media routes, PDF pages and Find work on them);
  `OpenArchive` in `Active`; `ArchiveView` building (rows sorted folders
  first, then files, by name ignoring case, then id; 5,000 rows);
  actions `ArchiveFolder`, `ArchiveOpen`, `ArchiveBack`, `PreviewStep` in
  archives; image consent for memory sources; frame types and mapping;
  dispatch of the new acts.
- **Files:** `crates/qv-app/src/{archive,preview,ops,workspace}.rs`,
  `crates/qv-app/src/bridge/{dispatch,frame/items}.rs`,
  `crates/qv-app/Cargo.toml`, `crates/qv-ui-api/src/{act,frame}.rs`,
  tests (a new `archive_tests.rs` next to the preview tests).
- **Done when:** tests (fixture vault copied as AGENTS.md says) cover: a
  ZIP and a `.tar.gz` attachment list their top folder; folder
  navigation and path; opening a text, an image (route serves the exact
  bytes by ranges) and a PDF file (pages render); a file over 64 MiB is
  `too_large` without reading; protected and unsupported files are
  refused; Back restores the listing; stepping wraps within the folder;
  stale handles and ids are refused; after close and after lock the
  memory route and the archive are gone; a `.docx`-style ZIP shows as
  unsupported; a damaged archive shows the problem. Tagged route and lock
  tests.
- **Verify:** `nice -n 19 cargo test -j 1 --locked -p qv-app --lib -- archive preview`;
  Clippy headless and `--features validation` (one at a time).

### Step 7 — App: Save a copy and Add to Files

- [x] **Do:** `SaveArchiveFile` (desktop pick, Android pick with the
  file's name, confirm, op, sink), `ArchiveToFiles` (confirm, limits,
  placement, folders, files, skipped count, notice, thumbnail queue),
  `AppError::ArchiveTooBig` with its message.
- **Files:** `crates/qv-app/src/{archive,ops,workspace,controller}.rs`,
  `crates/qv-app/src/bridge/dispatch.rs`, `crates/qv-app/src/android.rs`
  (if the pick needs it), tests.
- **Done when:** tests cover: Save a copy writes the exact bytes of a
  deflate and a `.tar.xz` file to a test target; Add to Files from a
  Files folder makes the folder tree with the right names, parents and
  contents (verified by reading them back), skips protected entries and
  counts them; from a Vault item, at the top level; above the file limit
  refused with nothing written; a cancel after the first file leaves it
  and reports stopping.
- **Verify:** as step 6.

### Step 8 — Viewer page

- [x] **Do:** the archive stage in `items.rs`: path bar (archive name and
  folder parts, each a button), summary line ("12 files · 3 folders ·
  48.2 MB"), Add to Files button, rows (folder icon and item count; file
  kind icon, size; protected and unsupported rows disabled with their
  note), notes for hidden and cut, problem cards; when a file is open, a
  back button before the title ("Back to photos.zip") and Escape goes
  back before closing; Save a copy saves the shown file (hidden on
  desktops without a save dialog, Decision 7); the too-large card. CSS
  for the list (desktop and phone). `build.sh`; a mock of the stage with
  the real `app.css` under the app's CSP, desktop and phone, in WebKitGTK.
- **Files:** `crates/qv-ui/src/items.rs`, `crates/qv-app/assets/app.css`.
- **Done when:** page Clippy (wasm32) and `build.sh` pass; the mock shows
  the list, path and button at desktop and phone widths without overflow.
- **Verify:** `sh crates/qv-ui/build.sh`; the mock run.

### Step 9 — Documentation and gates

- [x] **Do:** see Documentation; all gates.
- **Verify:** `sh scripts/check-spdx.sh`; `sh scripts/check-matrix.sh`;
  `cargo fmt --check`; workspace Clippy.

## Test plan

- Final verification: all `AGENTS.md` gates on the final tree, plus
  `check-matrix.sh`, `cargo deny check licenses bans sources`, `cargo vet
  --locked`, fuzz-crate deny. Owner's machine: niced, `-j 1`, one at a
  time; the full workspace `cargo test`, Windows/Android Clippy, engine
  tests and fuzz runs are left to CI (standing instruction).
- Unit tests: name rules, folder tree, code page 437, size parsing, each
  reader on fixtures from independent tools.
- Rejection and malformed input: steps 3, 4, 6 and 7 lists; fuzz target.
- Vectors: fixture archives from Info-ZIP, Python `zipfile`, GNU tar,
  gzip, xz, bzip2 and zstd (interoperability, not golden output).
- 0012 §1 rows: new "Hostile archive attachments"; "Webview exposure"
  unchanged (no CSP change; memory sources use the existing scheme and
  checks).

## Risks and stop conditions

- `cargo deny` refuses a licence other than `libbz2-rs-sys`'s, or an
  advisory hits a new crate: stop and record.
- A decompressor crate cannot be bounded by a reader limit (it allocates
  from a header value before producing output, e.g. a window size beyond
  a sane bound) and has no setting for it: record the bound it allows; if
  over 256 MiB, stop.
- The memory source cannot serve media routes without changing the
  scheme's checks or the CSP: stop.
- Add to Files hits a core limit (records, chunks, ciphertext) in tests:
  the notice must say some items couldn't be added; if core instead
  leaves a half-written file entry, stop.

## Documentation

- [x] `CHANGELOG.md` — Unreleased, Added (owner request, 0003 §6.4,
  0016 §6.3, plan 0089).
- [x] `ARCHITECTURE.md` — §3: `qv-archive` row and the qv-app preview
  text; diagram node; §6: the decompressor crates.
- [x] Specs — step 1, with Changelog lines; `specs/README.md` unchanged
  (no status change).
- [x] `docs/SECURITY-AUDITS.md` — *Not yet audited*: the archive readers
  and decompressors (plan 0089).
- [x] `crates/qv-app/WEBKIT.md` — only if an engine limit shows up.
- [x] `plans/README.md` — index row.

## Revisions

- 2026-12-19 (implementation): the fuzz target is named `zip_tar_read`
  (not `archive_read`), since `archive_receipts` already fuzzes vault
  archives. A pass through a compressed TAR (listing, *Add to Files*)
  reads the stream to its end, so the compressor's own check (gzip and
  bzip2 CRC, xz check, zstd checksum) runs even when damage lies in file
  content; ruzstd leaves its checksum comparison to the caller, which
  `qv-archive` does. Opening one file of a compressed TAR stops at that
  file's end (the vault's hash already fixes the archive's bytes). A
  compressed stream that does not start with a TAR header is a single
  file, so a damaged compressed TAR whose first header is lost shows as
  one file that fails to read. xz and zstd memory is capped at 128 MiB
  (`WINDOW_MAX`), the bound the risk list allows.
- 2026-12-19 (implementation, app and page): a single compressed file
  added to Files goes into the target folder as one file (no wrapper
  folder); archive folders without files are made too. The frame carries
  each row's detail text and the archive's summary line, made in Rust.
  On Android, Save a copy of an archive's file uses the document picker
  from any screen (`AndroidPick::SaveArchiveFile`); on desktops without a
  save dialog the button is hidden (Decision 7). Image consent
  (`allow_image`) now also requires an image source, so a route-less
  source (an archive's listing) can never start serving. A pass of Add to
  Files that ends on damaged stream data counts as a failed item.
- 2026-12-19 (owner report after commit): *Add to Files* froze the app
  on archives over 64 KiB. `add_attachment_saving` reads its source
  inside the session's mutation, holding the session mutex, and the
  source read the archive through `attachment_range`, which takes the
  same mutex: a self-deadlock of the worker thread (lock and every later
  operation waited behind it). The tests used archives within one 64 KiB
  range, already cached before the first store. Fix: each file is read
  whole into protected memory (`Gather`, read in place by `Slices`, no
  joined copy) and stored from there, so no archive read happens under
  the lock. That bounds a file Add to Files stores at 256 MiB (`ADD_MAX`,
  owner-delegated: the large-total question's threshold, and one buffer
  at a time); larger files are left out and the notice points to Save a
  copy. Streaming larger files would need a qv-core API that stages an
  attachment without holding the session lock during source reads
  (storage and secret handling: its own plan). Spec 0003 §6.4 and 0016
  §6.3 amended.
- 2026-12-19 (owner request): each readable file's row in an archive
  listing has a save button (download icon) that saves that file to disk
  through the save dialog or Android's picker, with the same confirmation
  as Save a copy, without opening it first; hidden where neither exists
  (Decision 7). Reuses `Pick`/`AndroidPick::SaveArchiveFile`; no backend
  change.

## Execution log

- 2026-12-19: plan written; approved by the owner's request to plan and
  execute (design delegated under the standing 2026-11-02 delegation).
- 2026-12-19: Step 1 done: 0003 §6.4 (archives allow-listed with bounds
  and limits, the second "never collect" exception, RAR not supported),
  0016 §6.3 (*Open* shows archives as folders, *Add to Files*), Open
  Questions 13 widened, 14 (7z) and 15 (export) added, 0009 §1.8, 0012 §1
  row "Hostile archive attachments" (also in `scripts/matrix-offline.txt`),
  each with a Changelog line.
- 2026-12-19: Step 2 done. `qv-archive` added; workspace dependencies
  `bzip2 =0.6.1`, `crc32fast =1.5.3` and `flate2 =1.1.10` (both already in
  the tree), `lzma-rust2 =0.26.1` (`std`, `xz`), `ruzstd =0.9.1` (`std`,
  `hash`). `Cargo.lock` adds bzip2, libbz2-rs-sys 0.2.8, lzma-rust2,
  ruzstd and twox-hash 2.1.5. `cargo deny check licenses bans sources`:
  ok after the exact-version exception for libbz2-rs-sys
  (`bzip2-1.0.6`). `cargo vet --locked`: ok after five exact-version
  exemptions noted "Plan 0089". Scan of the new crates for `std::fs`,
  `std::env`, `std::net`, `std::process`: hits only in their tests, doc
  examples and debug fuzz-artifact loaders, plus libbz2-rs-sys's
  `process::exit` on an internal assertion under its `std` feature, which
  this build does not enable (bzip2 turns on `rust-allocator` only) and
  which only its compression code reaches.
- 2026-12-19: Steps 3 and 4 done: `names.rs`, `zip.rs`, `tar.rs`,
  `stream.rs`, the folder tree and `each`. Fixtures from Info-ZIP 3.0,
  Python 3.14's zipfile (ZIP64 forced, a bzip2-method entry), GNU tar 1.35
  (gnu, pax, ustar), gzip 1.15, xz 5.8, bzip2 and zstd 1.6, made by
  `tests/data/make.sh`. `cargo test -j 1 --locked -p qv-archive`: 28
  passed (5 unit, 9 TAR, 14 ZIP). Clippy `--all-targets -D warnings`: ok.
  Found while testing: a corrupted `.tar.zst` listed cleanly because the
  walk stopped at the TAR end marker before the frame checksum; fixed by
  reading streams to their end (Revisions).
- 2026-12-19: Step 5 done: `fuzz/fuzz_targets/zip_tar_read.rs`, CI smoke
  (60 s) and extended campaign entries, `fuzz/Cargo.lock` updated; fuzz
  `cargo fmt --check` and `cargo deny --manifest-path fuzz/Cargo.toml
  check bans sources` ok. Not built with cargo-fuzz locally (no nightly);
  its body ran as a throwaway test on the fixtures. A throwaway mutation
  test (random byte changes, flips and truncations of every fixture)
  ran 25,500 inputs in release and 102,000 in a debug build (overflow
  checks on): no panic. Not kept: CI's fuzzing covers it.
- 2026-12-19: Steps 6 and 7 done. `archive.rs` (authenticated
  `Read + Seek` reader, listing view, open/back/folder/step, Save a copy,
  Add to Files), `preview.rs` (`Kind::Archive`, sniffing by
  `qv_archive::detect`, the listing pass in `prepare`, `prepare_bytes`,
  memory sources, the archive kept in `Active` across its files,
  `open_file`/`show_listing`), actions and confirmations in
  `workspace.rs`/`ops.rs`, `AppError::ArchiveTooBig`, frame types and
  acts in `qv-ui-api`, dispatch and frame mapping. New
  `archive_tests.rs`: listing, folders, an image served from memory by
  ranges, Back revoking the file's route, text and PDF files, stepping
  that skips a protected file, close and lock, the 64 MiB bound by
  declared size, stale ids and another attachment refused, a `.docx`-style
  ZIP shown as a file, a damaged ZIP's problem, a `.tar.xz` file opened,
  Add to Files from Files and from a Vault item (tree, names, contents
  read back, the protected file skipped, a single `.gz` added as one
  file), the 5,000-file limit refused with nothing written, Save a copy
  asking first (the byte check runs only where this host's folders pass
  0011 §4, as for attachments). The sniff test now expects archives.
- 2026-12-19: Step 8 done: archive stage, path bar, Add to Files, rows
  with kind icons and protected/unsupported notes, hidden and cut notes,
  problem and too-large cards, Back button and Escape order, Save a copy
  per Decision 7; CSS for desktop and phones. Mock with the real
  `app.css` under the app's CSP in headless Chromium at desktop and
  phone widths: list, path and button fit; on phones Add to Files keeps
  its label (an icon alone was ambiguous).
- 2026-12-19: Final checks on this tree: `cargo fmt --check` (workspace
  and fuzz) ok, `sh scripts/check-spdx.sh` ok, `sh scripts/check-matrix.sh`
  ok (13 tests tagged "Hostile archive attachments"), workspace `cargo
  clippy --all-targets --locked -- -D warnings` ok, qv-app `--features
  validation --all-targets` Clippy ok, page Clippy (wasm32) ok,
  `build.sh` ok, `cargo deny check licenses bans sources` ok, `cargo vet
  --locked` ok, `cargo test -j 1 --locked -p qv-archive` 28 passed,
  `cargo test -j 1 --locked -p qv-app --lib -- archive preview sniff
  attachments file_ops` 22 passed. Not run locally (standing instruction;
  CI): the full workspace `cargo test`, Windows/Android Clippy, engine
  tests, fuzzing. Not tested: the real window and phone (owner's build),
  a cancel in the middle of Add to Files, Android's document-picker save
  of an archive file.
- 2026-12-19 (after the owner's commit): Add to Files freeze fixed and
  row saves added (see Revisions). New test
  `add_to_files_stores_files_past_the_first_range` (files of 200 KB and
  150 KB, several 64 KiB ranges each, plus a declared 300 MiB entry left
  out). Checks: `cargo test -j 1 --locked -p qv-app --features desktop
  --lib archive` 8 passed; qv-app `--features validation --all-targets`
  Clippy ok; page Clippy (wasm32) ok after one fix; `build.sh` ok;
  `cargo fmt --check`, `check-spdx.sh`, `check-matrix.sh` ok; the mock
  with the row buttons looks right at desktop and phone widths. Not run
  locally (CI): full workspace tests. Not tested: the real window and
  phone.
- 2026-12-19 (owner report: saving to Downloads did nothing): the save
  confirmation (`ConfirmView`, `.layer`, z-index 50) was drawn beneath
  the viewer (`.viewer`, z-index 60), so after the save dialog the save
  waited on an invisible question. This affected Save a copy from the
  viewer for any file, not only archive files; no test covered it (the
  real-window flow's host has no save dialog, so its viewer save goes to
  the Files screen). Fix: the confirmation layer is `.layer.ask`
  (z-index 62, above the viewer and the capture sheet), and the
  "Working…" toast now comes after the viewer in the DOM (same z-index,
  so it shows above it). Escape in the dialog does not reach the
  viewer's handler (the dialog is outside the viewer and takes focus
  through app.js's autofocus). Checks: page Clippy (wasm32) ok,
  `build.sh` ok, `cargo fmt --check` ok; a mock of the archive viewer
  with the dialog hit-tests the dialog on top. Not tested: the real
  window (owner's build).
