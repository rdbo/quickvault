# Plan 0075 — In-app photo, video and audio capture; editor field overlap; vault strength meter

| Status | Created | Approved | Specs |
|--------|---------|----------|-------|
| Implemented (with the 2026-11-29 and 2026-11-30 follow-ups) — gates pass; phone (APK), real webcam/microphone, Windows and fresh-context review pending | 2026-11-29 | 2026-11-29 (owner notes: "I want you to do these things"; design delegated, standing 2026-11-02) | 0003 §6.5 (new), 0008 §4, 0009 §1.7, §1.8, §1.9 (new), 0010 §3.2, §4.2, OQ1, 0012 §1 |

## Intent

Owner notes from daily use (2026-11-29), to be done with really good UI/UX
on desktop and phone:

1. On the phone, the extra information in the editor's value fields
   ("Generated", the reveal button, "Change", card checks) takes too much
   room and overlaps.
2. The vault strength (bits) shown while creating a vault is visually broken.
3. Take pictures and record audio and video inside the app, so the sensitive
   content never touches the drive.

## Findings

1. `crates/qv-ui/src/editor.rs` (`ValueMode::Generated`, `Saved`,
   `Protected`) puts the value, a status tag, the reveal button, "Change" and
   the generator button in one flex row. `.ie-saved` has a fixed
   `height:40px` and its children cannot shrink (`app.css`). At phone width
   (box ≈ 300 px) the row needs ≈ 330 px: the controls overflow the box and
   cover the field's menu button. A revealed generated password wraps
   (`overflow-wrap:anywhere`) inside the fixed 40 px and spills over the next
   row. Card checks (`.ie-check`, `white-space:nowrap`) squeeze the input to
   nothing in the same way.
2. Two unrelated rules share the class `.meter`: the Generator page's bar
   (`app.css` ≈ line 407: `height:6px; overflow:hidden; background`, plus
   `.meter b{display:block;height:100%;background:accent}` and
   `.meter-l{display:flex;justify-content:space-between}`) and the live
   master-password meter from plan 0072 (≈ line 470). The live meter
   inherits the 6 px clipped bar, its bold label becomes an accent-colored
   block and its text is cut off. The later rule also moves the Generator
   page's bar (`margin:-4px 0 10px`). The live meter is also rebuilt on every
   rating (`move || meter_view(..)`), so its bar never animates, and the note
   line appears and disappears, moving the "Type it again" field.
3. Today a photo or recording reaches the vault only as a file: the camera
   app writes it, the user picks it, and on Android the picked document is
   staged to a private file before import (`documents.rs` `stage_document`).
   Probes on this machine (2026-11-29): WebKitGTK 2.54.2 offers
   `getUserMedia`, canvas JPEG and `MediaRecorder` producing fragmented MP4
   (H.264 + AAC, and AAC-only `audio/mp4`); it has no
   `MediaStreamTrackProcessor`. Chromium 158 (the engine of Android System
   WebView and WebView2) offers `MediaStreamTrackProcessor`, `VideoEncoder`
   and `AudioEncoder`. Chromium stores `MediaRecorder` output as blobs in its
   browser-process blob storage, which pages blobs to a profile directory
   once their memory passes about 1% of RAM on Android; the app cannot force
   the garbage collection that frees them. WebKit keeps blobs in memory, and
   WebView2 runs InPrivate (`incognito(true)`), where blob storage has no disk
   backing. The app's player plays progressive MP4 from its sample tables
   (`player.js`); a fragmented MP4 has empty tables, so it would not stream
   or seek there.

## Decisions (owner-delegated, standing 2026-11-02)

- **D1 (item 1).** Value rows keep the value and at most three icon-sized
  controls in the box. Status ("Generated", "Saved") and checks ("✓ Visa",
  "Check the number", expiry) move out of the box: on the phone they show as
  a small status chip in the label line above the field; on desktop the tag
  stays in the box, where there is room. The value area shrinks with an
  ellipsis when masked; a revealed value wraps and the box grows (no fixed
  height). "Change" stays a text button. Rejected: icon-only tags (cryptic),
  a caption line under every field (taller form).
- **D2 (item 2).** The live meter gets its own classes (`pwm*`). It is one
  stable element for the whole step: bar segments and texts update in place,
  so the bar animates and nothing jumps. Empty input shows grey segments and
  "Strength shows as you type". A one-line note is always present (short
  texts per level) so the layout height never changes while typing. Same
  component on create, change and recovery (`meter_view` call sites). The
  Generator page's `.meter` stays as it was before plan 0072.
