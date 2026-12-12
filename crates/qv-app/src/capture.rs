// SPDX-License-Identifier: AGPL-3.0-or-later

//! In-app capture (0003 §6.5, 0009 §1.9; plan 0075): a photo, video or audio
//! recording taken in the app's own page and added to an item.
//!
//! The page's capture script sends what the engine produces as it is
//! produced (`qv_ui_api::capture`): a JPEG, or WebCodecs samples. Nothing is
//! written to a file. The content is kept in a [`SealedBuffer`] (0008 §1.2)
//! and, for recordings, described by MP4 sample tables (`mp4`). Saving streams the finished file
//! into the vault as an ordinary attachment. Before that, the review plays a
//! recording through the media scheme from the same sealed memory (its
//! route below). Dropping the capture (close, navigation, lock) wipes it,
//! revokes that route and disarms the camera and microphone.
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Instant;

use ctutils::CtEq;
use qv_core::{CryptoError, EntryHandle, SEALED_BLOCK, SealedBuffer, SecretBytes};
use zeroize::Zeroizing;

use crate::controller::{AppError, Controller};
use crate::mp4;

/// The camera (a photo, a video).
pub const CAMERA: u8 = 1;
/// The microphone (a video, audio).
pub const MICROPHONE: u8 = 2;
/// Largest photo (0003 §6.5).
pub(crate) const PHOTO_MAX: u64 = 32 << 20;
/// Largest recording (0003 §6.5).
pub(crate) const RECORDING_MAX: u64 = 512 << 20;

/// What a capture takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A JPEG photo.
    Photo,
    /// An MP4 video.
    Video,
    /// MP4 audio.
    Audio,
}

impl Kind {
    /// The devices the webview may use for it.
    pub fn devices(self) -> u8 {
        match self {
            Self::Photo => CAMERA,
            Self::Video => CAMERA | MICROPHONE,
            Self::Audio => MICROPHONE,
        }
    }
    /// The size bound.
    pub(crate) fn limit(self) -> u64 {
        match self {
            Self::Photo => PHOTO_MAX,
            Self::Video | Self::Audio => RECORDING_MAX,
        }
    }
    fn noun(self) -> &'static str {
        match self {
            Self::Photo => "Photo",
            Self::Video => "Video",
            Self::Audio => "Recording",
        }
    }
    fn extension(self) -> &'static str {
        match self {
            Self::Photo => "jpg",
            Self::Video => "mp4",
            Self::Audio => "m4a",
        }
    }
    pub(crate) fn mime(self) -> &'static str {
        match self {
            Self::Photo => "image/jpeg",
            Self::Video => "video/mp4",
            Self::Audio => "audio/mp4",
        }
    }
    pub(crate) fn added(self) -> &'static str {
        match self {
            Self::Photo => "Photo added.",
            Self::Video => "Video added.",
            Self::Audio => "Recording added.",
        }
    }
}

/// Where a capture is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Asking for the camera or microphone.
    Starting,
    /// Live, nothing taken yet.
    Live,
    /// Recording, or taking the photo.
    Recording,
    /// Taken: save or discard.
    Review,
    /// Saving into the vault.
    Saving,
}

// ---- Video under WebKitGTK without compositing -------------------------------

/// Why video is not offered with WebKitGTK's compositing off (WEBKIT.md W14).
const NO_VIDEO: &str = "Video recording isn't available while WebKit's compositing is turned off (WEBKIT_DISABLE_COMPOSITING_MODE): the engine can freeze. Photos and audio still work.";

/// Whether `WEBKIT_DISABLE_COMPOSITING_MODE` turns compositing off, as
/// WebKitGTK reads it (any value but "0").
fn compositing_off(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v != "0")
}

