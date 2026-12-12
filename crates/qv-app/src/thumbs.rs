// SPDX-License-Identifier: AGPL-3.0-or-later

//! Files thumbnails (0016 §6.4): the checks a stored or new thumbnail must
//! pass, what a file's content must be to get one, and the `qvmedia`
//! routes the page reads them through. `/thumb/<token>` serves a stored
//! thumbnail, read whole (at most [`THUMB_MAX`]) with its complete hash
//! verified and checked again on every request. `/make/<token>` serves the
//! content one thumbnail is being made from, as individually authenticated
//! ranges. Tokens are random and belong to one workspace; they are dropped
//! when Files is left, on lock and when thumbnails are turned off, and
//! every read is bound to the session that issued them.
use std::sync::{Mutex, PoisonError, Weak};

use ctutils::CtEq;
use qv_core::{AttachmentHandle, SecretBytes, Session};
use zeroize::Zeroizing;

use crate::controller::AppError;
use crate::preview::{Kind, RANGE_MAX, image_dimensions, sniff};

/// The largest stored thumbnail: the page protocol's `Secret` bound.
pub const THUMB_MAX: usize = 32 * 1024;
/// The largest thumbnail side accepted, in pixels.
pub const EDGE_MAX: u32 = 512;
/// The longest side the page draws a new thumbnail at. Read by the page
/// bridge (`ui` feature) only, like the items below so marked.
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
pub const MAKE_EDGE: u32 = 320;
/// The largest image a thumbnail is made from, in bytes (the viewer's
/// in-memory image limit).
pub const IMAGE_BYTES_MAX: u64 = 64 * 1024 * 1024;
/// The largest decoded image (RGBA) a thumbnail is made from.
pub const DECODED_MAX: u64 = 256 * 1024 * 1024;
/// The most stored thumbnails with a live route at once.
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
pub const MAX_ROUTES: usize = crate::files::MAX_FILES;

/// A stored or new thumbnail's type, when it passes 0016 §6.4: JPEG, PNG
/// or WebP by content, 1 to [`THUMB_MAX`] bytes, and dimensions from its
/// headers of at most [`EDGE_MAX`] each way.
pub fn check(bytes: &[u8]) -> Result<&'static str, AppError> {
    if bytes.is_empty() || bytes.len() > THUMB_MAX {
        return Err(AppError::InvalidInput);
    }
    let (kind, mime) = sniff(bytes);
    if kind != Kind::Image || !matches!(mime, "image/jpeg" | "image/png" | "image/webp") {
        return Err(AppError::InvalidInput);
    }
    match image_dimensions(bytes, mime) {
        Some((w, h)) if w <= EDGE_MAX && h <= EDGE_MAX => Ok(mime),
        _ => Err(AppError::InvalidInput),
    }
}

/// Whether content whose first bytes are `head` (at most 64 KiB) and whose
/// size is `size` gets a thumbnail (0016 §6.4): an allowed image within the
/// byte and decoded-size limits, or an allowed video. Its kind and type.
pub fn eligible(head: &[u8], size: u64) -> Option<(Kind, &'static str)> {
    let (kind, mime) = sniff(head);
    match kind {
        Kind::Video => Some((kind, mime)),
        Kind::Image if size <= IMAGE_BYTES_MAX => {
            let (w, h) = image_dimensions(head, mime)?;
            let decoded = u64::from(w).checked_mul(u64::from(h))?.checked_mul(4)?;
            (decoded <= DECODED_MAX).then_some((kind, mime))
        }
        _ => None,
    }
}

struct Route {
    owner: u64,
    token: SecretBytes,
    session: Weak<Session>,
    handle: AttachmentHandle,
}

struct Make {
    route: Route,
    total: u64,
    mime: &'static str,
}

struct Registry {
    thumbs: Vec<Route>,
    /// At most one per owner.
    make: Vec<Make>,
}