- **D3 (item 3, shape).** Capture runs in the app's own page on every
  platform, with the app's own UI (one capture sheet everywhere): a live
  viewfinder from `getUserMedia`, a shutter, and recording. Rejected: a
  native Android Camera2/MediaRecorder adapter (a second UI and an Android-
  only code path that cannot be tested here) and native desktop capture
  (new media stacks per OS).
- **D4 (no disk).** Nothing captured is written to a file before it is
  encrypted into the vault:
  - Recordings are encoded with WebCodecs (`VideoEncoder`/`AudioEncoder`)
    and the encoded chunks go to Rust as they come, so no recording blob is
    ever created. Chromium engines (Android, Windows) read the tracks with
    `MediaStreamTrackProcessor`; WebKitGTK copies the shown frames through a
    canvas and taps the microphone with an AudioWorklet. (Revised
    2026-11-29: the first version used WebKitGTK's `MediaRecorder`, which
    deadlocked its web process on stop; see the execution log.)
  - Photos come from the live frame drawn on a canvas, encoded as JPEG with
    `toDataURL` (a string, not a blob; the canvas JPEG carries no EXIF, so no
    location or device data).
  - Rust keeps the capture in a sealed scratch buffer: 64 KiB blocks
    encrypted with XChaCha20-Poly1305 under a random key held in locked
    memory (new `qv_crypto::SealedBuffer`), so swap holds only ciphertext.
    Only the block being filled or read is plaintext, in a `SecretBytes`.
  - On save, Rust writes a standard progressive MP4 (moov first) from the
    samples and streams it into `Session::add_attachment`, which encrypts it
    like any attachment. The MP4 is remuxed losslessly, never re-encoded.
- **D5 (formats).** Photo: JPEG. Video: MP4, H.264 with AAC (or Opus where
  the engine has no AAC encoder). Audio: MP4 audio with brand `M4A ` (AAC or
  Opus). All are already in the preview allow-list (0003 §6.4; `sniff` maps
  `M4A ` to audio). Video ≈ 1080p at 5 Mbit/s (≈ 720p at 2.5 Mbit/s when
  the camera gives less), audio 128 kbit/s.
- **D6 (bounds).** Photo ≤ 32 MiB; one recording ≤ 512 MiB (≈ 13 minutes of
  1080p video, many hours of audio). The recording stops itself at the bound
  and says so. Per sample ≤ 8 MiB, codec configuration ≤ 64 KiB, at most one
  video and one audio track, at most 2^21 samples in total (the player's
  bound). Fragmented MP4 input: `ftyp` ≤ 4 KiB, `moov`/`moof`/other boxes
  ≤ 1 MiB, `mdat` ≤ 64 MiB; anything else fails closed.
- **D7 (permissions).** The webview may use the camera or microphone only
  while a capture sheet is open in an unlocked vault, for that sheet's kind
  (photo: camera; video: camera and microphone; audio: microphone). Every
  other media or device request is denied, as today. Linux: the WebKit
  permission handler checks the armed kinds; Windows: Tauri's
  `on_permission_request` (WebView2) does the same; Android: the activity's
  `onPermissionRequest` grants only armed kinds, after Android's runtime
  permission (CAMERA, RECORD_AUDIO) — asked when the sheet first needs it,
  never at startup. That prompt defers background expiry like the QR scan's
  camera prompt (0009 §1.7). The QR scanner itself stays native.
- **D8 (lifecycle).** Closing the sheet, navigating, lock, screen lock and
  sleep end the capture: tracks stop, renderer buffers are dropped and
  overwritten where the page holds them, and Rust drops the sealed buffer.
  Hiding the window or leaving the app stops the camera and microphone at
  once; what was already recorded waits in the review (until a lock), so a
  phone call does not lose a voice memo. A running recording counts as
  activity for the inactivity lock (like a playing preview, 0009 §1.8); an
  idle viewfinder does not.
- **D9 (UX).** Entry points: the item's FILES shelf "Add" tile opens a menu
  (Choose a file, Take a photo, Record a video, Record audio), and the
  Attachments screen gets the same choices as buttons. The capture sheet is a
  full-window dark sheet like the viewer: close at the top left, a "Kept in
  memory" chip, the viewfinder (mirrored for a front camera), a mode switch
  (Photo · Video · Audio), a large shutter (white for a photo, red for
  recording, a stop square while recording), a camera switch when there is
  more than one camera, a red-dot timer and size while recording, and an
  audio level display for audio. Review: the photo itself with Retake and
  Use photo; a recording with its length and size, Discard and Save. The
  name is prefilled ("Photo 2026-11-29 14.05.jpg", local time) and editable.
  Errors say what to do (no camera, access denied, camera busy, not
  supported here).