/// WebKitGTK without compositing can deadlock its web process while a
/// live camera is shown and its frames are read (WEBKIT.md W14), so video
/// is not recorded there.
fn video_blocked() -> bool {
    cfg!(target_os = "linux")
        && compositing_off(std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").as_deref())
}

// ---- Which devices the webview may use --------------------------------------

/// The open capture's serial and devices. Platform permission hooks grant
/// only these (0008 §4); everything else is denied.
static ARMED: Mutex<(u64, u8)> = Mutex::new((0, 0));
static SERIAL: AtomicU64 = AtomicU64::new(1);

/// The devices the webview may use now.
pub fn armed() -> u8 {
    ARMED.lock().map(|a| a.1).unwrap_or(0)
}

fn arm(serial: u64, devices: u8) {
    if let Ok(mut a) = ARMED.lock() {
        *a = (serial, devices);
    }
    platform_arm(devices);
}

fn disarm(serial: u64) {
    let changed = ARMED
        .lock()
        .map(|mut a| {
            let mine = a.0 == serial && a.1 != 0;
            if a.0 == serial {
                a.1 = 0;
            }
            mine
        })
        .unwrap_or(false);
    if changed {
        platform_arm(0);
    }
}

/// Tells the platform's own permission layer (Android's activity).
fn platform_arm(devices: u8) {
    #[cfg(all(feature = "ui", target_os = "android"))]
    crate::android::capture_arm(devices);
    #[cfg(not(all(feature = "ui", target_os = "android")))]
    let _ = devices;
}

// ---- The capture ------------------------------------------------------------

/// What a recording is being sent as.
enum Input {
    Jpeg,
    Codecs {
        encoded: Box<mp4::Encoded>,
        piece: Option<Piece>,
    },
}

/// A sample arriving in pieces.
struct Piece {
    track: u8,
    pts: i64,
    key: bool,
    size: u32,
    offset: u64,
    got: u32,
    /// Its first bytes (an Opus packet's duration is there).
    head: [u8; 2],
    head_len: usize,
}

/// A finished capture's file: the MP4 header (none for a photo), then the
/// sealed content.
pub(crate) struct Content {
    header: Zeroizing<Vec<u8>>,
    data: SealedBuffer,
}

impl Content {
    /// The file's size.
    fn len(&self) -> u64 {
        self.header.len() as u64 + self.data.len()
    }

    /// Fills `out` with the file's bytes at `offset`. `Err` past the end or
    /// for a block that fails to open (then `out` is wiped).
    fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<(), CryptoError> {
        let end = offset
            .checked_add(out.len() as u64)
            .ok_or(CryptoError::LimitExceeded)?;
        if end > self.len() {
            return Err(CryptoError::LimitExceeded);
        }
        let head = self.header.len() as u64;
        let mut done = 0;
        if offset < head {
            // Below `head`, so both are usizes.
            let from = offset as usize;
            done = out.len().min(self.header.len() - from);
            out[..done].copy_from_slice(&self.header[from..from + done]);
        }
        if done < out.len() {
            let at = offset + done as u64 - head;
            self.data.read(at, &mut out[done..])?;
        }
        Ok(())
    }
}

/// A finished capture, ready to save.
pub(crate) struct Ready {
    content: Arc<Content>,
}

impl Ready {
    /// The file's size.
    pub(crate) fn len(&self) -> u64 {
        self.content.len()
    }
    /// The file, for `add_attachment`.
    pub(crate) fn source(self) -> Source {
        Source {
            content: self.content,
            at: 0,
        }
    }
}

/// Reads a finished capture: the header, then the content block by block,
/// each block opened once into a locked buffer.
pub(crate) struct Source {
    content: Arc<Content>,
    at: u64,
}

impl Source {
    /// Back to [`Ready`] (a failed save keeps the capture).
    pub(crate) fn into_ready(self) -> Ready {
        Ready {
            content: self.content,
        }
    }
}

impl Read for Source {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let head = self.content.header.len() as u64;
        let left = self.content.len() - self.at;
        // Up to the header's end, then up to a block's end.
        let edge = if self.at < head {
            head - self.at
        } else {
            SEALED_BLOCK as u64 - (self.at - head) % SEALED_BLOCK as u64
        };
        let n = (out.len() as u64).min(left).min(edge) as usize;
        if n > 0 {
            self.content
                .read_at(self.at, &mut out[..n])
                .map_err(|_| std::io::Error::other("sealed capture"))?;
        }
        self.at += n as u64;
        Ok(n)
    }
}

/// The review's playback route (0003 §6.5, 0009 §1.9; plan 0075 D12): a
/// finished recording plays through the media scheme like a preview
/// (0003 §6.4), at `/capture/<token>` under a random token of its own. It
/// holds the content weakly, so a dropped capture cannot be read, and it is
/// revoked when the review ends.
struct Route {
    serial: u64,
    token: SecretBytes,
    mime: &'static str,
    content: Weak<Content>,
}
static ROUTE: Mutex<Option<Route>> = Mutex::new(None);

