# 0003 — Data Model

| Status | Created | Depends on |
|--------|---------|------------|
| Accepted | 2026-10-14 | 0002 |

## Summary

Defines the plaintext structures inside a vault: vault metadata, nested
groups, generic entries with typed fields, and attachments. Cryptographically
all of these are opaque payloads; types only exist so the UI knows how to
display them.

## Specification

### 1. Identifiers

1.1. Every object has a 128-bit **random** ID (UUIDv4). Time-ordered IDs
(UUIDv7) MUST NOT be used because they leak creation time to the server.

### 2. Records

2.1. Everything stored in a vault is a **record**: `{ id, kind, payload }`,
where `kind ∈ { vault_meta, group, entry, attachment_meta, password_keyslot }`.
The `kind` is part of the encrypted payload, and object envelopes carry no
record ID, version or role (0004 §2.2), so the server can neither tell groups
from entries nor link objects to the same record.

2.2. Payloads use deterministic CBOR with integer keys and budgets (0004).
Preserve unknown optional keys when rewriting. Unknown required features or
control kinds MUST fail closed. Manifests/checkpoints are separate containers,
not ordinary records. Whole-record causal versions are defined in 0005.

2.3. The manifest names exactly one vault metadata record, one password-keyslot
record and one root group. Root identity is fixed at vault creation and is not
changed by a metadata conflict. A password-keyslot payload contains an atomic
slot descriptor (KDF profile, salt, wrapping profile, nonce, wrapped VK and
portable slot ID); never merge its individual fields. Kind is immutable for a
record ID. Root, vault metadata and password-keyslot records cannot be deleted;
reject invalid control transitions rather than guessing replacements.

### 3. Vault metadata (one per vault)

| Field | Type | Notes |
|-------|------|-------|
| name | text | |
| description | text? | |
| root_group | ID | |
| settings | map | e.g. history depth, trash retention, password generator defaults |

### 4. Group

| Field | Type | Notes |
|-------|------|-------|
| parent | ID? | `null` only for the root group |
| name | text | |
| notes | text? | |
| icon | text? | built-in icon name, or the app colour token `hue:<0–11>` (see 5.5) |
| order | text | fractional index for stable manual ordering under concurrent edits |
| deleted_at | timestamp? | soft delete → trash (0007) |
| delete_operation | ID? | optional shared deletion operation; CBOR key 6, bstr 16 UUIDv4 |

4.1. Project group representatives (0005) into a display tree without writing
synthetic edits. Set the root parent to null; re-parent every non-root with a
missing/deleted parent to root. In each remaining directed parent cycle,
re-parent the lexicographically smallest group ID to root. Iterate in sorted
ID order, using bounded iterative traversal. Recompute from source versions on
every merge; traversal order must not affect the result.

4.2. Entries with missing/deleted groups appear in a recovered-items view under
root. Conflicted/deleted groups remain inspectable with their original parent
values. Display repair never deletes or rewrites source records. Depth-related
UI limits collapse presentation rather than dropping groups.

### 5. Entry

| Field | Type | Notes |
|-------|------|-------|
| group | ID | |
| type_hint | text | UI hint only: `login`, `note`, `card`, `wifi`, `ssh-key`, `identity`, `custom`, … |
| title | text | |
| fields | list<Field> | ordered |
| notes | text? | multi-line |
| icon | text? | as for groups (see 5.5) |
| expires_at | timestamp? | |
| created_at / modified_at | timestamp | |
| deleted_at | timestamp? | soft delete → trash |
| delete_operation | ID? | optional shared deletion operation; CBOR key 10, bstr 16 UUIDv4 |

`delete_operation` is present only when `deleted_at` is present. New deletion
edits use one random operation ID for all records deleted by that operation.
Restoration clears both fields. Older payloads without the operation ID remain
readable; timestamps never identify a recursive deletion (0007 §2.1).

**Field**