- **D10 (transport).** Capture data goes to Rust through the one command
  with a binary body (prefix `QVC1`, fixed 48-byte header, raw payload,
  64 KiB per request in total), checked before any copy, never JSON-decoded.
  Each request carries the capture's random 16-byte token and a sequence
  number; a stale token, a gap or a replay is refused.

## Spec basis

| Behaviour | Spec | Notes |
|-----------|------|-------|
| Attachment storage and preview | 0003 §6.1–§6.4 | unchanged; captures become ordinary attachments |
| In-app capture | 0003 §6.5 (new), 0009 §1.9 (new) | step 1 |
| Webview capture permission, binary body | 0008 §4 | amended, step 1 |
| QR camera stays native | 0009 §1.7 | one sentence amended, step 1 |
| Recording counts as activity | 0009 §1.8 Inactivity | amended, step 1 |
| Live meter look | 0010 §4.2 | wording only, step 1 |
| Validation | 0012 §1 "Webview exposure", "Swap/hibernation leaks" | rows' validation text amended, step 1 |

## Design

**Components:** `qv-crypto` (new `SealedBuffer`), `qv-ui-api` (capture
frame, actions, binary request framing), `qv-app` (`capture.rs` session,
`mp4.rs` writer and fragmented-MP4 reader, controller/ops/dispatch/frame,
Linux/Windows permission hooks, Android JNI arm/permission glue), the
Android activity (Kotlin), `qv-ui` (capture sheet, entry points, meter,
editor rows), `assets/capture.js` (media logic), `app.css`.

**Interfaces (sketch):**

```rust
// qv-crypto
pub struct SealedBuffer { /* key: SecretArray<32>, id: [u8;16], blocks, tail: SecretBytes, len */ }
impl SealedBuffer {
    pub const BLOCK: usize = 64 * 1024;
    pub fn new(limit: u64) -> Result<Self, CryptoError>;
    pub fn len(&self) -> u64;
    pub fn push(&mut self, data: &[u8]) -> Result<(), CryptoError>; // LimitExceeded past `limit`
    pub fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), CryptoError>;
}
// nonce = id ‖ block index (LE u64); AAD "qv-sealed-buffer/1"; tamper → Integrity.

// qv-ui-api
pub mod capture {
    pub const MAGIC: [u8; 4] = *b"QVC1";
    pub const HEADER: usize = 48;
    pub struct Header { pub token: [u8; 16], pub seq: u32, pub op: Op, pub track: u8,
        pub flags: u8, pub format: u8, pub time: i64, pub a: u32, pub b: u32 }
    pub enum Op { Live, Begin, Track, Sample, Bytes, End, Fail }
    pub fn is_capture(body: &[u8]) -> bool;
    pub fn decode(body: &[u8]) -> Result<(Header, &[u8]), UiError>;
    pub fn encode(h: &Header, payload: &[u8]) -> Result<Vec<u8>, UiError>; // tests, harness
}
// frame: Shell.capture: Option<Box<CaptureView>> { token, kind, phase, entry_title,
//   error, review: Option<CaptureReview{ duration_ms, bytes, name }>, limit }
// acts: WsAct::{CaptureOpen(Ref, CaptureKind), CaptureMode(CaptureKind),
//   CaptureRetake, CaptureSave, CaptureClose}; WsField::CaptureName

// qv-app
pub(crate) struct Capture { token, kind, entry, phase, seq, scratch: SealedBuffer,
    input: Input /* Photo | Codecs{tracks, samples} | Fragmented(mp4::Reader) */,
    note: Option<&'static str>, started: Instant, tz_minutes: i16 }
pub(crate) fn armed() -> Armed; // platform hooks: camera/microphone bits
mod mp4 { pub struct Track; pub struct Sample; pub fn write(tracks, samples, audio_only) -> Layout;
          pub struct Reader /* incremental fMP4 → Track/Sample */ }
```