/// The route's path prefix.
const ROUTE_PREFIX: &str = "/capture/";

/// The reviewed content a route path names, if it is still live.
fn routed(path: &str) -> Option<(&'static str, Arc<Content>)> {
    let hex = path.strip_prefix(ROUTE_PREFIX)?;
    if hex.len() != 32 {
        return None;
    }
    let digit = |b| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    let mut token = SecretBytes::zeroed(16);
    for (out, pair) in token
        .expose_secret_mut()
        .iter_mut()
        .zip(hex.as_bytes().as_chunks::<2>().0)
    {
        *out = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    let route = ROUTE.lock().unwrap_or_else(PoisonError::into_inner);
    let route = route.as_ref()?;
    if !token
        .expose_secret()
        .ct_eq(route.token.expose_secret())
        .to_bool()
    {
        return None;
    }
    Some((route.mime, route.content.upgrade()?))
}

/// The reviewed recording's type and size, for the media scheme.
#[cfg(any(test, feature = "desktop"))]
pub(crate) fn describe(path: &str) -> Option<(&'static str, u64)> {
    let (mime, content) = routed(path)?;
    Some((mime, content.len()))
}

/// One range of the reviewed recording, at most 64 KiB (as a preview's),
/// read into a protected buffer for one scheme response. `None` once the
/// review has ended.
#[cfg(any(test, feature = "desktop"))]
pub(crate) fn read(path: &str, offset: u64, length: usize) -> Option<SecretBytes> {
    if length > crate::preview::RANGE_MAX {
        return None;
    }
    let (_, content) = routed(path)?;
    let mut out = SecretBytes::zeroed(length);
    content.read_at(offset, out.expose_secret_mut()).ok()?;
    Some(out)
}

/// Where a capture is saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CaptureTo {
    /// An attachment of this item (0003 §6.5).
    Entry(EntryHandle),
    /// A new file in this Files folder, `None` the top level (0016 §6.3).
    Files(Option<EntryHandle>),
}

/// An open capture sheet.
pub(crate) struct Capture {
    pub(crate) token: [u8; 16],
    serial: u64,
    pub(crate) kind: Kind,
    pub(crate) to: CaptureTo,
    /// The item's or folder's title, for the sheet.
    pub(crate) title: Zeroizing<String>,
    pub(crate) phase: Phase,
    seq: u32,
    recording: Option<(Input, SealedBuffer)>,
    pub(crate) ready: Option<Ready>,
    /// The review's playback address (a recording under review).
    pub(crate) review_src: Option<Zeroizing<String>>,
    /// What happened, for the sheet.
    pub(crate) note: Option<&'static str>,
    /// The note is a failure: nothing is live.
    pub(crate) failed: bool,
    /// The recording's length in milliseconds.
    pub(crate) length_ms: u64,
    /// The finished file's size.
    pub(crate) size: u64,
    /// The name it is saved under unless the user types another.
    pub(crate) default_name: String,
    /// Local time's offset from UTC, in minutes.
    tz: i64,
}

impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Capture(<redacted>)")
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.unpublish();
        disarm(self.serial);
    }
}

/// Why the capture's input was refused, for the reply.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Refusal {
    /// No such capture, or not now.
    Stale,
    /// The size bound is reached: stop recording.
    Full,
    /// Malformed input; the recording is discarded.
    Broken,
}

impl From<mp4::Mp4Error> for Refusal {
    fn from(e: mp4::Mp4Error) -> Self {
        match e {
            mp4::Mp4Error::TooLarge => Self::Full,
            mp4::Mp4Error::Malformed => Self::Broken,
        }
    }
}

const BROKEN: &str = "The recording could not be read. Try again.";
const EMPTY: &str = "Nothing was recorded. Try again.";
const HIDDEN: &str = "Recording stopped when QuickVault was hidden.";
const FULL_PHOTO: &str = "The photo is larger than 32 MB.";
const FULL_RECORDING: &str = "Recording stopped at the 512 MB limit.";