| Field | Type | Notes |
|-------|------|-------|
| id | ID | stable, for UI handles (0008 §4) |
| name | text | e.g. "Username", "PIN" |
| kind | enum | `text`, `secret`, `url`, `email`, `totp`, `multiline`, `date` |
| value | text or bytes | |
| protected | bool | controls the secret boundary (0008 §4); see 5.3 |

5.1. `type_hint` MUST NOT change how data is encrypted or stored. Clients
show `login`, `note`, `card` and `wifi` (compared lowercased) as their own
types and every other hint, including an empty one, as one *Other* type;
`custom` is the hint a client stores for a new Other item. The hint itself is
kept unchanged. The app shows entries hinted `task`, `board`, `folder`,
`file` and `memo` in their own spaces (0016 §1), not as Other; clients without spaces
still show them as Other.

5.2. Templates (which fields a `login` has by default, etc.) are UI concerns,
defined in client code, not in the data.

5.3. **Protected vs. encrypted.** *Every* field is encrypted at rest and in
sync. `protected` only decides whether the UI may show the value directly.
Defaults: `secret` and `totp` fields are protected; usernames, URLs, emails
and other fields are not. The user can toggle `protected` per field.

5.4. **TOTP:** a `totp` field stores an `otpauth://` URI (RFC 6238 parameters).
Clients generate codes locally. A setup key entered without a link is stored
as `otpauth://totp/?secret=<key>`, with `digits`, `period` and `algorithm`
only when they differ from the defaults; the key is base32 without spaces,
dashes or padding, upper case. `protected` applies to the stored URI. The
current code is derived and short-lived: a client may show it while the entry
is open, without a reveal (0008 §4.3; plan 0073).

5.5. An `icon` value of the form `hue:<n>`, with `n` a decimal integer from 0
to 11, is a colour the user chose for the group or entry; the app shows it on
the item's tile. Any other value (absent, a built-in icon name, or unknown)
is shown with the automatic colour derived from the record ID. Clients keep it
unchanged unless the user picks a colour, and choosing "Automatic" removes only
a `hue:` value. The value is ordinary confidential metadata and changes nothing
about encryption or storage.

### 6. Attachments

6.1. `attachment_meta` record: `{ entry, name, mime, size, chunk_count,
chunk_object_ids, content_hash }`. Chunk IDs are an exact ordered list and
content_hash is SHA-256 of the complete plaintext content.

6.2. Content is stored as encrypted chunks of 64 KiB (0004), each
authenticated with its index and the attachment ID, so chunks cannot be
reordered or swapped. The final chunk is padded to full size.

6.3. Client maximum is 2 GiB (raised from 10 MiB, owner request, plan 0059). Server limits may be lower; they cannot
raise the client's local safety budget (0004). Filename/MIME are untrusted
metadata: sanitize explicit save paths, do not execute/open attachments or fetch
external resources automatically.

