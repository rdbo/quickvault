// SPDX-License-Identifier: AGPL-3.0-or-later

//! In-app attachment previews (0003 §6.4, 0009 §1.8; plan 0044).
//!
//! Explicit previews verify the whole hash through bounded protected buffers,
//! then serve individually authenticated ranges from the exact unlocked session.
//! No whole media attachment or plaintext response vector is retained. Sources
//! revoke on close/navigation/lock; kernel and decoder copies remain best effort.
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use qv_core::SecretBytes;
use zeroize::Zeroizing;

use crate::controller::AppError;

/// What a preview can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// PNG, JPEG, GIF or WebP.
    Image,
    /// MP3, Ogg, WAV, FLAC or MP4 audio.
    Audio,
    /// MP4 or WebM video.
    Video,
    /// UTF-8 text.
    Text,
    /// A PDF, rendered page by page in Rust (plan 0086).
    Pdf,
    /// A ZIP or TAR archive or a compressed file, listed as folders
    /// (plan 0089).
    Archive,
    /// Anything else: offer only "Save a copy".
    Unsupported,
}

/// Text larger than this is not previewed as text.
pub const TEXT_MAX: usize = 2 * 1024 * 1024;
/// At most this much text is shown; the rest is noted as cut.
pub const TEXT_SHOWN: usize = 1024 * 1024;

/// Identifies content from its leading bytes. Only the listed signatures are
/// rendered; SVG, HTML and scripts are never anything but
/// [`Kind::Unsupported`] (text that looks like markup still renders as text).
/// PDFs are never shown by the engine: Rust renders their pages (plan 0086).
pub fn sniff(b: &[u8]) -> (Kind, &'static str) {
    let at = |i: usize, sig: &[u8]| b.get(i..i + sig.len()) == Some(sig);
    if at(0, b"\x89PNG\r\n\x1a\n") {
        return (Kind::Image, "image/png");
    }
    if at(0, b"\xff\xd8\xff") {
        return (Kind::Image, "image/jpeg");
    }
    if at(0, b"GIF87a") || at(0, b"GIF89a") {
        return (Kind::Image, "image/gif");
    }
    if at(0, b"RIFF") && at(8, b"WEBP") {
        return (Kind::Image, "image/webp");
    }
    if at(0, b"RIFF") && at(8, b"WAVE") {
        return (Kind::Audio, "audio/wav");
    }
    if at(0, b"OggS") {
        return (Kind::Audio, "audio/ogg");
    }
    if at(0, b"fLaC") {
        return (Kind::Audio, "audio/flac");
    }
    // An MPEG audio Layer III frame header: sync, a valid version, a real
    // bitrate and sample rate (so a UTF-16 byte-order mark is not audio).
    let mp3_frame = b.len() >= 3
        && b[0] == 0xff
        && b[1] & 0xe0 == 0xe0
        && (b[1] >> 3) & 3 != 1
        && (b[1] >> 1) & 3 == 1
        && !matches!(b[2] >> 4, 0 | 15)
        && (b[2] >> 2) & 3 != 3;
    if at(0, b"ID3") || mp3_frame {
        return (Kind::Audio, "audio/mpeg");
    }
    if at(4, b"ftyp") {
        // MP4 family: audio-only brands are audio; video when the major or a
        // compatible brand (box: size, "ftyp", major, minor, brands) is MP4.
        // QuickTime stays refused even if it lists an MP4 brand.
        let mp4 = |brand: &[u8]| {
            matches!(
                brand,
                b"isom" | b"mp41" | b"mp42" | b"avc1" | b"M4V " | b"dash"
            ) || (brand.starts_with(b"iso") && matches!(brand[3], b'2'..=b'9'))
        };
        let size =
            (b[0] as usize) << 24 | (b[1] as usize) << 16 | (b[2] as usize) << 8 | b[3] as usize;
        let end = size.min(b.len()).min(128);
        let compatible = b.get(16..end).unwrap_or_default().as_chunks::<4>().0;
        return match b.get(8..12) {
            Some(b"M4A " | b"M4B ") => (Kind::Audio, "audio/mp4"),
            Some(b"qt  ") => (Kind::Unsupported, "application/octet-stream"),
            Some(major) if mp4(major) || compatible.iter().any(|c| mp4(c)) => {
                (Kind::Video, "video/mp4")
            }
            _ => (Kind::Unsupported, "application/octet-stream"),
        };
    }
    if at(0, b"\x1a\x45\xdf\xa3") {
        return (Kind::Video, "video/webm");
    }
    if at(0, b"%PDF-") {
        return (Kind::Pdf, "application/pdf");
    }
    // Archives are listed by the app's own reader (plan 0089).
    if qv_archive::detect(b).is_some() {
        return (Kind::Archive, "application/octet-stream");
    }
    // Programs are never shown, not even as text.
    if at(0, b"\x7fELF") {
        return (Kind::Unsupported, "application/octet-stream");
    }
    // Text: valid UTF-8 whose head has no control characters other than
    // tab, line feed, form feed and carriage return.
    let head = &b[..b.len().min(8192)];
    let plain = head
        .iter()
        .all(|c| *c >= 0x20 || matches!(c, b'\t' | b'\n' | 0x0c | b'\r'));
    if b.len() <= TEXT_MAX && plain && std::str::from_utf8(b).is_ok() {
        return (Kind::Text, "text/plain; charset=utf-8");
    }
    (Kind::Unsupported, "application/octet-stream")
}

/// Largest non-MP4 media the Linux viewer plays from memory (0003 §6.4).
pub(crate) const MEMORY_MEDIA_MAX: u64 = 256 * 1024 * 1024;
/// Maximum retained plaintext prefix, independent of attachment size.
const PREFIX_MAX: usize = TEXT_SHOWN + 4;
pub(crate) const RANGE_MAX: usize = 64 * 1024;
const IMAGE_AUTO_BYTES: u64 = 64 * 1024 * 1024;