static ROUTES: Mutex<Registry> = Mutex::new(Registry {
    thumbs: Vec::new(),
    make: Vec::new(),
});
static OWNERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A new owner for one workspace's routes, so dropping them never touches
/// another workspace's.
pub(crate) fn owner() -> u64 {
    OWNERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

fn routes() -> std::sync::MutexGuard<'static, Registry> {
    ROUTES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn url(prefix: &str, token: &SecretBytes) -> Zeroizing<String> {
    let mut route = Zeroizing::new(String::with_capacity(48));
    route.push_str(prefix);
    for byte in token.expose_secret() {
        route.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
        route.push(char::from(b"0123456789abcdef"[usize::from(byte & 15)]));
    }
    #[cfg(feature = "desktop")]
    {
        crate::bridge::media::url(&route)
    }
    #[cfg(not(feature = "desktop"))]
    {
        route
    }
}

/// The route of a stored thumbnail, the same one for as long as it lives,
/// so tiles do not reload. `None` when [`MAX_ROUTES`] are live.
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
pub(crate) fn thumb_url(
    owner: u64,
    session: &Weak<Session>,
    handle: AttachmentHandle,
) -> Option<Zeroizing<String>> {
    let mut r = routes();
    if let Some(route) = r
        .thumbs
        .iter()
        .find(|t| t.owner == owner && t.handle == handle && t.session.ptr_eq(session))
    {
        return Some(url("/thumb/", &route.token));
    }
    if r.thumbs.len() >= MAX_ROUTES {
        return None;
    }
    let token = SecretBytes::random(16).ok()?;
    let out = url("/thumb/", &token);
    r.thumbs.push(Route {
        owner,
        token,
        session: session.clone(),
        handle,
    });
    Some(out)
}

/// The route of the content a thumbnail is being made from; replaces the
/// previous one.
pub(crate) fn make_url(
    owner: u64,
    session: &Weak<Session>,
    handle: AttachmentHandle,
    total: u64,
    mime: &'static str,
) -> Option<Zeroizing<String>> {
    let token = SecretBytes::random(16).ok()?;
    let out = url("/make/", &token);
    let mut r = routes();
    r.make.retain(|m| m.route.owner != owner);
    r.make.push(Make {
        route: Route {
            owner,
            token,
            session: session.clone(),
            handle,
        },
        total,
        mime,
    });
    Some(out)
}

/// Ends an owner's making route.
pub(crate) fn end_make(owner: u64) {
    routes().make.retain(|m| m.route.owner != owner);
}

/// Drops an owner's routes (Files left, thumbnails turned off).
pub(crate) fn revoke(owner: u64) {
    let mut r = routes();
    r.thumbs.retain(|t| t.owner != owner);
    r.make.retain(|m| m.route.owner != owner);
}

/// Drops the routes of every locked or closed session (on lock).
pub(crate) fn prune() {
    let open = |route: &Route| route.session.upgrade().is_some_and(|s| !s.is_locked());
    let mut r = routes();
    r.thumbs.retain(open);
    r.make.retain(|m| open(&m.route));
}

/// The token a route path names.
fn token(path: &str, prefix: &str) -> Option<SecretBytes> {
    let hex = path.strip_prefix(prefix)?;
    if hex.len() != 32 {
        return None;
    }
    let digit = |b| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    let mut decoded = SecretBytes::zeroed(16);
    for (out, pair) in decoded
        .expose_secret_mut()
        .iter_mut()
        .zip(hex.as_bytes().as_chunks::<2>().0)
    {
        *out = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    Some(decoded)
}

fn same(a: &SecretBytes, b: &SecretBytes) -> bool {
    a.expose_secret().ct_eq(b.expose_secret()).to_bool()
}

/// A live session's handle for a route.
fn live(route: &Route) -> Option<(std::sync::Arc<Session>, AttachmentHandle)> {
    let session = route.session.upgrade().filter(|s| !s.is_locked())?;
    Some((session, route.handle))
}

/// A stored thumbnail, read whole with its hash verified and checked.
fn stored(path: &str) -> Option<(SecretBytes, &'static str)> {
    let asked = token(path, "/thumb/")?;
    let (session, handle) = {
        let r = routes();
        // Every token is compared, so the time taken names none of them.
        let mut found = None;
        for t in &r.thumbs {
            if same(&t.token, &asked) && found.is_none() {
                found = Some(live(t));
            }
        }
        found.flatten()?
    };
    let mut out = Bounded::new();
    session.save_attachment(handle, &mut out, None).ok()?;
    let len = out.len;
    let bytes = out.bytes;
    let mime = check(&bytes.expose_secret()[..len]).ok()?;
    let exact = SecretBytes::try_init(len, |b| {
        b.copy_from_slice(&bytes.expose_secret()[..len]);
        Ok::<(), ()>(())
    })
    .ok()?;
    Some((exact, mime))
}

/// A writer that keeps at most [`THUMB_MAX`] bytes in protected memory and
/// fails beyond that.
struct Bounded {
    bytes: SecretBytes,
    len: usize,
}

impl Bounded {
    fn new() -> Self {
        Self {
            bytes: SecretBytes::zeroed(THUMB_MAX),
            len: 0,
        }
    }
}

impl std::io::Write for Bounded {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let end = self
            .len
            .checked_add(data.len())
            .filter(|e| *e <= THUMB_MAX)
            .ok_or(std::io::ErrorKind::InvalidData)?;
        self.bytes.expose_secret_mut()[self.len..end].copy_from_slice(data);
        self.len = end;
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The making route's session, handle, type and size.
fn making(path: &str) -> Option<(std::sync::Arc<Session>, AttachmentHandle, &'static str, u64)> {
    let asked = token(path, "/make/")?;
    let r = routes();
    let mut found = None;
    for m in &r.make {
        if same(&m.route.token, &asked) && found.is_none() {
            found = Some(m);
        }
    }
    let m = found?;
    let (session, handle) = live(&m.route)?;
    Some((session, handle, m.mime, m.total))
}

/// A route's type and size.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) fn describe(path: &str) -> Option<(&'static str, u64)> {
    if path.starts_with("/thumb/") {
        let (bytes, mime) = stored(path)?;
        Some((mime, bytes.len() as u64))
    } else {
        let (_, _, mime, total) = making(path)?;
        Some((mime, total))
    }
}

/// One range of a route, at most 64 KiB, in protected memory.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) fn read(path: &str, offset: u64, length: usize) -> Option<SecretBytes> {
    if length > RANGE_MAX {
        return None;
    }
    if path.starts_with("/thumb/") {
        let (bytes, _) = stored(path)?;
        let start = usize::try_from(offset).ok()?;
        let end = start.checked_add(length)?;
        let part = bytes.expose_secret().get(start..end)?;
        return SecretBytes::try_init(part.len(), |b| {
            b.copy_from_slice(part);
            Ok::<(), ()>(())
        })
        .ok();
    }
    let (session, handle, _, total) = making(path)?;
    let end = offset.checked_add(length as u64).filter(|e| *e <= total)?;
    let mut out = SecretBytes::zeroed(length);
    let mut at = offset;
    let mut filled = 0usize;
    while at < end {
        // One stored chunk per read (64 KiB, 0004 §3.3).
        let boundary = RANGE_MAX as u64 - at % RANGE_MAX as u64;
        let count = usize::try_from((end - at).min(boundary)).ok()?;
        let part = session.attachment_range(handle, at, count, None).ok()?;
        if part.is_empty() {
            return None;
        }
        out.expose_secret_mut()[filled..filled + part.len()].copy_from_slice(part.expose_secret());
        filled += part.len();
        at += part.len() as u64;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0]);
        b
    }

    fn jpeg(w: u16, h: u16) -> Vec<u8> {
        let mut b = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8];
        b.extend_from_slice(&h.to_be_bytes());
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&[1, 1, 0x11, 0]);
        b
    }

    #[test]
    fn thumbnails_are_checked_by_content_size_and_dimensions() {
        assert_eq!(check(&jpeg(320, 240)).unwrap(), "image/jpeg");
        assert_eq!(check(&png(512, 512)).unwrap(), "image/png");
        for bad in [
            Vec::new(),
            jpeg(513, 10),
            png(10, 600),
            png(0, 10),
            b"GIF89a\x10\0\x10\0".to_vec(),
            b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(),
            b"plain text".to_vec(),
        ] {
            assert!(check(&bad).is_err());
        }
        let mut big = jpeg(10, 10);
        big.resize(THUMB_MAX + 1, 0);
        assert!(check(&big).is_err());
        big.truncate(THUMB_MAX);
        assert!(check(&big).is_ok());
    }

    #[test]
    fn only_bounded_images_and_videos_get_one() {
        assert_eq!(
            eligible(&png(4000, 3000), 5_000_000),
            Some((Kind::Image, "image/png"))
        );
        // 8192 × 8192 × 4 = 256 MiB is the limit; one more row is over.
        assert!(eligible(&png(8192, 8192), 1_000).is_some());
        assert!(eligible(&png(8192, 8193), 1_000).is_none());
        assert!(eligible(&png(10, 10), IMAGE_BYTES_MAX + 1).is_none());
        // An image whose dimensions cannot be read gets none.
        assert!(eligible(b"\xff\xd8\xff\xe0", 100).is_none());
        let mp4 = b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom";
        assert_eq!(eligible(mp4, u64::MAX).map(|k| k.0), Some(Kind::Video));
        assert!(eligible(b"ID3\x04", 10).is_none());
        assert!(eligible(b"%PDF-1.7", 10).is_none());
    }

    #[test]
    fn routes_need_their_exact_token() {
        assert!(token("/thumb/0123456789abcdef0123456789abcdef", "/thumb/").is_some());
        for bad in [
            "/thumb/0123456789ABCDEF0123456789abcdef",
            "/thumb/0123456789abcdef0123456789abcde",
            "/make/0123456789abcdef0123456789abcdef",
            "/thumb/../0123456789abcdef0123456789ab",
        ] {
            assert!(token(bad, "/thumb/").is_none(), "{bad}");
        }
        // Random tokens never match a made-up one.
        assert!(describe("/thumb/0123456789abcdef0123456789abcdef").is_none());
        assert!(read("/make/0123456789abcdef0123456789abcdef", 0, 10).is_none());
    }
}