6.4. **In-app preview** (owner request, 2026-11-07). On the user's explicit
action, a client may show an attachment inside the app. It verifies the complete
content hash by streaming with bounded protected buffers before accepting a
preview, then reads individually authenticated ranges on demand, at most64 KiB
per application range buffer. Range reads alone do not establish the complete
content hash. Keep no detached vault key: every read remains bound to the exact
unlocked session and attachment version, and closing/navigating/locking revokes
the source. Retain at most a1 MiB text prefix, with truncation clearly shown;
never silently collect a whole large attachment. The type is identified from
the content's bytes, never from
the stored MIME or name, and only an allow-list is rendered:
- images: PNG, JPEG, GIF, WebP;
- audio: MP3, Ogg, WAV, FLAC, MP4 audio (M4A/AAC);
- video: MP4, WebM;
- UTF-8 text without NUL bytes, shown as text (never as markup);
- PDF documents (owner request, 2026-12-17; plan 0086), rendered page by
  page to PNG images in memory by the app's own Rust renderer (`qv-pdf`,
  no script engine, no plugin, no system fonts, files or network), up to
  64 MiB, the first 2,000 pages, each page image at most 3,072 × 4,096
  pixels. A password-protected PDF is not opened (save a copy instead).
  Because a PDF is read at random, its preview holds the whole verified
  content in one protected buffer while it is open: a bounded exception to
  the rule above, made only on the explicit action. The content's hash is
  verified first; a second pass reads its authenticated ranges into that
  buffer, and only then is it parsed. Page images are served on the
  scheme below under the preview's token, rendered one at a time on demand
  and cached in protected buffers (at most 96 MiB); everything is dropped
  on close, navigation, lock and hiding. Limits: the renderer runs in the
  app process, which holds the unlocked session (WebKit decodes preview
  images in its own process), and its dependencies contain `unsafe` SIMD
  and codec code; a hostile PDF can exhaust memory or CPU until the app is
  closed, and the renderer's intermediate buffers (decompressed streams,
  glyph caches) are ordinary heap with best-effort cleanup (0008 §4.4).
  Panics in the renderer are contained and shown as an unreadable document.
  *Find* (owner request, 2026-12-17; plan 0087) searches the shown pages'
  text, including invisible OCR text: the renderer extracts each page's
  characters with their boxes (at most 100,000 per page), kept in protected
  memory in Rust and cached up to 64 MiB per open PDF; queries are at most
  256 characters and match ignoring case and runs of white space; at most
  1,000 matches. Only match boxes and counts reach the renderer, which
  draws them over the pages; the text never does.
- archives (owner request, 2026-12-19; plan 0089): ZIP (entries stored or
  deflated, ZIP64), TAR (ustar, GNU, PAX), plain or inside a gzip, xz,
  bzip2 or zstd stream, and a single gzip, xz, bzip2 or zstd file, shown
  as a folder of files. After the content's hash is verified, the app's
  own key-free reader (`qv-archive`) lists the archive from its
  authenticated ranges: at most 20,000 entries and 4 MiB of names; a path
  at most 4,096 bytes and each part at most 255; entries with `..` parts,
  longer names, links, devices and FIFOs are not listed (the viewer counts
  them); a ZIP central directory of at most 64 MiB, whose entries may not
  overlap; at most 16 GiB decompressed per pass through a compressed
  stream. Opening one of its files is an explicit action: the file is
  decompressed into one protected buffer of at most 64 MiB, its declared
  size and (ZIP) CRC-32 checked, and held only while it is shown (a second
  bounded exception to "never collect"); its type is then identified and
  shown under this allow-list. *Add to Files* (0016 §6.3) likewise
  decompresses each file, at most 256 MiB, into protected memory before
  storing it, one file at a time. An archive inside an archive, a
  password-protected ZIP entry, a split archive and ZIP methods other than
  stored and deflate are not opened. ZIP-based documents (a top-level
  `[Content_Types].xml`, or a first entry named `mimetype`) are not
  listed. RAR is not supported (owner decision, 2026-12-19). Limits as for
  PDFs: decompression runs in the app process; a hostile archive can cost
  CPU time up to the bounds above, per pass, until it is cancelled or the
  preview closed; decompressor buffers are ordinary heap with best-effort
  cleanup (0008 §4.4).