/// Why the camera or microphone failed (`qv_ui_api::capture::Failure`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Failure {
    Denied,
    NoDevice,
    Busy,
    Unsupported,
    Interrupted,
    Other,
}

impl Failure {
    fn of(code: u8) -> Self {
        match code {
            1 => Self::Denied,
            2 => Self::NoDevice,
            3 => Self::Busy,
            4 => Self::Unsupported,
            5 => Self::Interrupted,
            _ => Self::Other,
        }
    }
    /// What the sheet says, and what to do.
    fn note(self, kind: Kind) -> &'static str {
        match (self, kind) {
            (Self::Denied, Kind::Photo) => {
                "QuickVault can't use the camera. Allow camera access in the system settings, then try again."
            }
            (Self::Denied, Kind::Video) => {
                "QuickVault can't use the camera and microphone. Allow access in the system settings, then try again."
            }
            (Self::Denied, Kind::Audio) => {
                "QuickVault can't use the microphone. Allow microphone access in the system settings, then try again."
            }
            (Self::NoDevice, Kind::Photo) => "No camera was found.",
            (Self::NoDevice, Kind::Video) => "No camera or microphone was found.",
            (Self::NoDevice, Kind::Audio) => "No microphone was found.",
            (Self::Busy, Kind::Audio) => {
                "The microphone is in use by another app. Close it, then try again."
            }
            (Self::Busy, _) => "The camera is in use by another app. Close it, then try again.",
            (Self::Unsupported, Kind::Photo) => {
                "This system's web engine can't use the camera. You can still add a file."
            }
            (Self::Unsupported, _) => {
                "This system's web engine can't record here. You can still add a file."
            }
            (Self::Interrupted, Kind::Audio) => "The microphone stopped. Try again.",
            (Self::Interrupted, _) => "The camera isn't sending a picture. Try again.",
            (Self::Other, _) => "The camera or microphone couldn't start. Try again.",
        }
    }
}

/// One decoded capture body (`qv_ui_api::capture`), independent of the UI
/// crate.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    pub(crate) seq: u32,
    pub(crate) op: Op,
    pub(crate) track: u8,
    pub(crate) flags: u8,
    pub(crate) format: u8,
    pub(crate) time: i64,
    pub(crate) a: u32,
    pub(crate) b: u32,
}

/// Capture body operations (`qv_ui_api::capture::Op`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Op {
    Live,
    Begin,
    Track,
    Sample,
    Bytes,
    End,
    Fail,
}

/// `qv_ui_api::capture::flags`.
pub(crate) mod flags {
    pub(crate) const KEY: u8 = 1;
    pub(crate) const FIRST: u8 = 2;
    pub(crate) const LAST: u8 = 4;
    pub(crate) const HIDDEN: u8 = 8;
}

/// "2026-11-29 14.05" in local time (`tz` minutes from UTC).
fn local_stamp(tz: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let utc = crate::views::date(qv_core::Timestamp(now + tz * 60_000));
    utc.trim_end_matches(" UTC").replace(':', ".")
}

impl Capture {
    /// A new sheet saving `to` an item or folder; arms the devices for `kind`.
    pub(crate) fn open(
        kind: Kind,
        to: CaptureTo,
        title: Zeroizing<String>,
    ) -> Result<Self, AppError> {
        let mut token = [0u8; 16];
        getrandom::fill(&mut token).map_err(|_| AppError::Unavailable)?;
        let serial = SERIAL.fetch_add(1, Ordering::SeqCst);
        let mut capture = Self {
            token,
            serial,
            kind,
            to,
            title,
            phase: Phase::Starting,
            seq: 0,
            recording: None,
            ready: None,
            review_src: None,
            note: None,
            failed: false,
            length_ms: 0,
            size: 0,
            default_name: String::new(),
            tz: 0,
        };
        capture.arm_for(kind);
        Ok(capture)
    }

    /// Arms the devices for `kind`, or says why it cannot be taken here.
    fn arm_for(&mut self, kind: Kind) {
        if kind == Kind::Video && video_blocked() {
            disarm(self.serial);
            self.failed = true;
            self.note = Some(NO_VIDEO);
        } else {
            arm(self.serial, kind.devices());
        }
    }