/// A bounded prefix plus streaming UTF-8 validity, not a whole-file collector.
struct Prefix {
    bytes: SecretBytes,
    len: usize,
    total: u64,
    utf8: bool,
    nul: bool,
    carry: SecretBytes,
    carried: usize,
}
impl Prefix {
    fn new() -> Self {
        Self {
            bytes: SecretBytes::zeroed(PREFIX_MAX),
            len: 0,
            total: 0,
            utf8: true,
            nul: false,
            carry: SecretBytes::zeroed(3),
            carried: 0,
        }
    }
    fn check_utf8(&mut self, bytes: &[u8]) {
        if !self.utf8 {
            return;
        }
        let joined = if self.carried != 0 {
            let mut joined = SecretBytes::zeroed(self.carried + bytes.len());
            joined.expose_secret_mut()[..self.carried]
                .copy_from_slice(&self.carry.expose_secret()[..self.carried]);
            joined.expose_secret_mut()[self.carried..].copy_from_slice(bytes);
            Some(joined)
        } else {
            None
        };
        let bytes = joined.as_ref().map_or(bytes, SecretBytes::expose_secret);
        self.carried = 0;
        match std::str::from_utf8(bytes) {
            Ok(_) => {}
            Err(error) if error.error_len().is_none() => {
                let tail = &bytes[error.valid_up_to()..];
                if tail.len() <= 3 {
                    self.carry.expose_secret_mut()[..tail.len()].copy_from_slice(tail);
                    self.carried = tail.len();
                } else {
                    self.utf8 = false;
                }
            }
            Err(_) => self.utf8 = false,
        }
    }
    fn finish(self, expected: u64) -> Result<Prepared, AppError> {
        if self.total != expected {
            return Err(AppError::PreviewUnavailable);
        }
        let bytes = &self.bytes.expose_secret()[..self.len];
        let end = match std::str::from_utf8(bytes) {
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            _ => bytes.len(),
        };
        let (mut kind, mut mime) = sniff(&bytes[..end]);
        if kind == Kind::Text && (!self.utf8 || self.nul || self.carried != 0) {
            (kind, mime) = (Kind::Unsupported, "application/octet-stream");
        }
        let mut text = None;
        let mut cut = false;
        if kind == Kind::Text {
            let all =
                std::str::from_utf8(&bytes[..end]).map_err(|_| AppError::PreviewUnavailable)?;
            let mut shown = all.len().min(TEXT_SHOWN);
            while !all.is_char_boundary(shown) {
                shown -= 1;
            }
            text = Some(crate::views::z(&all[..shown]));
            cut = (shown as u64) < self.total;
        }
        let image = if kind == Kind::Image {
            let dimensions = image_dimensions(&bytes[..bytes.len().min(RANGE_MAX)], mime);
            let decoded_bytes = dimensions
                .and_then(|(w, h)| u64::from(w).checked_mul(u64::from(h))?.checked_mul(4));
            if decoded_bytes.is_none_or(|n| n > IMAGE_AUTO_BYTES) {
                Some(ImageLoad {
                    dimensions,
                    decoded_bytes,
                })
            } else {
                None
            }
        } else {
            None
        };
        Ok(Prepared {
            kind,
            mime,
            text,
            cut,
            image,
            pdf: None,
            archive: None,
        })
    }
}
impl Write for Prefix {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if data.len() > RANGE_MAX {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        self.total = self
            .total
            .checked_add(data.len() as u64)
            .ok_or(std::io::ErrorKind::InvalidData)?;
        let count = data.len().min(self.bytes.len() - self.len);
        self.bytes.expose_secret_mut()[self.len..self.len + count].copy_from_slice(&data[..count]);
        self.len += count;
        self.nul |= data.contains(&0);
        self.check_utf8(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A preview that has completed content-hash verification. No media bytes retained.
pub(crate) struct Prepared {
    kind: Kind,
    mime: &'static str,
    text: Option<Zeroizing<String>>,
    cut: bool,
    image: Option<ImageLoad>,
    pdf: Option<PdfOpen>,
    archive: Option<ArchiveOpen>,
}
/// An archive after its listing pass (plan 0089).
enum ArchiveOpen {
    Listed(qv_archive::Index),
    Problem(crate::archive::ArchiveProblem),
}
/// A PDF after its content was verified: the opened document, or why not.
enum PdfOpen {
    Pages(qv_pdf::Document),
    Problem(PdfProblem),
}
/// Why a PDF preview shows no pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfProblem {
    /// Over [`qv_pdf::PDF_MAX`].
    TooLarge,
    /// Needs a password.
    Protected,
    /// Not readable.
    Damaged,
}
/// The renderer's view of an open PDF.
#[derive(Clone, PartialEq)]
pub struct PdfView {
    /// The page route prefix (`…/pdf/<token>`); pages are `<base>/<index>/<width>`.
    /// Revocable capability; never logged or persisted.
    pub base: Option<Zeroizing<String>>,
    /// Sizes of the pages shown.
    pub pages: Vec<qv_pdf::PageSize>,
    /// The document's page count.
    pub total: usize,
    /// Why no pages show.
    pub problem: Option<PdfProblem>,
    /// The last search's matches (plan 0087).
    pub find: Option<PdfFind>,
}
/// A search's matches in an open PDF (0003 §6.4, plan 0087).
#[derive(Clone, PartialEq)]
pub struct PdfFind {
    /// Which search this is; the page restarts at the first match when it
    /// changes.
    pub serial: u64,
    /// Each match: its page and its boxes in page points (origin top left).
    pub hits: Vec<(u32, Vec<[f32; 4]>)>,
    /// More matches exist than [`FIND_MAX`].
    pub capped: bool,
}
/// Matches kept per search.
pub const FIND_MAX: usize = 1_000;
/// Extracted page text kept per open PDF, in bytes.
const TEXT_CACHE_MAX: usize = 64 * 1024 * 1024;
/// The newest search; an older one stops at its next page.
static FIND_GEN: AtomicU64 = AtomicU64::new(0);
/// A potentially expensive image decode that requires an explicit action.
#[derive(Clone, Copy, PartialEq)]
pub struct ImageLoad {
    /// Measured dimensions, if a bounded header establishes them.
    pub dimensions: Option<(u32, u32)>,
    /// RGBA lower bound; renderer/GPU overhead is additional.
    pub decoded_bytes: Option<u64>,
}
impl ImageLoad {
    /// Fixed explanation with measured sizes only.
    pub fn description(&self) -> String {
        match (self.dimensions, self.decoded_bytes) {
            (Some((w, h)), Some(n)) => format!(
                "{w} × {h} pixels; at least {} MiB to display. Loading it may use substantial memory.",
                n.div_ceil(1024 * 1024)
            ),
            (Some((w, h)), None) => {
                format!("{w} × {h} pixels. Displaying this image may use substantial memory.")
            }
            _ => {
                "The image dimensions could not be checked. Loading it may use substantial memory."
                    .to_owned()
            }
        }
    }
}

/// Verify by streaming and retain only a fixed prefix for content identification.
/// A PDF is then read whole into protected memory and opened (0003 §6.4).
pub(crate) fn prepare(
    session: &qv_core::Session,
    handle: qv_core::AttachmentHandle,
    size: u64,
    cancel: Option<&qv_core::CancelToken>,
) -> Result<Prepared, AppError> {
    let unavailable = |e: qv_core::CoreError| match e {
        qv_core::CoreError::Cancelled => AppError::from(e),
        _ => AppError::PreviewUnavailable,
    };
    let mut prefix = Prefix::new();
    session
        .save_attachment(handle, &mut prefix, cancel)
        .map_err(unavailable)?;
    let mut prepared = prefix.finish(size)?;
    if prepared.kind == Kind::Pdf {
        prepared.pdf = Some(match usize::try_from(size) {
            Ok(len) if len <= qv_pdf::PDF_MAX => {
                // The hash was verified above; this second pass reads the
                // individually authenticated chunks into one buffer.
                let mut plain = SecretBytes::zeroed(len);
                let mut at = 0;
                while at < len {
                    let count = (len - at).min(RANGE_MAX);
                    let bytes = session
                        .attachment_range(handle, at as u64, count, cancel)
                        .map_err(unavailable)?;
                    if bytes.len() != count {
                        return Err(AppError::PreviewUnavailable);
                    }
                    plain.expose_secret_mut()[at..at + count]
                        .copy_from_slice(bytes.expose_secret());
                    at += count;
                }
                match qv_pdf::Document::open(plain) {
                    Ok(doc) => PdfOpen::Pages(doc),
                    Err(qv_pdf::PdfError::Protected) => PdfOpen::Problem(PdfProblem::Protected),
                    Err(qv_pdf::PdfError::TooLarge) => PdfOpen::Problem(PdfProblem::TooLarge),
                    Err(_) => PdfOpen::Problem(PdfProblem::Damaged),
                }
            }
            _ => PdfOpen::Problem(PdfProblem::TooLarge),
        });
    }
    if prepared.kind == Kind::Archive {
        // The hash was verified above; the listing reads authenticated
        // ranges of the same attachment version (plan 0089).
        match crate::archive::list(session, handle, size, cancel)? {
            crate::archive::Listed::Index(index) => {
                prepared.archive = Some(ArchiveOpen::Listed(index));
            }
            crate::archive::Listed::Problem(p) => prepared.archive = Some(ArchiveOpen::Problem(p)),
            crate::archive::Listed::Document => {
                (prepared.kind, prepared.mime) = (Kind::Unsupported, "application/octet-stream");
            }
        }
    }
    Ok(prepared)
}

/// A file opened from an archive (plan 0089): identified and prepared from
/// its bytes in protected memory as an attachment is from its stream. A
/// PDF keeps the bytes as its document; media keep them as the source.
pub(crate) fn prepare_bytes(
    bytes: SecretBytes,
) -> Result<(Prepared, Option<SecretBytes>), AppError> {
    let mut prefix = Prefix::new();
    for piece in bytes.expose_secret().chunks(RANGE_MAX) {
        prefix
            .write_all(piece)
            .map_err(|_| AppError::PreviewUnavailable)?;
    }
    let mut prepared = prefix.finish(bytes.len() as u64)?;
    match prepared.kind {
        Kind::Pdf => {
            prepared.pdf = Some(if bytes.len() > qv_pdf::PDF_MAX {
                PdfOpen::Problem(PdfProblem::TooLarge)
            } else {
                match qv_pdf::Document::open(bytes) {
                    Ok(doc) => PdfOpen::Pages(doc),
                    Err(qv_pdf::PdfError::Protected) => PdfOpen::Problem(PdfProblem::Protected),
                    Err(qv_pdf::PdfError::TooLarge) => PdfOpen::Problem(PdfProblem::TooLarge),
                    Err(_) => PdfOpen::Problem(PdfProblem::Damaged),
                }
            });
            Ok((prepared, None))
        }
        // An archive inside an archive is not opened (0003 §6.4).
        Kind::Archive => {
            (prepared.kind, prepared.mime) = (Kind::Unsupported, "application/octet-stream");
            Ok((prepared, None))
        }
        Kind::Image | Kind::Audio | Kind::Video => Ok((prepared, Some(bytes))),
        Kind::Text | Kind::Unsupported => Ok((prepared, None)),
    }
}

/// The renderer's bounded view of the active preview.
#[derive(Clone, PartialEq)]
pub struct PreviewView {
    /// Exact attachment capability.
    pub handle: qv_core::AttachmentHandle,
    /// Owning entry.
    pub entry: qv_core::EntryHandle,
    /// Untrusted name, already escaped for display.
    pub name: Zeroizing<String>,
    /// Authenticated size.
    pub size: u64,
    /// Sniffed content category.
    pub kind: Kind,
    /// Sniffed type.
    pub mime: &'static str,
    /// Revocable capability URL; never logged or persisted.
    pub src: Option<Zeroizing<String>>,
    /// Bounded text only.
    pub text: Option<Zeroizing<String>>,
    /// Text continues beyond the displayed prefix.
    pub cut: bool,
    /// Image decode awaiting explicit consent for this attachment.
    pub image_load: Option<ImageLoad>,
    /// A PDF's pages.
    pub pdf: Option<PdfView>,
    /// An archive's listing, also while one of its files is shown
    /// (plan 0089).
    pub archive: Option<crate::archive::ArchiveView>,
    /// Position among the entry's attachments (in an archive: among the
    /// open file's folder's files).
    pub index: usize,
    /// Attachment count.
    pub count: usize,
}
// The native media adapter is absent in the headless non-test library.
#[cfg_attr(not(any(test, feature = "ui")), allow(dead_code))]
struct Source {
    session: Weak<qv_core::Session>,
    handle: qv_core::AttachmentHandle,
    total: u64,
    mime: &'static str,
    revoked: AtomicBool,
    allowed: AtomicBool,
    /// An open PDF's document and rendered pages.
    pdf: Option<PdfPages>,
    /// A file opened from an archive: its bytes, served instead of the
    /// attachment's (plan 0089).
    memory: Option<SecretBytes>,
}
/// Rendered PNG pages kept at most, in bytes.
const PDF_CACHE_MAX: usize = 96 * 1024 * 1024;
/// An open PDF: renders run one at a time under the document's lock.
// Read by the media scheme (`desktop`) and tests only.
#[cfg_attr(not(any(test, feature = "desktop")), allow(dead_code))]
struct PdfPages {
    /// Pages shown, so a route check never waits for a render.
    count: usize,
    doc: Mutex<qv_pdf::Document>,
    cache: Mutex<PageCache>,
    text: Mutex<TextCache>,
}
/// Extracted page text, least recently used first (plan 0087).
#[derive(Default)]
struct TextCache {
    pages: Vec<(usize, Arc<qv_pdf::PageText>)>,
    bytes: usize,
}
impl TextCache {
    fn get(&mut self, index: usize) -> Option<Arc<qv_pdf::PageText>> {
        let at = self.pages.iter().position(|(i, _)| *i == index)?;
        let page = self.pages.remove(at);
        let text = Arc::clone(&page.1);
        self.pages.push(page);
        Some(text)
    }
    fn put(&mut self, index: usize, text: Arc<qv_pdf::PageText>) {
        if self.get(index).is_some() {
            return;
        }
        self.bytes += text.bytes();
        self.pages.push((index, text));
        while self.bytes > TEXT_CACHE_MAX && self.pages.len() > 1 {
            let (_, old) = self.pages.remove(0);
            self.bytes -= old.bytes();
        }
    }
}
/// Recently rendered pages, least recently used first.
#[derive(Default)]
struct PageCache {
    pages: Vec<(usize, u32, Arc<SecretBytes>)>,
    bytes: usize,
}
#[cfg_attr(not(any(test, feature = "desktop")), allow(dead_code))]
impl PageCache {
    fn get(&mut self, index: usize, width: u32) -> Option<Arc<SecretBytes>> {
        let at = self
            .pages
            .iter()
            .position(|(i, w, _)| *i == index && *w == width)?;
        let page = self.pages.remove(at);
        let png = Arc::clone(&page.2);
        self.pages.push(page);
        Some(png)
    }
    fn put(&mut self, index: usize, width: u32, png: Arc<SecretBytes>) {
        if self.get(index, width).is_some() {
            return;
        }
        self.bytes += png.len();
        self.pages.push((index, width, png));
        // The newest page always stays (one page is at most PIXELS_MAX × 3
        // bytes and PNG overhead, under the bound).
        while self.bytes > PDF_CACHE_MAX && self.pages.len() > 1 {
            let (_, _, old) = self.pages.remove(0);
            self.bytes -= old.len();
        }
    }
}
impl Source {
    fn available(&self) -> bool {
        !self.revoked.load(Ordering::SeqCst)
            && self.allowed.load(Ordering::SeqCst)
            && self.session.upgrade().is_some_and(|s| !s.is_locked())
    }
    #[cfg(any(test, feature = "ui"))]
    fn stream(&self, offset: u64, length: u64, output: &mut dyn Write) -> std::io::Result<()> {
        let unavailable = || std::io::Error::other("preview unavailable");
        let end = offset
            .checked_add(length)
            .filter(|end| *end <= self.total)
            .ok_or_else(unavailable)?;
        if let Some(memory) = &self.memory {
            for piece in memory.expose_secret()[offset as usize..end as usize].chunks(RANGE_MAX) {
                if !self.available() {
                    return Err(unavailable());
                }
                output.write_all(piece)?;
            }
            return if self.available() {
                Ok(())
            } else {
                Err(unavailable())
            };
        }
        let mut at = offset;
        while at < end {
            if !self.available() {
                return Err(unavailable());
            }
            let session = self.session.upgrade().ok_or_else(unavailable)?;
            // Stop at the next 64 KiB boundary (the stored chunk size), so each
            // read opens one chunk rather than two after an unaligned start.
            let boundary = RANGE_MAX as u64 - at % RANGE_MAX as u64;
            let count = (end - at).min(boundary) as usize;
            let bytes = session
                .attachment_range(self.handle, at, count, None)
                .map_err(|_| unavailable())?;
            drop(session); // No session mutex/key is retained across socket writes.
            let mut sent = 0;
            while sent < bytes.len() {
                if !self.available() {
                    return Err(unavailable());
                }
                let count = output.write(&bytes.expose_secret()[sent..])?;
                if count == 0 {
                    return Err(std::io::ErrorKind::WriteZero.into());
                }
                sent += count;
            }
            at += bytes.len() as u64;
        }
        if !self.available() {
            return Err(unavailable());
        }
        Ok(())
    }
}
// In headless builds the token is only retained for revocation/drop.
#[cfg_attr(not(any(test, feature = "ui")), allow(dead_code))]
struct Active {
    token: SecretBytes,
    source: Arc<Source>,
    /// The open archive, kept while one of its files is shown (plan 0089).
    archive: Option<Arc<crate::archive::OpenArchive>>,
}
/// Serials for opened archives.
static ARCHIVE_SERIAL: AtomicU64 = AtomicU64::new(0);
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

/// The new preview's bounded renderer fields.
pub(crate) struct Opened {
    pub(crate) kind: Kind,
    pub(crate) mime: &'static str,
    pub(crate) src: Option<Zeroizing<String>>,
    pub(crate) text: Option<Zeroizing<String>>,
    pub(crate) cut: bool,
    pub(crate) image_load: Option<ImageLoad>,
    pub(crate) pdf: Option<PdfView>,
    /// An archive's listing, or why there is none.
    pub(crate) archive:
        Option<Result<Arc<crate::archive::OpenArchive>, crate::archive::ArchiveProblem>>,
}
pub(crate) fn open(
    mut prepared: Prepared,
    session: Weak<qv_core::Session>,
    handle: qv_core::AttachmentHandle,
    size: u64,
) -> Result<Opened, AppError> {
    close();
    let archive = match prepared.archive.take() {
        Some(ArchiveOpen::Listed(index)) => Some(Ok(Arc::new(crate::archive::OpenArchive {
            index,
            handle,
            total: size,
            serial: ARCHIVE_SERIAL.fetch_add(1, Ordering::SeqCst) + 1,
        }))),
        Some(ArchiveOpen::Problem(p)) => Some(Err(p)),
        None => None,
    };
    let keep = archive.as_ref().and_then(|a| a.as_ref().ok()).cloned();
    let mut opened = install(prepared, session, handle, size, None, keep)?;
    opened.archive = archive;
    Ok(opened)
}
/// Shows file bytes from the open archive `serial` of attachment `handle`
/// in its place (plan 0089): a new source and token; the archive stays.
pub(crate) fn open_file(
    prepared: Prepared,
    memory: Option<SecretBytes>,
    handle: qv_core::AttachmentHandle,
    serial: u64,
) -> Result<Opened, AppError> {
    let (session, archive) = {
        let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        let active = active.as_ref().ok_or(AppError::PreviewUnavailable)?;
        let archive = active
            .archive
            .as_ref()
            .filter(|a| a.handle == handle && a.serial == serial)
            .ok_or(AppError::PreviewUnavailable)?;
        (active.source.session.clone(), Arc::clone(archive))
    };
    let size = memory.as_ref().map_or(0, |m| m.len() as u64);
    retire();
    install(prepared, session, handle, size, memory, Some(archive))
}
/// Back from a file to the open archive's listing: the file's source and
/// token go; the archive stays.
pub(crate) fn show_listing(handle: qv_core::AttachmentHandle, serial: u64) -> Result<(), AppError> {
    let (session, archive) = {
        let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        let active = active.as_ref().ok_or(AppError::PreviewUnavailable)?;
        let archive = active
            .archive
            .as_ref()
            .filter(|a| a.handle == handle && a.serial == serial)
            .ok_or(AppError::PreviewUnavailable)?;
        (active.source.session.clone(), Arc::clone(archive))
    };
    retire();
    let listing = Prepared {
        kind: Kind::Archive,
        mime: "application/octet-stream",
        text: None,
        cut: false,
        image: None,
        pdf: None,
        archive: None,
    };
    install(listing, session, handle, archive.total, None, Some(archive)).map(|_| ())
}
/// The open archive of attachment `handle`, if it is the one shown.
pub(crate) fn archive(
    handle: qv_core::AttachmentHandle,
) -> Option<Arc<crate::archive::OpenArchive>> {
    let guard = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    let active = guard.as_ref()?;
    if !active_ok(&active.source) {
        return None;
    }
    active
        .archive
        .as_ref()
        .filter(|a| a.handle == handle)
        .cloned()
}
fn active_ok(source: &Source) -> bool {
    !source.revoked.load(Ordering::SeqCst)
        && source.session.upgrade().is_some_and(|s| !s.is_locked())
}
/// Revokes the shown source (a file of an archive, or its listing) and
/// drops its caches; the caller installs the next one.
fn retire() {
    if let Some(active) = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).take() {
        active.source.revoked.store(true, Ordering::SeqCst);
        if let Some(pdf) = &active.source.pdf {
            *pdf.cache.lock().unwrap_or_else(PoisonError::into_inner) = PageCache::default();
            *pdf.text.lock().unwrap_or_else(PoisonError::into_inner) = TextCache::default();
        }
        FIND_GEN.fetch_add(1, Ordering::SeqCst);
    }
}
/// Installs `prepared` as the shown preview with a fresh token: its routes,
/// its PDF document, its memory bytes, and the archive it belongs to.
fn install(
    prepared: Prepared,
    session: Weak<qv_core::Session>,
    handle: qv_core::AttachmentHandle,
    size: u64,
    memory: Option<SecretBytes>,
    archive: Option<Arc<crate::archive::OpenArchive>>,
) -> Result<Opened, AppError> {
    // Linux plays media from renderer memory (0003 §6.4): an MP4 streams
    // around the playback position, anything else is held whole, so it is
    // bounded here (plan 0059).
    if cfg!(target_os = "linux")
        && matches!(prepared.kind, Kind::Audio | Kind::Video)
        && !matches!(prepared.mime, "video/mp4" | "audio/mp4")
        && size > MEMORY_MEDIA_MAX
    {
        return Err(AppError::PreviewTooLarge);
    }
    let mut opened = Opened {
        kind: prepared.kind,
        mime: prepared.mime,
        src: None,
        text: prepared.text,
        cut: prepared.cut,
        image_load: prepared.image,
        pdf: None,
        archive: None,
    };
    let pages = match prepared.pdf {
        Some(PdfOpen::Pages(doc)) => {
            opened.pdf = Some(PdfView {
                base: None,
                pages: doc.pages().to_vec(),
                total: doc.total_pages(),
                problem: None,
                find: None,
            });
            Some(PdfPages {
                count: doc.pages().len(),
                doc: Mutex::new(doc),
                cache: Mutex::new(PageCache::default()),
                text: Mutex::new(TextCache::default()),
            })
        }
        Some(PdfOpen::Problem(problem)) => {
            opened.pdf = Some(PdfView {
                base: None,
                pages: Vec::new(),
                total: 0,
                problem: Some(problem),
                find: None,
            });
            None
        }
        None => None,
    };
    let prefix = match prepared.kind {
        Kind::Image | Kind::Audio | Kind::Video => Some("/preview/"),
        Kind::Pdf if pages.is_some() => Some("/pdf/"),
        _ => None,
    };
    // Nothing to serve and no archive to keep: no source at all.
    if prefix.is_none() && archive.is_none() {
        return Ok(opened);
    }
    let token = SecretBytes::random(16).map_err(|_| AppError::Unavailable)?;
    if let Some(prefix) = prefix {
        let mut route = Zeroizing::new(String::with_capacity(41));
        route.push_str(prefix);
        for byte in token.expose_secret() {
            route.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
            route.push(char::from(b"0123456789abcdef"[usize::from(byte & 15)]));
        }
        // The in-process `qvmedia` scheme (plan 0071, 0003 §6.4).
        #[cfg(feature = "desktop")]
        let route = crate::bridge::media::url(&route);
        match opened.pdf.as_mut() {
            Some(view) => view.base = Some(route),
            None => opened.src = Some(route),
        }
    }
    let source = Arc::new(Source {
        session,
        handle,
        total: size,
        mime: prepared.mime,
        revoked: AtomicBool::new(false),
        // A source with no route (an archive's listing, a text file in it)
        // serves nothing.
        allowed: AtomicBool::new(prefix.is_some() && prepared.image.is_none()),
        pdf: pages,
        memory,
    });
    *ACTIVE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Active {
        token,
        source,
        archive,
    });
    Ok(opened)
}
/// Revoke all cloned streams before dropping their protected token/state.
/// A PDF's rendered pages go at once; its document when the last render
/// in progress ends.
pub(crate) fn close() {
    if let Some(active) = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).take() {
        active.source.revoked.store(true, Ordering::SeqCst);
        if let Some(pdf) = &active.source.pdf {
            *pdf.cache.lock().unwrap_or_else(PoisonError::into_inner) = PageCache::default();
            *pdf.text.lock().unwrap_or_else(PoisonError::into_inner) = TextCache::default();
        }
        FIND_GEN.fetch_add(1, Ordering::SeqCst);
    }
}
/// Explicit image consent is bound to the exact attachment, never another preview.
pub(crate) fn allow_image(handle: qv_core::AttachmentHandle) -> Result<(), AppError> {
    let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    let source = &active.as_ref().ok_or(AppError::PreviewUnavailable)?.source;
    // Only an image waits for consent; a source without a route (an
    // archive's listing) never starts serving this way.
    if source.handle != handle
        || !source.mime.starts_with("image/")
        || source.revoked.load(Ordering::SeqCst)
        || source.session.upgrade().is_none_or(|s| s.is_locked())
    {
        return Err(AppError::PreviewUnavailable);
    }
    source.allowed.store(true, Ordering::SeqCst);
    Ok(())
}
#[cfg(test)]
pub(crate) fn active() -> bool {
    ACTIVE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
}