SVG, HTML, scripts and every other type are not rendered. The plaintext
never touches the disk unless the user saves a copy: no temporary or cache
file, no external app, no remote fetch. Browser-compatible playback may use the
app's in-process media scheme (`qvmedia`, 0008 §4), with an unguessable
per-preview token, strict origin/range checks and exact CSP origin; nothing
listens on a socket. Responses are no-store and carry at most 64 KiB each,
read into a protected buffer for that one response; the engine and `player.js`
ask again for the rest. An `<img>` asks only once, so the page fetches an
image's route in ranges into a renderer-memory `Blob` and shows it from a
`blob:` URL; it fetches at most 64 MiB of image bytes and revokes the URL and
drops its copy on close, navigation, lock and hiding (owner report, plan
0072). Malformed/multiple/unsatisfiable ranges fail 416
without a full content fallback. Where the platform media engine would buffer streamed media
to a file (WebKitGTK on Linux writes playing HTTP media to an unlinked file in
`/var/tmp`), the client instead fetches the verified content over that
scheme into renderer memory and plays it from there (owner request,
2026-11-14): an MP4 as Media Source Extensions fragments rewritten losslessly
from its own sample tables (no re-encoding), anything else as an in-memory blob.
The MP4 path reads the file's index and then only the samples around the
playback position with range requests, appending about 30 seconds ahead and
removing what lies more than about 30 seconds behind, so renderer memory stays
bounded whatever the file size; a seek restarts at the keyframe before its
target. Other media over 256 MiB is not previewed there (save a copy instead)
(owner request, 2026-11-15; plan 0059).
An explicit replay or backward seek after the end creates a fresh memory
playback source from the still-live authenticated route; do not retain
application-owned plaintext for either action. Close, navigation, lock or hiding
cancels pending playback loads, and late completions must not restore playback.
A seek restores the selected position and preserves the paused state; moving
the slider alone does not start playback.
For these fetches the scheme grants CORS to the app's own origin only, and the
CSP adds `blob:` to media-src and img-src and the scheme's origin to
connect-src.
An audio preview may show levels read by the engine's audio analyser from the
playing element (owner request, 2026-11-15; plan 0061), only where the engine
routes media through its analyser without changing what is heard: on Android,
an element that requests the scheme's route with CORS under the same
own-origin grant. WebKitGTK's routing drops and delays sound, so Linux memory
playback is not analysed. The analysis
adds no fetch, file or plaintext copy beyond a small level array the page
zeroes on pause; engine analyser buffers keep 0008's best-effort limits. The
renderer's copies are dropped on close, navigation, lock and hiding, and
overwritten after use where the page holds them; engine copies keep 0008's
best-effort limits. Media is on demand, with no autoplay. An opened audio or
video preview may load before play (owner request, 2026-11-14) so its first
frame and duration show: opening it is the explicit action, and the content is
already verified and bounded by §6.3.

Files thumbnails (0016 §6.4, owner request, 2026-12-12) are the exceptions
to the explicit action and the whole-hash-first rule above: a stored
thumbnail (at most 32 KiB, JPEG/PNG/WebP by content, at most 512 pixels each
way) is verified whole and shown when its folder is opened, and the device
that adds an image or video file makes its thumbnail from authenticated
ranges without a whole-file pass first. A device setting turns both off.

Before automatic image decoding, inspect bounded PNG/JPEG/GIF/WebP dimension
headers. If the RGBA lower-bound size exceeds64 MiB or the dimensions cannot be
established within64 KiB, show size/dimensions where known and require explicit
"Load image" for that preview. Ordinary images need no extra confirmation.
File size alone is not a decoded-memory bound. Webview decoders still parse
untrusted bytes, a residual risk; framework and decoder copies follow 0008's
best-effort cleanup limits.

6.5. **In-app capture** (owner request, 2026-11-29; plan 0075). On the
user's explicit action, a client may take a photo or record video or audio
inside the app and add it to an existing entry as an ordinary attachment
(§6.1–§6.3), or save it as a new file in a Files folder (0016 §6.3; owner
request, 2026-12-12). The content never touches a file before it is encrypted into
the vault: no camera app, gallery, temporary, cache or staging file, and no
engine path that stores media or blobs on disk (0008 §4, 0009 §1.9).
- Formats: a photo is JPEG; a video is MP4 with H.264 video and AAC or Opus
  audio; an audio recording is MP4 audio with the major brand `M4A ` (AAC or
  Opus). The client writes a progressive MP4 (the `moov` box first, complete
  sample tables) from the encoded samples, losslessly: nothing is
  re-encoded. All three are in the §6.4 preview allow-list.