**Flow.** `CaptureOpen` (an editable, single-head entry) creates the capture
(phase Starting) and arms the kinds. The page mounts the sheet with the
token; `capture.js` calls `getUserMedia`, shows the stream and reports
`Live` or `Fail`. Shutter: canvas → JPEG → `Begin(jpeg)`, `Bytes`…, `End` →
Review. Record: `Begin(codecs|fmp4)`, then `Track`/`Sample` (Chromium) or
`Bytes` (WebKit), then `End` → Review. `CaptureSave` runs one operation:
it takes the capture's content, builds the MP4 (or passes the JPEG), and
streams it into `add_attachment` (one transaction, 0004 §5). On failure the
content returns to the review with the error; on lock the operation is
cancelled and the content dropped. The sheet closes on success with "Photo
added." / "Video added." / "Recording added.".

**Hostile input.** The body is length-checked (64 KiB) and its header parsed
before any copy; every count, size, offset and timestamp is bounded before
allocation (D6). The fragmented-MP4 reader is a bounded box walker: sizes
are checked against the box and stream limits, unknown or duplicate
required boxes fail, samples must lie inside the `mdat` that follows their
`moof`, and timescales must be non-zero. The JPEG must start with `FF D8 FF`
and sniff as `image/jpeg`. Page-supplied names are ordinary attachment names.

**Secrets.** Capture content is plaintext user data: `SealedBuffer` in Rust,
renderer copies best effort (0008 §4.4). No content, token or name reaches
logs, errors or argv.

**Dependencies:** none new.

## Steps

1. [x] Specs: 0003 §6.5, 0008 §4, 0009 §1.7/§1.8/§1.9, 0010 §4.2, 0012 §1
   rows, changelogs, `specs/README.md` notes.
2. [x] Meter (D2): `pwm` component and CSS; restore the Generator `.meter`.
3. [x] Editor rows (D1): label-line status chip on the phone, shrinking value,
   growing box; check the detail view's fields at phone width.
4. [x] `qv_crypto::SealedBuffer` with tests (round trip across blocks, random
   reads, limit, tamper and block swap → Integrity).
5. [x] `qv-ui-api`: capture framing (+ tests), frame and action types.
6. [x] `qv-app/src/mp4.rs`: progressive writer (avc1/avcC, mp4a/esds,
   Opus/dOps; stts/ctts/stss/stsz/stsc/stco) from WebCodecs samples, audio
   timed by the codec; tests with a recorded WebKitGTK fixture and rejected
   inputs. (Revised: the fragmented reader, copied entries and edit lists
   were dropped with `MediaRecorder`.)
7. [x] `qv-app/src/capture.rs`, controller, ops, dispatch, frame: open, data,
   save, retake, close, lock, bounds, inactivity; workspace tests.
8. [x] Permissions: Linux WebKit (media stream on, armed kinds only; mock
   devices for validation builds), Windows `on_permission_request`, Android
   (manifest, `onPermissionRequest`, runtime permission, background deferral,
   JNI arm).
9. [x] Page: `capture.js`, capture sheet, shelf menu and Attachments buttons,
   CSS; `build.sh` copies the asset.
10. [x] Engine tests under Xvfb with WebKit mock devices: photo, video and
    audio captured into a vault and previewed; a page `getUserMedia` without
    an open capture is refused (boundary harness). Chromium: capability probe
    only (headless Chromium 158 has `MediaStreamTrackProcessor`, H.264
    `VideoEncoder`, `AudioEncoder`); the Android/Windows path awaits device
    checks.
11. [x] Docs: CHANGELOG, ARCHITECTURE §3, WEBKIT.md, qv-app README, plans
    index; gates.

## Follow-ups (owner, 2026-11-29, after the first handoff)

Owner notes: a popover menu near the window's foot is cut off (desktop
screenshot of the FILES "Add" menu); "I'd like to play the recorded thing
before I actually save it"; the files area's "Manage" link is so hidden that
"at first glance it looks like you can't even delete files" — rework that
area for a nice experience; clean up throwaway leftovers from earlier
versions. Design delegated (standing 2026-11-02).

- **D11 Popover placement.** Every `.menu.pop` opens below its control unless
  its scrolling pane (or the window) lacks room there and has more above;
  then it opens above, and a menu taller than either side scrolls. `app.js`
  places it in a mutation observer callback, before the first paint. The
  list's row menus keep `fit_menu`; phone bottom sheets are fixed and left
  alone.