    /// Whether `token` names this capture (constant time).
    pub(crate) fn is(&self, token: &[u8; 16]) -> bool {
        self.token[..].ct_eq(&token[..]).to_bool()
    }

    /// Another kind, before anything is taken.
    pub(crate) fn set_kind(&mut self, kind: Kind) -> Result<(), AppError> {
        if !matches!(self.phase, Phase::Starting | Phase::Live) {
            return Err(AppError::InvalidInput);
        }
        if kind != self.kind {
            self.kind = kind;
            self.phase = Phase::Starting;
            self.note = None;
            self.failed = false;
            self.arm_for(kind);
        }
        Ok(())
    }

    /// Discard what was taken and go back to the viewfinder.
    pub(crate) fn retake(&mut self) -> Result<(), AppError> {
        if !matches!(self.phase, Phase::Review | Phase::Starting | Phase::Live) {
            return Err(AppError::InvalidInput);
        }
        self.unpublish();
        self.ready = None;
        self.recording = None;
        self.phase = Phase::Starting;
        self.note = None;
        self.failed = false;
        self.arm_for(self.kind);
        Ok(())
    }

    /// Takes the finished capture for saving.
    pub(crate) fn take_ready(&mut self) -> Option<Ready> {
        if self.phase != Phase::Review {
            return None;
        }
        // The review keeps playing while it saves: the route ends with the
        // capture once saved, and a failed save returns to the review.
        let ready = self.ready.take()?;
        self.phase = Phase::Saving;
        Some(ready)
    }

    /// A failed save: back to the review with the same content.
    pub(crate) fn restore(&mut self, ready: Ready) {
        if self.phase == Phase::Saving {
            self.ready = Some(ready);
            self.phase = Phase::Review;
        }
    }