- Until saved, the client holds the content in memory only, sealed in
  bounded blocks under a random per-capture key kept in locked memory, so
  that swapped pages hold ciphertext (0008 §1); only the block being written
  or read is plaintext, in a protected buffer.
- Bounds: a photo at most 32 MiB; a recording at most 512 MiB, after which
  recording stops and says so; each encoded sample at most 8 MiB, codec
  configuration at most 64 KiB, at most one video and one audio track and
  at most 2^21 samples. Recorded input from the engine is untrusted: its
  structure is checked against these bounds before allocation, and anything
  else fails closed.
- Review: before saving, a video or audio recording plays in the client
  from that sealed memory under the §6.4 preview rules: an unguessable
  per-review route on the in-process media scheme, bounded range reads into
  protected buffers, Linux playback from renderer memory. The route ends
  with the review (record again, close, navigation, lock) and never
  outlives the content. Unlike a preview's, it survives hiding the window,
  as the review does (0009 §1.9); playback pauses then.
- Saving is one attachment transaction (0004 §5). Closing, navigating away,
  lock, screen lock and sleep discard unsaved content; a failed save keeps it
  for another try.

### 7. Tags

Not in v1. Nested groups cover organization. The CBOR model leaves room to add
`tags: list<text>` to entries later without migration.

### 8. Public password-slot projection and view metadata (0047)

8.1. The public password-slot descriptor is an allowlisted projection of the
encrypted keyslot payload: only integer keys 0–6 (slot ID, KDF profile,
salt, wrap profile, KEK commitment, nonce, wrapped VK). Canonically encode
those defined fields; with current profiles its encoded size is 171 bytes.
Unknown optional record keys remain encrypted and preserved on rewrites under
§2.2, but MUST NOT be copied into a newly written clear local slot, archive
password descriptor or LAN grant. Compare projections, not opaque whole-record
encodings, when binding a verified record to a public descriptor. Existing
stored header bytes remain authenticated as stored; do not silently project
or rewrite them before verifying their MAC.

8.2. View residency is separate from record validity (0004 §4.5). Compact head
summaries MUST preserve existing kind, representative, conflict, trash,
tombstone and tree projection semantics. Decode/validate each required head
without retaining all full head payloads simultaneously. Cache only the
non-protected metadata needed for views; protected fields and notes are not
searchable. Paging MUST NOT silently omit records, fields or conflicts.

## Security Considerations

- All fields, including titles, URLs and group names, are confidential (0001
  A2). Nothing in this spec is ever stored or transmitted in plaintext.
- Merge-induced inconsistencies (cycles, orphans) are repaired
  deterministically so that two devices converge to the same tree.

## Open Questions

1. Custom icons (user-uploaded images) — store them as attachments?
2. ~~Password generator settings: per vault or per device?~~ Per vault,
   proposed in 0010 §5.

## Changelog

- 2026-12-19 (later): §6.4: *Add to Files* reads each file, at most
  256 MiB, into protected memory before storing it (plan 0089).
- 2026-12-19: §6.4: archives (ZIP, TAR plain or compressed, single
  compressed files) are previewed as folders; a file inside opens in
  protected memory up to 64 MiB; bounds and limits; RAR is not supported
  (owner request and decision, design delegated; plan 0089).
- 2026-12-17: §6.4: Find in a PDF preview, with its bounds (owner request,
  design delegated; plan 0087).
- 2026-12-17: §6.4: PDF documents are previewed, rendered page by page in
  memory by the app's Rust renderer, with their bounds and limits (owner
  request, design delegated; 0016 Open Question 8, plan 0086).
- 2026-12-12: §5.1: `memo` shows in the Notes space (owner request; 0016
  §7, plan 0083).
- 2026-12-12: §6.5: a capture may also be saved as a new Files file (owner
  request; 0016 §6.3, plan 0082).