- **D12 Review playback.** The review plays a video or audio recording with
  the app's player controls (play/pause, seek, time, mute, volume; no full
  screen) before Save or Record again. The content streams from the
  capture's sealed memory through the `qvmedia` scheme under a per-review
  random 128-bit token (`/capture/<hex>`, constant-time compare), ranges of
  at most 64 KiB read into protected buffers, exactly like a preview
  (0003 §6.4): Linux plays from renderer memory through `player.js`, the
  Chromium engines fetch ranges. The route is revoked when the review ends
  (record again, save, close, navigation, lock) and holds only a weak
  reference, so a dropped capture cannot be read. A photo's review already
  shows the page's own still.
- **D13 Files shelf.** Each file tile gets an always-visible "More" button
  and opens the same menu on right-click: a header with its name and size,
  Open, Save a copy…, Remove… (danger; the existing confirmation, now naming
  the file). The header shows the count; "Manage" goes. "Choose a file…"
  opens the system file dialog at once where there is one (portal, Windows);
  a typed path (no portal) and Android still use the Files screen, and so
  does Save a copy there, as the viewer already does. The save dialog
  suggests the file's own name from the item page too.
- **D14 Files screen.** Named "Files" like the shelf (menu item, title,
  notices "File added." / "File saved." / "File removed."); rows show the
  file's tone icon, name, type and readable size, with labeled Open, Save a
  copy… and Remove buttons that wrap under the name on a phone. Android's
  two-step save (choose where, then save) stays: chaining it needs a Kotlin
  change that cannot be compiled or run here. The Android instrumentation
  test's labels follow the new wording (unrun here).
- **D15 Cleanup.** `prototypes/tauri-leptos/` (plan 0070 phase A) leaves the
  tree (git history keeps it), with its workspace exclusion, navigation row
  and stale Dioxus comments; ignored local leftovers of the Dioxus builds,
  the 1.0.0 Alpine package and old validation runs under `crates/qv-app/dist/`
  are deleted.

- **D16 Strength at the estimator's ceiling** (owner report, 2026-11-29:
  "I typed like the hugest longest thing … and it says 64 bits"). The Rust
  `zxcvbn` saturates at 2^64 guesses, so "about 64 bits" was a ceiling
  shown as a measurement. `PasswordCheck::at_ceiling` (bits pinned to
  64.0), carried through the meter and frame; the page shows "64+ bits".
  The owner accepted this display fix and asked for the library concern to
  be tracked: spec 0010 OQ1, left open for the owner. Superseded by D17.