/// Exercise the actual protected streaming source without a native webview.
#[cfg(test)]
pub(crate) fn test_range(path: &str, offset: u64, length: usize) -> Option<SecretBytes> {
    if length > RANGE_MAX {
        return None;
    }
    let path = &path[path.find("/preview/")?..];
    let source = source(path)?;
    let mut bytes = SecretBytes::zeroed(length);
    source
        .stream(
            offset,
            length as u64,
            &mut std::io::Cursor::new(bytes.expose_secret_mut()),
        )
        .ok()?;
    Some(bytes)
}

#[cfg(any(test, feature = "ui"))]
fn source(path: &str) -> Option<Arc<Source>> {
    let token = path.strip_prefix("/preview/")?;
    let source = lookup(token)?;
    source.pdf.is_none().then_some(source)
}
/// The active preview whose token is `token` (32 lowercase hex digits),
/// while it is available.
#[cfg(any(test, feature = "ui"))]
fn lookup(token: &str) -> Option<Arc<Source>> {
    use ctutils::CtEq;
    if token.len() != 32 {
        return None;
    }
    let mut decoded = SecretBytes::zeroed(16);
    let digit = |b| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    for (out, pair) in decoded
        .expose_secret_mut()
        .iter_mut()
        .zip(token.as_bytes().as_chunks::<2>().0)
    {
        *out = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    let active = active.as_ref()?;
    if !decoded
        .expose_secret()
        .ct_eq(active.token.expose_secret())
        .to_bool()
        || !active.source.available()
    {
        return None;
    }
    Some(Arc::clone(&active.source))
}
/// A PDF page route `/pdf/<token>/<index>/<width>`: the open PDF's source,
/// the page and the width, each checked.
#[cfg(any(test, feature = "desktop"))]
fn pdf_route(path: &str) -> Option<(Arc<Source>, usize, u32)> {
    let mut parts = path.strip_prefix("/pdf/")?.split('/');
    let (token, index, width) = (parts.next()?, parts.next()?, parts.next()?);
    let number = |s: &str, max: usize| {
        (!s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let index = usize::try_from(number(index, 4)?).ok()?;
    let width = number(width, 4)?;
    if parts.next().is_some()
        || width == 0
        || width > qv_pdf::WIDTH_MAX
        || !width.is_multiple_of(qv_pdf::WIDTH_STEP)
    {
        return None;
    }
    let source = lookup(token)?;
    let pages = source.pdf.as_ref()?.count;
    (index < pages).then_some((source, index, width))
}
/// A PDF page's PNG: from the cache, or rendered now (one render at a
/// time). Rendering is deterministic, so a page evicted while the page
/// reads it renders to the same bytes again.
#[cfg(any(test, feature = "desktop"))]
fn pdf_page(path: &str) -> Option<Arc<SecretBytes>> {
    let (source, index, width) = pdf_route(path)?;
    let pdf = source.pdf.as_ref()?;
    let cached = pdf
        .cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(index, width);
    if let Some(png) = cached {
        return Some(png);
    }
    let png = {
        let mut doc = pdf.doc.lock().ok()?;
        // A request that waited for another render may find the preview
        // closed or locked meanwhile.
        if !source.available() {
            return None;
        }
        Arc::new(doc.render_png(index, width).ok()?)
    };
    if !source.available() {
        return None;
    }
    pdf.cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .put(index, width, Arc::clone(&png));
    Some(png)
}
/// A PDF page's type and size, rendering it if needed.
#[cfg(any(test, feature = "desktop"))]
pub(crate) fn describe_pdf(path: &str) -> Option<(&'static str, u64)> {
    let png = pdf_page(path)?;
    Some(("image/png", png.len() as u64))
}
/// One range of a PDF page's PNG, at most [`RANGE_MAX`] bytes.
#[cfg(any(test, feature = "desktop"))]
pub(crate) fn read_pdf(path: &str, offset: u64, length: usize) -> Option<SecretBytes> {
    if length > RANGE_MAX {
        return None;
    }
    let png = pdf_page(path)?;
    let start = usize::try_from(offset).ok()?;
    let end = start.checked_add(length).filter(|end| *end <= png.len())?;
    let mut bytes = SecretBytes::zeroed(length);
    bytes
        .expose_secret_mut()
        .copy_from_slice(&png.expose_secret()[start..end]);
    Some(bytes)
}
/// The active preview's type and size, for the in-process media scheme.
#[cfg(feature = "desktop")]
pub(crate) fn describe(path: &str) -> Option<(&'static str, u64)> {
    let source = source(path)?;
    Some((source.mime, source.total))
}
/// One range of the active preview, at most [`RANGE_MAX`] bytes, read into a
/// protected buffer for one scheme response (plan 0071). `None` once the
/// preview is closed, revoked or locked.
#[cfg(feature = "desktop")]
pub(crate) fn read(path: &str, offset: u64, length: usize) -> Option<SecretBytes> {
    if length > RANGE_MAX {
        return None;
    }
    let source = source(path)?;
    let mut bytes = SecretBytes::zeroed(length);
    source
        .stream(
            offset,
            length as u64,
            &mut std::io::Cursor::new(bytes.expose_secret_mut()),
        )
        .ok()?;
    Some(bytes)
}

/// Starts a new search: any older one stops at its next page. Returns its
/// serial.
pub(crate) fn new_search() -> u64 {
    FIND_GEN.fetch_add(1, Ordering::SeqCst) + 1
}
/// Whether `serial` is still the newest search.
pub(crate) fn search_current(serial: u64) -> bool {
    FIND_GEN.load(Ordering::SeqCst) == serial
}
/// Finds `query` in the open PDF `handle`, page by page, taking the
/// document's lock for one page at a time so page images keep rendering.
/// Extracted text is cached for the next search. `None` when the query is
/// empty or too long, when the preview closed or locked, or when a newer
/// search started.
pub(crate) fn find(handle: qv_core::AttachmentHandle, query: &str, serial: u64) -> Option<PdfFind> {
    let query = qv_pdf::Query::new(query)?;
    let source = {
        let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        let source = &active.as_ref()?.source;
        (source.handle == handle).then(|| Arc::clone(source))?
    };
    let pdf = source.pdf.as_ref()?;
    let mut hits = Vec::new();
    let mut capped = false;
    for index in 0..pdf.count {
        if !search_current(serial) || !source.available() {
            return None;
        }
        let cached = pdf
            .text
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(index);
        let text = match cached {
            Some(text) => text,
            None => {
                let Ok(text) = pdf.doc.lock().ok()?.page_text(index) else {
                    continue;
                };
                let text = Arc::new(text);
                pdf.text
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .put(index, Arc::clone(&text));
                text
            }
        };
        let room = FIND_MAX - hits.len();
        let mut found = text.find(&query, room + 1);
        if found.len() > room {
            found.truncate(room);
            capped = true;
        }
        let page = u32::try_from(index).ok()?;
        hits.extend(found.into_iter().map(|boxes| (page, boxes)));
        if capped {
            break;
        }
    }
    (search_current(serial) && source.available()).then_some(PdfFind {
        serial,
        hits,
        capped,
    })
}

pub(crate) fn image_dimensions(bytes: &[u8], mime: &str) -> Option<(u32, u32)> {
    let be = |at| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let le16 = |at| {
        Some(u32::from(u16::from_le_bytes(
            bytes.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    let le24 = |at| {
        let b = bytes.get(at..at + 3)?;
        Some(u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16)
    };
    let (width, height) = match mime {
        "image/png" if bytes.get(12..16) == Some(b"IHDR") => (be(16)?, be(20)?),
        "image/gif" => (le16(6)?, le16(8)?),
        "image/webp" => match bytes.get(12..16)? {
            b"VP8X" => (le24(24)?.checked_add(1)?, le24(27)?.checked_add(1)?),
            b"VP8L" if bytes.get(20) == Some(&0x2f) => {
                let bits = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
                ((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1)
            }
            b"VP8 " if bytes.get(23..26) == Some(b"\x9d\x01\x2a") => {
                (le16(26)? & 0x3fff, le16(28)? & 0x3fff)
            }
            _ => return None,
        },
        "image/jpeg" => {
            let mut at = 2usize;
            loop {
                if bytes.get(at)? != &0xff {
                    return None;
                }
                while bytes.get(at) == Some(&0xff) {
                    at += 1;
                }
                let marker = *bytes.get(at)?;
                at += 1;
                if matches!(marker, 0xd9 | 0xda) {
                    return None;
                }
                if matches!(marker, 0x01 | 0xd0..=0xd8) {
                    continue;
                }
                let length =
                    usize::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
                if length < 2 || at.checked_add(length)? > bytes.len() {
                    return None;
                }
                if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
                    if length < 8 {
                        return None;
                    }
                    let height = u32::from(u16::from_be_bytes(
                        bytes.get(at + 3..at + 5)?.try_into().ok()?,
                    ));
                    let width = u32::from(u16::from_be_bytes(
                        bytes.get(at + 5..at + 7)?.try_into().ok()?,
                    ));
                    break (width, height);
                }
                at += length;
            }
        }
        _ => return None,
    };
    (width != 0 && height != 0).then_some((width, height))
}
#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn sniffing_is_an_allow_list_by_content() {
        let cases: &[(&[u8], Kind, &str)] = &[
            (b"\x89PNG\r\n\x1a\n....", Kind::Image, "image/png"),
            (b"\xff\xd8\xff\xe0....", Kind::Image, "image/jpeg"),
            (b"GIF89a....", Kind::Image, "image/gif"),
            (b"RIFF\0\0\0\0WEBPVP8 ", Kind::Image, "image/webp"),
            (b"RIFF\0\0\0\0WAVEfmt ", Kind::Audio, "audio/wav"),
            (b"OggS\0\x02....", Kind::Audio, "audio/ogg"),
            (b"fLaC....", Kind::Audio, "audio/flac"),
            (b"ID3\x04\0....", Kind::Audio, "audio/mpeg"),
            (b"\xff\xfb\x90\x00", Kind::Audio, "audio/mpeg"),
            (b"\0\0\0\x20ftypM4A \0\0", Kind::Audio, "audio/mp4"),
            (b"\0\0\0\x20ftypisom\0\0", Kind::Video, "video/mp4"),
            // OBS: major brand iso4.
            (
                b"\0\0\0\x28ftypiso4\0\0\0\0iso4isomobs1iso2avc1mp41",
                Kind::Video,
                "video/mp4",
            ),
            // An unlisted major brand with an MP4 compatible brand.
            (
                b"\0\0\0\x18ftypXAVC\0\0\0\0XAVCmp42",
                Kind::Video,
                "video/mp4",
            ),
            (b"\x1a\x45\xdf\xa3....", Kind::Video, "video/webm"),
            (b"hello\nworld", Kind::Text, "text/plain; charset=utf-8"),
            (
                "caf\u{e9} \u{1f511}".as_bytes(),
                Kind::Text,
                "text/plain; charset=utf-8",
            ),
        ];
        for (b, kind, mime) in cases {
            assert_eq!(sniff(b), (*kind, *mime), "{b:?}");
        }
        // Markup is text (rendered as text), never an image or a document.
        assert_eq!(
            sniff(b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>").0,
            Kind::Text
        );
        assert_eq!(sniff(b"<!doctype html><script>x</script>").0, Kind::Text);
        assert_eq!(
            sniff(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3"),
            (Kind::Pdf, "application/pdf")
        );
        // Only at the start: a later `%PDF-` is not a PDF.
        assert_eq!(sniff(b" %PDF-1.7").0, Kind::Text);
        // Archives are listed by the app's reader (plan 0089).
        let mut tar = vec![b'a'; 512];
        tar[257..262].copy_from_slice(b"ustar");
        for archive in [
            &b"PK\x03\x04...."[..],
            b"PK\x05\x06",
            b"\x1f\x8b\x08\0",
            b"\xfd7zXZ\0",
            b"BZh91AY&SY",
            b"\x28\xb5\x2f\xfd",
            &tar,
        ] {
            assert_eq!(sniff(archive).0, Kind::Archive, "{archive:?}");
        }
        for refused in [
            &b"\0\0\0\x20ftypqt  "[..],
            b"\0\0\0\x18ftypqt  \0\0\0\0qt  isom",
            // A compatible brand past the box size does not count.
            b"\0\0\0\x14ftyp3gp4\0\0\0\x003gp4isom",
            b"PK\x01\x02....",
            b"\x89PNG",
            b"RIFF\0\0\0\0AVI ",
            b"text\0with nul",
            b"bell\x07ring",
            b"\x7fELF\x02\x01",
            b"\xff\xfe\xfd",
        ] {
            assert_eq!(sniff(refused).0, Kind::Unsupported, "{refused:?}");
        }
        let big = vec![b'a'; TEXT_MAX + 1];
        assert_eq!(sniff(&big).0, Kind::Unsupported);
    }

    #[test]
    fn huge_text_stream_keeps_a_fixed_prefix_and_checks_the_unshown_tail() {
        let mut prefix = Prefix::new();
        let block = [b'a'; RANGE_MAX];
        for _ in 0..16384 {
            prefix.write_all(&block).unwrap();
        }
        assert_eq!(prefix.len, PREFIX_MAX);
        assert_eq!(prefix.bytes.len(), PREFIX_MAX);
        let prepared = prefix.finish(1024 * 1024 * 1024).unwrap();
        assert_eq!(prepared.kind, Kind::Text);
        assert!(prepared.cut);
        assert_eq!(prepared.text.unwrap().len(), TEXT_SHOWN);
        let mut prefix = Prefix::new();
        for _ in 0..20 {
            prefix.write_all(&block).unwrap();
        }
        prefix.write_all(&[0xff]).unwrap();
        assert_eq!(
            prefix.finish(20 * RANGE_MAX as u64 + 1).unwrap().kind,
            Kind::Unsupported
        );
        let mut split = Prefix::new();
        split.write_all(b"caf\xc3").unwrap();
        split.write_all(b"\xa9").unwrap();
        assert_eq!(split.finish(5).unwrap().text.unwrap().as_str(), "café");
    }
    #[test]
    fn image_memory_consent_uses_dimensions_and_unknowns() {
        let png = |width: u32, height: u32| {
            let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
            bytes.extend(width.to_be_bytes());
            bytes.extend(height.to_be_bytes());
            bytes
        };
        for (w, h, large) in [
            (100, 100, false),
            (12000, 9000, true),
            (u32::MAX, u32::MAX, true),
        ] {
            let bytes = png(w, h);
            let mut prefix = Prefix::new();
            prefix.write_all(&bytes).unwrap();
            let prepared = prefix.finish(bytes.len() as u64).unwrap();
            assert_eq!(prepared.kind, Kind::Image);
            assert_eq!(prepared.image.is_some(), large);
        }
        let mut prefix = Prefix::new();
        prefix.write_all(b"\xff\xd8\xff").unwrap();
        assert!(prefix.finish(3).unwrap().image.is_some());
    }
    /// A small PDF with a 200 × 100 and a 100 × 100 page.
    pub(crate) fn two_page_pdf() -> Vec<u8> {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend(b"xref\n0 5\n0000000000 65535 f \n");
        for offset in offsets {
            out.extend(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend(
            format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        out
    }

    /// Opens `bytes` as a preview in `env` and returns it.
    fn open_bytes(
        env: &crate::workspace_tests::Env,
        bytes: &[u8],
    ) -> (Arc<qv_core::Session>, Opened) {
        let entry = env.read(|s| s.save_entry(s.new_entry(s.root()?, "note", "doc")?));
        let handle = env
            .read(|s| s.add_attachment(entry, "doc.pdf", "application/pdf", &mut &bytes[..], None));
        let session = env.c.with_ws(env.epoch(), |_, s| Arc::clone(s)).unwrap();
        let prepared = prepare(&session, handle, bytes.len() as u64, None).unwrap();
        let opened = open(
            prepared,
            Arc::downgrade(&session),
            handle,
            bytes.len() as u64,
        )
        .unwrap();
        (session, opened)
    }

    /// The route part of a page URL.
    fn route(base: &str) -> String {
        base[base.find("/pdf/").unwrap()..].to_owned()
    }

    // 0012 §1: Hostile PDF attachments
    #[test]
    fn pdf_pages_render_on_checked_routes_until_close_or_lock() {
        let _g = crate::workspace_tests::KDF
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let env = crate::workspace_tests::Env::unlocked();
        let pdf = two_page_pdf();
        let (session, opened) = open_bytes(&env, &pdf);
        assert_eq!(opened.kind, Kind::Pdf);
        assert!(opened.src.is_none());
        let view = opened.pdf.unwrap();
        assert_eq!(view.problem, None);
        assert_eq!(view.total, 2);
        assert_eq!(
            view.pages
                .iter()
                .map(|p| (p.width, p.height))
                .collect::<Vec<_>>(),
            [(200, 100), (100, 100)]
        );
        let base = route(&view.base.unwrap());
        assert_eq!(base.len(), "/pdf/".len() + 32);
        // A page: PNG, read back whole in ranges.
        let page = format!("{base}/0/256");
        let (mime, total) = describe_pdf(&page).unwrap();
        assert_eq!(mime, "image/png");
        let total = usize::try_from(total).unwrap();
        let mut png = Vec::new();
        let mut at = 0;
        while at < total {
            let n = (total - at).min(1000);
            png.extend_from_slice(read_pdf(&page, at as u64, n).unwrap().expose_secret());
            at += n;
        }
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        // IHDR: 256 × 128.
        assert_eq!(&png[16..24], &[0, 0, 1, 0, 0, 0, 0, 128]);
        assert!(read_pdf(&page, total as u64 - 1, 2).is_none());
        assert!(read_pdf(&page, u64::MAX, 1).is_none());
        assert!(read_pdf(&page, 0, RANGE_MAX + 1).is_none());
        assert!(describe_pdf(&format!("{base}/1/512")).is_some());
        // Malformed or out-of-range routes are refused.
        for bad in [
            format!("{base}/2/256"),
            format!("{base}/0/0"),
            format!("{base}/0/300"),
            format!("{base}/0/4352"),
            format!("{base}/0/256/0"),
            format!("{base}/0/"),
            format!("{base}/0"),
            format!("{base}//256"),
            format!("{base}/-1/256"),
            format!("{base}/+1/256"),
            format!("{base}/00000/256"),
            format!("{base}/0/0256x"),
            "/pdf/00000000000000000000000000000000/0/256".to_owned(),
            format!("{}/0/256", base.to_uppercase()),
            format!("/preview/{}", &base["/pdf/".len()..]),
        ] {
            assert!(describe_pdf(&bad).is_none(), "{bad}");
            assert!(read_pdf(&bad, 0, 1).is_none(), "{bad}");
        }
        // The PDF's token is no media source.
        assert!(source(&format!("/preview/{}", &base["/pdf/".len()..])).is_none());
        close();
        assert!(describe_pdf(&page).is_none() && read_pdf(&page, 0, 1).is_none());
        // Lock revokes too.
        let (_, opened) = open_bytes(&env, &pdf);
        let page = format!("{}/0/256", route(&opened.pdf.unwrap().base.unwrap()));
        assert!(describe_pdf(&page).is_some());
        session.lock();
        assert!(describe_pdf(&page).is_none() && read_pdf(&page, 0, 1).is_none());
        close();
    }

    // 0012 §1: Hostile PDF attachments
    #[test]
    fn unreadable_protected_and_oversized_pdfs_show_why() {
        let _g = crate::workspace_tests::KDF
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let env = crate::workspace_tests::Env::unlocked();
        let problem = |bytes: &[u8]| {
            let (_, opened) = open_bytes(&env, bytes);
            assert_eq!(opened.kind, Kind::Pdf);
            let view = opened.pdf.unwrap();
            assert!(view.base.is_none() && view.pages.is_empty() && !active());
            view.problem
        };
        assert_eq!(problem(b"%PDF-1.7 broken"), Some(PdfProblem::Damaged));
        let mut protected = two_page_pdf();
        let at = protected
            .windows(b"/Root 1 0 R".len())
            .position(|w| w == b"/Root 1 0 R")
            .unwrap();
        // An /Encrypt dictionary only a password opens. The cross-reference
        // offsets stay valid: it is inserted after every object.
        let encrypt = format!(
            "/Encrypt << /Filter /Standard /V 2 /R 3 /Length 128 /P -4 /O <{}> /U <{}> >> /ID [<{id}> <{id}>] ",
            "5a".repeat(32),
            "c3".repeat(32),
            id = "0123456789abcdef0123456789abcdef"
        );
        protected.splice(at..at, encrypt.bytes());
        assert_eq!(problem(&protected), Some(PdfProblem::Protected));
        let mut big = vec![b' '; qv_pdf::PDF_MAX + 1];
        big[..9].copy_from_slice(b"%PDF-1.7\n");
        assert_eq!(problem(&big), Some(PdfProblem::TooLarge));
    }

    /// A PDF whose pages show these texts in Helvetica.
    fn text_pdf(texts: &[&str]) -> Vec<u8> {
        let n = texts.len();
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")),
        ];
        for (i, text) in texts.iter().enumerate() {
            objects.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R \
                 /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
                4 + 2 * i
            ));
            let content = format!("BT /F1 12 Tf 72 700 Td ({text}) Tj ET");
            objects.push(format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ));
        }
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
        for offset in offsets {
            out.extend(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    #[test]
    fn find_lists_matches_by_page_until_superseded_or_closed() {
        let _g = crate::workspace_tests::KDF
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let env = crate::workspace_tests::Env::unlocked();
        let many = "a ".repeat(FIND_MAX + 5);
        let (_, opened) = open_bytes(&env, &text_pdf(&["alpha beta", "Beta gamma", &many]));
        assert!(opened.pdf.unwrap().find.is_none());
        let handle = ACTIVE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .unwrap()
            .source
            .handle;
        let serial = new_search();
        let found = find(handle, "BETA", serial).unwrap();
        assert_eq!(found.serial, serial);
        assert!(!found.capped);
        assert_eq!(
            found.hits.iter().map(|(page, _)| *page).collect::<Vec<_>>(),
            [0, 1]
        );
        let [x0, y0, x1, y1] = found.hits[0].1[0];
        assert!(x0 > 72.0 && x1 > x0 && y0 > 80.0 && y1 < 96.0);
        // Repeated searches use the cached text and agree.
        let again = new_search();
        assert_eq!(find(handle, "beta", again).unwrap().hits, found.hits);
        // At most FIND_MAX matches.
        let capped = find(handle, "a", new_search()).unwrap();
        assert!(capped.capped);
        assert_eq!(capped.hits.len(), FIND_MAX);
        // An empty or too long query, a newer search or another
        // attachment finds nothing.
        assert!(find(handle, "  ", new_search()).is_none());
        assert!(find(handle, &"x".repeat(300), new_search()).is_none());
        let old = new_search();
        new_search();
        assert!(find(handle, "beta", old).is_none());
        close();
        assert!(find(handle, "beta", new_search()).is_none());
    }

    #[test]
    fn page_cache_keeps_the_most_recent_pages_within_its_bound() {
        let page = |mib: usize| Arc::new(SecretBytes::zeroed(mib * 1024 * 1024));
        let mut cache = PageCache::default();
        cache.put(0, 256, page(40));
        cache.put(1, 256, page(40));
        assert!(cache.get(0, 256).is_some());
        // Page 1 is now the least recently used and goes first.
        cache.put(2, 256, page(40));
        assert!(cache.get(1, 256).is_none());
        assert!(cache.get(0, 256).is_some() && cache.get(2, 256).is_some());
        assert_eq!(cache.bytes, 80 * 1024 * 1024);
        // One page over the bound still stays, alone.
        cache.put(3, 4096, page(100));
        assert_eq!(cache.pages.len(), 1);
        assert!(cache.get(3, 4096).is_some());
        assert!(cache.get(3, 256).is_none());
    }

    #[test]
    fn source_checks_capability_ranges_and_revocation_even_after_clone() {
        let _g = crate::workspace_tests::KDF
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let env = crate::workspace_tests::Env::unlocked();
        let mut bytes = vec![7; RANGE_MAX * 3 + 3];
        bytes[..12].copy_from_slice(b"RIFF\0\0\0\0WAVE");
        let entry = env.read(|s| s.save_entry(s.new_entry(s.root()?, "note", "media")?));
        let handle = env
            .read(|s| s.add_attachment(entry, "media", "wrong/type", &mut bytes.as_slice(), None));
        let session = env.c.with_ws(env.epoch(), |_, s| Arc::clone(s)).unwrap();
        let prepared = prepare(&session, handle, bytes.len() as u64, None).unwrap();
        let opened = open(
            prepared,
            Arc::downgrade(&session),
            handle,
            bytes.len() as u64,
        )
        .unwrap();
        let path = opened.src.unwrap();
        #[cfg(feature = "ui")]
        let path = path
            .find("/preview/")
            .map(|i| path[i..].to_owned())
            .unwrap();
        let active_source = source(&path).unwrap();
        assert_eq!(active_source.mime, "audio/wav");
        assert!(source("/preview/00000000000000000000000000000000").is_none());
        let mut out = Vec::new();
        active_source.stream(65535, 65539, &mut out).unwrap();
        assert_eq!(out, bytes[65535..131074]);
        // Chunk-aligned pieces still reproduce an unaligned range to the end.
        let mut out = Vec::new();
        active_source
            .stream(3, bytes.len() as u64 - 3, &mut out)
            .unwrap();
        assert_eq!(out, bytes[3..]);
        assert!(active_source.stream(u64::MAX, 2, &mut Vec::new()).is_err());
        close();
        assert!(!active() && source(&path).is_none());
        assert!(active_source.stream(0, 1, &mut Vec::new()).is_err());
        let prepared = prepare(&session, handle, bytes.len() as u64, None).unwrap();
        let opened = open(
            prepared,
            Arc::downgrade(&session),
            handle,
            bytes.len() as u64,
        )
        .unwrap();
        let path = opened.src.unwrap();
        #[cfg(feature = "ui")]
        let path = path
            .find("/preview/")
            .map(|i| path[i..].to_owned())
            .unwrap();
        let old = source(&path).unwrap();
        session.lock();
        assert!(source(&path).is_none());
        assert!(old.stream(0, 1, &mut Vec::new()).is_err());
        close();
    }
}