    /// Opens the review's playback route for a recording (not a photo: its
    /// review shows the page's own still). Without a random token there is
    /// no playback, and the review still saves.
    fn publish(&mut self, ready: &Ready) {
        self.unpublish();
        if self.kind == Kind::Photo {
            return;
        }
        let Ok(token) = SecretBytes::random(16) else {
            return;
        };
        let mut route = Zeroizing::new(String::with_capacity(41));
        route.push_str(ROUTE_PREFIX);
        for byte in token.expose_secret() {
            route.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
            route.push(char::from(b"0123456789abcdef"[usize::from(byte & 15)]));
        }
        #[cfg(feature = "desktop")]
        let route = crate::bridge::media::url(&route);
        *ROUTE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Route {
            serial: self.serial,
            token,
            mime: self.kind.mime(),
            content: Arc::downgrade(&ready.content),
        });
        self.review_src = Some(route);
    }

    /// Revokes this capture's playback route.
    fn unpublish(&mut self) {
        self.review_src = None;
        let mut route = ROUTE.lock().unwrap_or_else(PoisonError::into_inner);
        if route.as_ref().is_some_and(|r| r.serial == self.serial) {
            *route = None;
        }
    }

    fn abort(&mut self, note: &'static str) -> Refusal {
        self.unpublish();
        self.recording = None;
        self.ready = None;
        self.phase = Phase::Starting;
        self.note = Some(note);
        Refusal::Broken
    }

    /// One capture body. `Ok(true)` when the sheet changes.
    pub(crate) fn input(&mut self, h: &Body, payload: &[u8]) -> Result<bool, Refusal> {
        if h.seq != self.seq {
            return Err(self.abort(BROKEN));
        }
        self.seq = self.seq.wrapping_add(1);
        match h.op {
            Op::Live => {
                if !matches!(self.phase, Phase::Starting | Phase::Live)
                    || self.note == Some(NO_VIDEO)
                {
                    return Ok(false);
                }
                let changed = self.phase != Phase::Live || self.failed;
                self.phase = Phase::Live;
                self.failed = false;
                Ok(changed)
            }
            Op::Fail => {
                let failure = Failure::of(h.format);
                if matches!(self.phase, Phase::Review | Phase::Saving) {
                    return Ok(false);
                }
                self.recording = None;
                self.phase = Phase::Starting;
                self.failed = true;
                self.note = Some(failure.note(self.kind));
                Ok(true)
            }
            Op::Begin => {
                if self.phase != Phase::Live || self.recording.is_some() {
                    return Err(self.abort(BROKEN));
                }
                let input = match (h.format, self.kind) {
                    (1, Kind::Photo) => Input::Jpeg,
                    (2, Kind::Video | Kind::Audio) => Input::Codecs {
                        encoded: Box::default(),
                        piece: None,
                    },
                    _ => return Err(self.abort(BROKEN)),
                };
                let data = SealedBuffer::new(self.kind.limit()).map_err(|_| self.abort(BROKEN))?;
                self.tz = (i64::from(h.a) - 1440).clamp(-1440, 1440);
                self.recording = Some((input, data));
                self.phase = Phase::Recording;
                self.note = None;
                Ok(true)
            }
            Op::Track | Op::Sample | Op::Bytes => {
                if self.phase != Phase::Recording {
                    return Err(Refusal::Stale);
                }
                match self.data(h, payload) {
                    Ok(()) => Ok(false),
                    Err(Refusal::Full) => {
                        self.note = Some(if self.kind == Kind::Photo {
                            FULL_PHOTO
                        } else {
                            FULL_RECORDING
                        });
                        Err(Refusal::Full)
                    }
                    Err(_) => Err(self.abort(BROKEN)),
                }
            }
            Op::End => {
                if self.phase != Phase::Recording {
                    return Err(Refusal::Stale);
                }
                if h.flags & flags::HIDDEN != 0 && self.note.is_none() {
                    self.note = Some(HIDDEN);
                }
                match self.finish() {
                    Ok(()) => Ok(true),
                    Err(note) => {
                        // Nothing usable: back to the viewfinder.
                        self.recording = None;
                        self.phase = Phase::Live;
                        self.note = Some(note);
                        Ok(true)
                    }
                }
            }
        }
    }

    fn data(&mut self, h: &Body, payload: &[u8]) -> Result<(), Refusal> {
        let Some((input, data)) = self.recording.as_mut() else {
            return Err(Refusal::Broken);
        };
        let full = |e: CryptoError| match e {
            CryptoError::LimitExceeded => Refusal::Full,
            _ => Refusal::Broken,
        };
        match (h.op, input) {
            (Op::Bytes, Input::Jpeg) => data.push(payload).map_err(full),
            (Op::Track, Input::Codecs { encoded, .. }) => {
                let config = payload.to_vec();
                let entry = match h.format {
                    1 => mp4::Entry::H264 {
                        width: u16::try_from(h.a).map_err(|_| Refusal::Broken)?,
                        height: u16::try_from(h.b).map_err(|_| Refusal::Broken)?,
                        avcc: config,
                    },
                    2 => mp4::Entry::Aac {
                        rate: h.a,
                        channels: u16::try_from(h.b).map_err(|_| Refusal::Broken)?,
                        asc: config,
                    },
                    3 => mp4::opus_entry(
                        &config,
                        u16::try_from(h.b).map_err(|_| Refusal::Broken)?,
                        h.a,
                    )
                    .map_err(|_| Refusal::Broken)?,
                    _ => return Err(Refusal::Broken),
                };
                // A video has a video track and may have sound; audio has only sound.
                let allowed = match self.kind {
                    Kind::Video => h.track <= 1,
                    Kind::Audio => h.track == 1,
                    Kind::Photo => false,
                };
                if !allowed {
                    return Err(Refusal::Broken);
                }
                encoded.track(h.track, entry).map_err(|_| Refusal::Broken)
            }
            (Op::Sample, Input::Codecs { encoded, piece }) => {
                if h.flags & flags::FIRST != 0 {
                    if piece.is_some() || !encoded.has(h.track) || h.a == 0 || h.a > mp4::MAX_SAMPLE
                    {
                        return Err(Refusal::Broken);
                    }
                    let mut head = [0u8; 2];
                    let head_len = payload.len().min(2);
                    head[..head_len].copy_from_slice(&payload[..head_len]);
                    *piece = Some(Piece {
                        track: h.track,
                        pts: h.time,
                        key: h.flags & flags::KEY != 0,
                        size: h.a,
                        offset: data.len(),
                        got: 0,
                        head,
                        head_len,
                    });
                }
                let Some(p) = piece.as_mut() else {
                    return Err(Refusal::Broken);
                };
                let got = u32::try_from(payload.len())
                    .ok()
                    .and_then(|n| p.got.checked_add(n))
                    .filter(|&n| n <= p.size)
                    .ok_or(Refusal::Broken)?;
                if p.track != h.track {
                    return Err(Refusal::Broken);
                }
                data.push(payload).map_err(full)?;
                p.got = got;
                if h.flags & flags::LAST != 0 {
                    if p.got != p.size {
                        return Err(Refusal::Broken);
                    }
                    let p = piece.take().ok_or(Refusal::Broken)?;
                    encoded
                        .sample(
                            p.track,
                            p.pts,
                            p.offset,
                            p.size,
                            p.key,
                            &p.head[..p.head_len],
                        )
                        .map_err(Refusal::from)?;
                }
                Ok(())
            }
            _ => Err(Refusal::Broken),
        }
    }

    /// Builds the finished file from what arrived; a cut-off last sample or
    /// fragment is left out.
    fn finish(&mut self) -> Result<(), &'static str> {
        let (input, data) = self.recording.take().ok_or(BROKEN)?;
        let header = match input {
            Input::Jpeg => {
                let mut head = [0u8; 64];
                let n = (data.len() as usize).min(head.len());
                if n < 4 || data.read(0, &mut head[..n]).is_err() {
                    return Err(EMPTY);
                }
                if crate::preview::sniff(&head[..n]) != (crate::preview::Kind::Image, "image/jpeg")
                {
                    return Err(BROKEN);
                }
                Vec::new()
            }
            Input::Codecs { encoded, .. } => {
                let tracks = encoded.finish().map_err(|_| EMPTY)?;
                self.timed(&tracks)?;
                mp4::header(&tracks, data.len()).map_err(|_| BROKEN)?
            }
        };
        self.default_name = format!(
            "{} {}.{}",
            self.kind.noun(),
            local_stamp(self.tz),
            self.kind.extension()
        );
        let ready = Ready {
            content: Arc::new(Content {
                header: Zeroizing::new(header),
                data,
            }),
        };
        self.size = ready.len();
        self.publish(&ready);
        self.ready = Some(ready);
        self.phase = Phase::Review;
        Ok(())
    }

    /// Checks a recording's tracks against its kind and notes its length.
    fn timed(&mut self, tracks: &[mp4::Track]) -> Result<(), &'static str> {
        let video = tracks.iter().any(|t| t.handler == mp4::Handler::Video);
        if video != (self.kind == Kind::Video) {
            return Err(BROKEN);
        }
        self.length_ms = tracks
            .iter()
            .map(|t| {
                let ticks: u64 = t.samples.iter().map(|s| u64::from(s.duration)).sum();
                ticks.saturating_mul(1000) / u64::from(t.timescale.max(1))
            })
            .max()
            .unwrap_or(0);
        Ok(())
    }
}