- **D17 zxcvbn 3.1.2** (owner report, 2026-11-30: "it still doesn't reach
  the max bar"). Upstream released 3.1.2 on 2026-11-29: `guesses_log10`
  follows the estimate past `u64` saturation and saturated candidates are
  compared by it; arithmetic that could overflow (and panic in debug
  builds) now saturates; chrono is dropped. This is the "upstream fix, then
  an upgrade" path recorded in OQ1, so the cap goes away without choosing
  another library (that question stays the owner's). Dependency change:
  `zxcvbn` =3.1.1 → =3.1.2, which selects `fancy-regex` 0.18.0 → 0.20.2 and
  adds `itertools` 0.15.0 (0.14.0 stays for other crates). Justification:
  same crate and maintainer, a patch release fixing exactly this defect;
  no new crates beyond newer versions of two existing ones. The zxcvbn
  source diff was read (arithmetic only, no new `unsafe`, I/O or build
  script); cargo-vet exemptions are replaced for the new versions, and the
  chrono advisory ignore in `deny.toml` is reworded (nothing enables chrono
  now). `PasswordCheck` takes its bits from `guesses_log10` with no ceiling
  branch; `at_ceiling` becomes `partial` (zxcvbn reads 100 characters; past
  them the page shows "N+ bits"). Labels and verdicts are unchanged: a
  typed password reaches Very strong at 90 bits.
- **D18 Audio review layout** (owner report, 2026-11-30, dump2: "this black
  area around the audio when playing it doesn't look fully right"). Audio
  has no picture, so its stage drops the camera's black for a soft panel
  with the recorder's glow (recording and review). The review has no inner
  card: a large round Play/Pause (`.cap-big.v-play`, the player's only play
  button, Space still presses it), 36 bars resting in an arch (CSS
  `nth-child` heights: the page's CSP has no inline styles) that follow the
  sound while playing (`player.js`, unchanged), then the seek row; the
  length and size in the corner pill, as on the video review.
- **D19 Photo feedback** (owner report on the phone, 2026-11-30: a photo
  "shows as if i'm recording a video for a short time. And ends in 0:00",
  and the camera "keeps moving even though I already pressed the button").
  A photo's bytes pass through `Phase::Recording`; the CSS showed the
  recording badge (timer at 0:00) and the stop-shaped shutter for every
  kind. And the frame taken at the tap stayed hidden until the review while
  `toDataURL` encoded the full-size JPEG on the page thread, so even the
  flash waited and the live view kept moving. Now the drawn frame holds
  over the viewfinder at once (`data-qv-shot` on the still, mirrored like
  the live view), the page paints it and the flash before encoding, and
  the badge and stop shape exclude photos. No Rust or protocol change.
- **D20 Back closes the sheet** (owner, 2026-11-30: "the "go back" button
  should attempt to close the "taking a photo" or whatever other thing, as
  if i clickd the X button"). Android Back is a synthetic Escape sent to
  the focused element; once a tapped control re-rendered, focus sat on the
  body and the sheet's handler never saw it. `app.js` now hands an Escape
  that lands outside the open `aria-modal` dialog to that dialog (or, with
  none, to the app root), for every dialog. The sheet's Escape now does what
  its close button does: a recording or review asks before discarding
  (Escape used to stop a recording instead).

Steps:

12. [x] D11 placement in `app.js` + CSS (also right-edge alignment); the
    shelf menus at the foot open upward.
13. [x] D12: capture review route (Rust), media scheme dispatch, frame
    `src`/`mime`/`bytes`, review player in the sheet, CSS; tests (route
    token, forged and overlong routes, ranges, revocation on record again,
    close, navigation, save and lock) and the engine flow plays the review.
14. [x] D13/D14: frame flag for direct file dialogs, shelf tile menus,
    Files screen rows, naming, confirmation with the name, file icons;
    engine flow removes a file through its menu.
15. [x] D15 cleanup and references.
16. [x] Specs (0003 §6.5, 0008 §4, 0009 §1.8/§1.9), CHANGELOG, gates,
    phone-width and desktop tours.
17. [x] D17: zxcvbn 3.1.2, uncapped bits, `partial`; 0010 §3.2/§4.2/OQ1,
    supply-chain records, CHANGELOG.
18. [x] D18: audio review markup and CSS; 0009 §1.9; CHANGELOG.
19. [x] D19: `capture.js` holds the photo and yields before encoding; CSS
    for the held still and the photo's recording phase; 0009 §1.9.
20. [x] D20: Escape forwarding in `app.js`; the sheet's Escape matches its
    close button; 0009 §1.8 Android shell.

## Test plan

Workspace gates; `qv-ui` Clippy for wasm32 and `build.sh`; `qv-app` Clippy
with `desktop` and `validation`; `RUST_TEST_THREADS=1 cargo test -p qv-app
--features validation` (engine tests); `node --test
crates/qv-app/tests/player.cjs` (the player accepts written MP4s); Android
Clippy (aarch64) and a Windows GNU Clippy. Owner: phone check (camera and
microphone prompts, photo/video/audio, rotation, back/front camera) and a
desktop webcam/microphone check.

## Risks and stop conditions

- Untestable here: Android WebView capture on a real phone (permissions,
  hardware H.264, rotation) and WebView2 on Windows. Recorded as owner checks.
- If WebKitGTK's capture needs anything beyond the documented settings, or
  writes files, record it in WEBKIT.md and stop that platform's path rather
  than work around it.
- Renderer copies of camera frames and encoder output are best effort (0008
  §4.4); `SealedBuffer` covers only Rust's buffer.
- Crypto (new `SealedBuffer`) and secret handling need the fresh-context
  review before release.

## Execution log

- 2026-11-29: Findings 1–3 from code, CSS and engine probes (WebKitGTK
  2.54.2 under Xvfb with mock capture devices; headless Chromium 158).
  Plan written and approved under the standing delegation.
- 2026-11-29 (handoff, usage limit): done and checked: specs (step 1); the
  meter (step 2) and editor rows (step 3), page Clippy clean; `SealedBuffer`
  (4 tests); `qv-ui-api` capture framing; `mp4.rs` writer (golden from real
  WebKitGTK WebCodecs output, `tests/fixtures/capture-webcodecs.bin`;
  ffprobe/ffmpeg decode it; player.cjs plans it); `capture.rs` and its
  controller test; Linux/Windows/Android permission hooks (Android not
  compiled yet); the sheet, entry points, CSS, `capture.js`,
  `capture-worklet.js`. Real engine (Xvfb, WebKit mock devices): boundary
  checks pass; the flow passed photo, audio and video several times.
  Design change from D4: no `MediaRecorder` anywhere. WebKitGTK's deadlocked
  its web process on stop (main thread in `futex_do_wait` 60 s, all
  GStreamer threads waiting); WebKitGTK now encodes canvas frames with
  `VideoEncoder` and AudioWorklet samples with `AudioEncoder`. Audio timing
  comes from the codec (WebKit's AAC chunk timestamps/durations are wrong).
  The fragmented-MP4 reader was removed. Specs 0003 §6.5, 0008 §4 and 0009
  §1.9 still name `MediaRecorder` for WebKitGTK: update them.
  OPEN: the video stage of the flow still sometimes freezes the web process
  after a few seconds of 720p recording with the canvas path too (last run:
  frozen at 0:04, 172 kB), so the cause is not `MediaRecorder` alone. Next:
  catch it with `mon.py`-style per-thread sampling (WebKit main thread
  wchan), try without `WEBKIT_DISABLE_COMPOSITING_MODE`, and check whether the
  visible viewfinder plus canvas copies starve the engine. Also left: remove
  the flow's reliance on luck (stage numbers 90–95), WEBKIT.md W14–W16,
  CHANGELOG, ARCHITECTURE §3, fixtures README, qv-app README, Android and
  Windows Clippy, the release page build, full gates. Found, not fixed: 8
  player.cjs tests fail on the committed tree (they predate plan 0072's
  range fetching); a row click right after "All items" from an item's
  Attachments screen was once lost in the flow. Validation builds gained
  `QV_TEST_CONSOLE` (page console to stdout); flow timeouts are 240/250 s.
- 2026-11-29 (continued): the video freeze follows WebKit's non-compositing
  mode: with compositing on the flow passed six runs of six; with it off it
  froze in three of five, on both the `MediaRecorder` and the canvas path,
  with the same signature (web process main thread in `futex_do_wait`, all
  capture threads waiting). Neither Tauri nor the app turns compositing off.
  Decision (delegated): no workaround; with `WEBKIT_DISABLE_COMPOSITING_MODE`
  disabling compositing, video is not offered and the sheet says why (photo
  and audio stay); the engine tests run with compositing on (WEBKIT.md
  W14). A phone-width tour then showed two real faults, both fixed:
  recording started about 3 s after the tap because WebKit blocks the page
  while it first starts the audio worklet and context, so a quick Stop was
  taken as another Record; and the sheet could report Live from a
  half-finished start, so a tap recorded nothing. Now the encoders, the
  context and the worklet are made during "Opening…" (in parallel with the
  first frame), Live means ready, audio shares its level display's context,
  and a camera that sends no picture is reported instead of a black
  viewfinder. Phone tour: photo, audio and video each start within 0.8 s,
  stop on the tap and save. Also fixed: on the phone the "Saved." notice
  covered the new Add menu (the item pane is its own layer); notices go
  under the pane while a menu is open there. Docs: specs 0008 §4 and 0009
  §1.9 (WebCodecs only, the no-video limit), WEBKIT.md W14–W16, CHANGELOG,
  ARCHITECTURE §3, qv-app README, fixtures README. Checks: fmt, SPDX,
  matrix, workspace Clippy, page Clippy (wasm32), app Clippy (validation,
  desktop), Windows GNU Clippy, Android aarch64 Clippy, engine tests (3/3,
  compositing on), capture/mp4/crypto/api unit tests, player.cjs (the new
  test passes; the 8 older failures remain). Not run: the APK build (Kotlin
  compiled only by Gradle; reviewed by hand), a real webcam and microphone,
  WebView2 on Windows, Android WebView on the phone.
- 2026-11-29 (final checks): workspace `cargo test --locked` 1132 passed,
  0 failed; optimized page build (`build.sh`) passes; final phone-width tour
  with that page: photo, audio and video each start at once, stop and save,
  and the Add menu opened after a save shows whole above the notice.
  Owner actions: commit; build the APK and check on the phone (camera and
  microphone prompts, the three kinds, phone held upright and sideways for
  video, back and front camera, Back on the sheet, a Kotlin compile is part
  of that build); a desktop check with a real webcam and microphone; a
  Windows check (WebView2 permission event); the fresh-context review
  (`SealedBuffer`, capture transport and permissions).
- 2026-11-29 (follow-ups D11–D15): Popover placement in `app.js`
  (`fitPop`: above when no room below, right-aligned near the pane's right
  edge, scrolling when neither fits). Review playback: `capture::Content`
  shared by `Arc`, a `Route` static (random token, constant-time compare,
  weak reference, revoked by record again, close, navigation, lock and
  drop; kept while saving so the player does not flicker), `media.rs`
  serves `/capture/`; the sheet uses the viewer's player (Linux
  `data-qv-src`, which needs the byte size: the first tour showed 0:00
  until `data-qv-size` was passed). Files: per-tile menus with header,
  Open, Save a copy…, Remove… (confirmation names the file, "Remove"),
  right-click and long press; count chip; direct system dialogs where
  available; Files screen rows in a size container (beside, under the
  name, or three across); Image/Music/Video/Download icons; "File"
  wording, with the Android instrumentation test's labels updated (not
  run). Cleanup: `prototypes/tauri-leptos/` deleted from the working tree
  (`.git` is read-only here, so the owner's commit records the deletion),
  references updated; ignored Dioxus caches and old validation output under
  `crates/qv-app/dist/` deleted (about 4.6 GB).
  Tours (WebKitGTK, mock devices): desktop 1100×620 and 1280×800, phone
  390×844: audio and video play in the review, menus open upward near the
  foot and align right in the last column, the removal confirmation names
  the file, the Files screen at each width. A phone bottom sheet seemed to
  overlap the tab bar; measured, that is the validation build's result
  strip under the app (fixture builds only).
  Checks: SPDX, fmt, matrix, workspace Clippy, app Clippy (desktop,
  validation), page Clippy (wasm32), Windows GNU and Android aarch64 Clippy
  of `qv-app`, `build.sh`, engine tests 3/3 (new stages 96 review playback,
  97 file menu removal), capture and media unit tests.
  Workspace `cargo test --locked`: 1132 passed, 0 failed. After that,
  `capture.js` pauses a reviewed recording when the window hides (a
  syntax-checked one-line change); its engine rerun was stopped at the
  owner's request ("the github will run these tests"), so CI covers it.
- 2026-11-29 (D16): `at_ceiling` in `qv_core::PasswordCheck`, `meter::Meter`
  and `StrengthMeter`; the meter reads "64+ bits" at the ceiling; 0010
  §3.2/§4.2 and OQ1; CHANGELOG. Light checks only (owner: CI runs the
  suites): fmt, SPDX, filtered `strength` and `meter::` tests, Clippy for
  `qv-core`/`qv-cli`, `qv-app` (desktop) and `qv-ui` (wasm32).
- 2026-11-30 (D17, D18): zxcvbn 3.1.2 (Cargo.toml pin, Cargo.lock,
  `supply-chain/config.toml`, `deny.toml` reason); `qv_core::password_strength`
  uses the uncapped magnitude, `partial` replaces `at_ceiling` through the
  meter, frame and page; tests: the 24-character string rates Strong above
  70 bits, the 32-character one Very strong, 101 characters are partial.
  Audio review redesigned (`capture.rs` `playback`, `app.css`); checked as a
  static mock in headless Chromium at 1184×977 and 390 px (paused and
  playing). Light checks only (owner: CI runs the suites and deny/vet):
  see the handoff for the exact list.
- 2026-11-30 (APK): `build-android.sh` refused the first APK with the
  capture permissions ("Unexpected requested permission"): steps 1–16 added
  `RECORD_AUDIO` and `MODIFY_AUDIO_SETTINGS` to the manifest but not to the
  script's allow-list. Both are now allowed (capture sheet only), and the
  microphone joins the camera features that must stay optional. Debug APK
  and instrumentation APK built (`dist/quickvault-debug.apk`); not installed
  and not run on the phone.
- 2026-11-30 (D19): `capture.js` (`capShoot`, `capUnshoot`, `capSync`,
  teardown) and `app.css`; `node --check` on `capture.js`. Not run: the
  engine flow (CI runs it) and a phone check before the owner's.
- 2026-11-30 (D19): dev APK rebuilt with the fix and installed on the
  owner's phone as `org.quickvault.app.dev` (data kept); the owner's check
  is pending.
- 2026-11-30 (D20): `app.js` keydown forwarder, `capture.rs` Escape branch;
  `node --check`, wasm Clippy for `qv-ui`, `build.sh`.
- 2026-11-30 (D20): dev APK rebuilt and installed on the owner's phone
  (data kept); the owner's check is pending.