- 2026-12-12: §5.1: `folder` and `file` show in the Files space; §6.4:
  Files thumbnails are shown without a per-file action and made from
  authenticated ranges (owner request; 0016 §6.4, plan 0082).
- 2026-12-12: §5.1: `task` and `board` hints belong to the app's Tasks and
  Canvas spaces (0016), not to Other; no format change (owner request,
  plan 0080).
- 2026-11-29: §6.5: a recording under review plays from sealed memory under
  the §6.4 preview rules before it is saved (owner request, plan 0075 D12).
- 2026-11-29: §6.5: in-app photo, video and audio capture, kept in sealed
  memory until saved as an ordinary attachment; progressive MP4/M4A or JPEG;
  bounds (owner request, design delegated, plan 0075).
- 2026-11-20: §5.4: a setup key is stored as an `otpauth://totp/?secret=`
  URI (no format change); the current code may show without a reveal
  (owner report, plan 0073).
- 2026-11-19: §6.4: images are fetched in ranges into a renderer `Blob`
  and shown from a `blob:` URL (at most 64 MiB), since an image element
  makes one request and the scheme answers at most 64 KiB; img-src adds
  `blob:` (owner report, plan 0072).

- 2026-11-17: §6.4: previews are served by the in-process `qvmedia` scheme,
  at most 64 KiB per response, instead of the loopback listener (owner
  decision, Tauri 2 + Leptos, plan 0071).
- 2026-11-15: §6.4: an audio preview may show levels from the engine's
  analyser of the playing element where routing does not change what is
  heard; Android audio requests its route with CORS (owner request, plan 0061).
- 2026-11-15: §6.3: the attachment maximum is 2 GiB; §6.4: Linux MP4 preview
  buffers around the playback position, other Linux memory playback is bounded
  at 256 MiB (owner request, plan 0059).
- 2026-11-14: §6.4: backward seek after EOS also reconstructs the memory
  source, restoring the chosen position while paused (owner follow-up, 0057).
- 2026-11-14: §6.4: replay reconstructs the memory playback source using the
  still-live authenticated capability, with cancellation on close/lock and
  no retained application plaintext cache (owner repair request, plan 0057).
- 2026-11-14: §6.4: where the engine would buffer streamed media to a file
  (WebKitGTK), verified media plays from renderer memory (MSE fragments for
  MP4, otherwise a blob), with a CORS grant to the app's own origin and CSP
  `blob:`/connect-src for it; opened audio may load before play too (owner
  request, plan 0057).
- 2026-11-14: §6.4: an opened video preview may preload so its first frame
  shows before play; audio still preloads nothing (owner request, plan 0057).
- 2026-11-11: §5.1: standard hints include `wifi`; every other hint shows
  as one Other type instead of `custom` (owner request, plan 0051).
- 2026-11-09: Specify bounded verified preview streams and explicit expensive
  image-decode consent; retain attachment eligibility limits (plan0050).
- 2026-11-09: Define optional encrypted deletion-operation UUIDs at group key6
  and entry key10, independent of timestamps (QV-004, plan0050).
- 2026-11-09: Define allowlisted public slot projection and equivalent compact view metadata.

- 2026-10-14: Initial draft.
- 2026-10-14: Protected-field defaults (§5.3). Status → Accepted.

- 2026-10-15: Amendment: causal atomic records, keyslot control kind, canonical
  CBOR, deterministic nonmutating tree projection and exact attachment references.
- 2026-10-15: Security review: unlinkable object envelopes; padded final chunk.
- 2026-11-05: §4/§5 icon note and 5.5: the app colour token `hue:<0–11>`
  (plan 0040, owner request for chosen colours; owner-delegated format).
- 2026-11-07: §6.4 in-app preview of an allow-list of sniffed types,
  decrypted only into memory (owner request, plan 0044; details
  owner-delegated).