impl Controller {
    /// One capture body from the page (0008 §4): only for the open capture
    /// of the current unlocked session, by its token. A running recording
    /// counts as activity (0009 §1.8).
    /// `Ok(true)` when the sheet changed.
    pub(crate) fn capture_input(
        &self,
        token: &[u8; 16],
        body: &Body,
        payload: &[u8],
    ) -> Result<bool, Refusal> {
        let mut s = self.state();
        if s.phase != crate::controller::Phase::Unlocked {
            return Err(Refusal::Stale);
        }
        let Some(capture) = s
            .workspace
            .as_mut()
            .and_then(|ws| ws.capture.as_mut())
            .filter(|c| c.is(token))
        else {
            return Err(Refusal::Stale);
        };
        let result = capture.input(body, payload);
        let recording = capture.phase == Phase::Recording;
        let changed = !matches!(result, Ok(false));
        if recording {
            s.active = Instant::now();
        }
        if changed {
            s.revision = s.revision.wrapping_add(1);
        }
        result
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;

#[cfg(test)]
mod limits {
    use super::compositing_off;
    use std::ffi::OsStr;

    #[test]
    fn video_is_held_back_only_when_compositing_is_off() {
        assert!(!compositing_off(None));
        assert!(!compositing_off(Some(OsStr::new("0"))));
        assert!(compositing_off(Some(OsStr::new("1"))));
        assert!(compositing_off(Some(OsStr::new(""))));
    }
}
