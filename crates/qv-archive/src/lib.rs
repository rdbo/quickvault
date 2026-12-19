// SPDX-License-Identifier: AGPL-3.0-or-later

//! Archive reading for in-app previews (0003 §6.4, plan 0089).
//!
//! A key-free hostile-input boundary: it lists and reads ZIP archives
//! (stored and deflate entries, ZIP64), TAR archives (ustar, GNU, PAX),
//! plain or inside a gzip, xz, bzip2 or zstd stream, and single compressed
//! files, through a caller's `Read + Seek`. Every count, length and size is
//! checked against the bounds below before anything is allocated from it.
//! Names are vault content: they live in [`Zeroizing`] strings, and no
//! error carries content. Decompressor state is ordinary heap (0008 §4.4).
use std::cell::Cell;
use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::rc::Rc;

use zeroize::Zeroizing;

mod names;
mod stream;
mod tar;
mod zip;

/// Entries (files and folders) listed at most.
pub const ENTRIES_MAX: usize = 20_000;
/// Bytes of names kept at most.
pub const NAMES_MAX: usize = 4 * 1024 * 1024;
/// A path's bytes at most; longer entries are not listed.
pub const PATH_MAX: usize = 4_096;
/// A path part's bytes at most; entries with a longer part are not listed.
pub const PART_MAX: usize = 255;
/// Decompressed bytes read through a compressed stream per pass.
pub const STREAM_MAX: u64 = 16 * 1024 * 1024 * 1024;
/// A ZIP central directory's bytes at most.
pub const DIRECTORY_MAX: u64 = 64 * 1024 * 1024;
/// TAR headers walked per pass, including links, long names and PAX headers.
pub const HEADERS_MAX: usize = 80_000;
/// Memory a decompressor may ask for (xz dictionary, zstd window).
pub const WINDOW_MAX: u64 = 128 * 1024 * 1024;

/// The container, from the first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    /// A ZIP archive.
    Zip,
    /// An uncompressed TAR archive.
    Tar,
    /// A gzip stream.
    Gzip,
    /// An xz stream.
    Xz,
    /// A bzip2 stream.
    Bzip2,
    /// A zstd stream.
    Zstd,
}

/// Identifies an archive from its first bytes (at least 262 for TAR).
pub fn detect(head: &[u8]) -> Option<Container> {
    let at = |i: usize, sig: &[u8]| head.get(i..i + sig.len()) == Some(sig);
    if at(0, b"PK\x03\x04") || at(0, b"PK\x05\x06") {
        Some(Container::Zip)
    } else if at(0, b"\x1f\x8b\x08") {
        Some(Container::Gzip)
    } else if at(0, b"\xfd7zXZ\x00") {
        Some(Container::Xz)
    } else if at(0, b"BZh") && matches!(head.get(3), Some(b'1'..=b'9')) && at(4, b"1AY&SY") {
        Some(Container::Bzip2)
    } else if at(0, b"\x28\xb5\x2f\xfd") {
        Some(Container::Zstd)
    } else if at(257, b"ustar") {
        Some(Container::Tar)
    } else {
        None
    }
}

/// What an opened archive is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// A ZIP archive.
    Zip,
    /// An uncompressed TAR.
    Tar,
    /// A gzip-compressed TAR.
    TarGz,
    /// An xz-compressed TAR.
    TarXz,
    /// A bzip2-compressed TAR.
    TarBz2,
    /// A zstd-compressed TAR.
    TarZst,
    /// A single gzip-compressed file.
    Gz,
    /// A single xz-compressed file.
    Xz,
    /// A single bzip2-compressed file.
    Bz2,
    /// A single zstd-compressed file.
    Zst,
}

/// Why an archive or one of its files cannot be read. No content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveError {
    /// Malformed, truncated or inconsistent.
    Damaged,
    /// One part of a split (multi-disk) archive.
    Split,
    /// A ZIP-based document (Office Open XML, OpenDocument, EPUB).
    Document,
    /// The caller's cancel function said stop.
    Cancelled,
    /// The caller's reader failed.
    Read,
    /// The file is larger than the limit asked for.
    TooLarge,
    /// The file is password-protected or uses an unsupported method.
    Unreadable,
}

/// Whether a listed file can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Readable.
    Ok,
    /// Password-protected (ZIP encryption).
    Protected,
    /// A compression method or TAR type this reader does not support.
    Unsupported,
}

/// A folder, named by an entry or implied by a path. Folder 0 is the top.
pub struct Folder {
    /// The last part of its path; empty for the top.
    pub name: Zeroizing<String>,
    /// The folder it is in (0 for the top itself).
    pub parent: u32,
}

/// A listed file. No `Debug`: names are vault content.
pub struct File {
    /// The last part of its path.
    pub name: Zeroizing<String>,
    /// The folder it is in.
    pub folder: u32,
    /// Its size; `None` for a single compressed file of unknown size.
    pub size: Option<u64>,
    /// Whether it can be read.
    pub state: State,
    at: Location,
}

/// Where a file's content is.
#[derive(Clone, Copy)]
enum Location {
    /// A ZIP entry: local header offset, compressed size, method, CRC-32,
    /// and the offset its data must end before.
    Zip {
        header: u64,
        packed: u64,
        method: u16,
        crc: u32,
        bound: u64,
    },
    /// A TAR member's data, at an offset of the (decompressed) TAR stream.
    Tar { data: u64 },
    /// The whole decompressed stream.
    Single,
}

/// An archive's listing.
pub struct Index {
    format: Format,
    folders: Vec<Folder>,
    files: Vec<File>,
    hidden: usize,
    cut: bool,
}

/// Bounds, adjustable in tests.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Limits {
    pub entries: usize,
    pub stream: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            entries: ENTRIES_MAX,
            stream: STREAM_MAX,
        }
    }
}

impl Index {
    /// Lists the archive in `r` (`len` bytes): the ZIP central directory,
    /// or the TAR headers (through the decompressor for streams). `cancel`
    /// is polled on every read.
    pub fn open<R: Read + Seek>(
        r: &mut R,
        len: u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Index, ArchiveError> {
        Self::open_limited(r, len, cancel, Limits::default())
    }

    #[doc(hidden)]
    pub fn open_limited<R: Read + Seek>(
        r: &mut R,
        len: u64,
        cancel: &dyn Fn() -> bool,
        limits: Limits,
    ) -> Result<Index, ArchiveError> {
        let mut g = Guard::new(r, cancel);
        let result = (|| {
            let mut head = [0u8; 512];
            let n = read_up_to(&mut g, &mut head)?;
            let container = detect(&head[..n]).ok_or(ArchiveError::Damaged)?;
            g.seek(SeekFrom::Start(0))?;
            match container {
                Container::Zip => zip::list(&mut g, len, limits),
                Container::Tar => {
                    tar::list(&mut tar::Seeking::new(&mut g, len), Format::Tar, limits)
                }
                c => stream::list(&mut g, c, limits),
            }
        })();
        g.result(result)
    }

    /// What the archive is.
    pub fn format(&self) -> Format {
        self.format
    }
    /// Folder 0 is the top.
    pub fn folders(&self) -> &[Folder] {
        &self.folders
    }
    /// The listed files.
    pub fn files(&self) -> &[File] {
        &self.files
    }
    /// Entries not listed: links, devices, FIFOs, unsafe or overlong names.
    pub fn hidden(&self) -> usize {
        self.hidden
    }
    /// The listing stopped at a bound.
    pub fn cut(&self) -> bool {
        self.cut
    }

    /// Writes file `i`'s content to `out`: `TooLarge` past `limit` bytes,
    /// `Damaged` when it does not match its declared size or CRC-32,
    /// `Unreadable` for a protected or unsupported file. Returns the bytes
    /// written.
    pub fn read<R: Read + Seek>(
        &self,
        r: &mut R,
        i: usize,
        out: &mut dyn Write,
        limit: u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<u64, ArchiveError> {
        let file = self.files.get(i).ok_or(ArchiveError::Damaged)?;
        if file.state != State::Ok {
            return Err(ArchiveError::Unreadable);
        }
        if file.size.is_some_and(|s| s > limit) {
            return Err(ArchiveError::TooLarge);
        }
        let mut g = Guard::new(r, cancel);
        let result = (|| match file.at {
            Location::Zip { .. } => {
                let mut content = zip::content(&mut g, file)?;
                copy(&mut content, out, limit)
            }
            Location::Tar { data } => {
                let size = file.size.ok_or(ArchiveError::Damaged)?;
                if self.format == Format::Tar {
                    g.seek(SeekFrom::Start(data))?;
                    return copy(&mut Exact::new(&mut g, size), out, limit);
                }
                let mut feed = self.tar_feed(&mut g)?;
                feed.skip_to(data)?;
                copy(&mut Exact::new(&mut feed, size), out, limit)
            }
            Location::Single => {
                let mut content = stream::single(&mut g, self.format)?;
                copy(&mut content, out, limit)
            }
        })();
        g.result(result)
    }

    /// Passes every readable file to `f` in archive order, in one pass (a
    /// compressed TAR is decompressed once). The reader `f` gets fails
    /// past `limit` bytes and when the content does not match what the
    /// archive declares; files over `limit` are not passed.
    pub fn each<R: Read + Seek, E: From<ArchiveError>>(
        &self,
        r: &mut R,
        limit: u64,
        cancel: &dyn Fn() -> bool,
        f: &mut dyn FnMut(usize, &mut dyn Read) -> Result<(), E>,
    ) -> Result<(), E> {
        let wanted = |file: &File| file.state == State::Ok && file.size.is_none_or(|s| s <= limit);
        let mut g = Guard::new(r, cancel);
        let why = g.why();
        let mut order: Vec<usize> = (0..self.files.len())
            .filter(|&i| wanted(&self.files[i]))
            .collect();
        order.sort_by_key(|&i| match self.files[i].at {
            Location::Zip { header, .. } => header,
            Location::Tar { data } => data,
            Location::Single => 0,
        });
        match self.format {
            Format::Zip => {
                for i in order {
                    let mut content = why.settle::<_, E>(zip::content(&mut g, &self.files[i]))?;
                    let result = f(i, &mut Capped::new(&mut content, limit));
                    drop(content);
                    why.settle::<_, E>(Ok(()))?;
                    result?;
                }
                Ok(())
            }
            Format::Gz | Format::Xz | Format::Bz2 | Format::Zst => {
                for i in order {
                    let mut content = why.settle::<_, E>(stream::single(&mut g, self.format))?;
                    let result = f(i, &mut Capped::new(&mut content, limit));
                    drop(content);
                    why.settle::<_, E>(Ok(()))?;
                    result?;
                }
                Ok(())
            }
            Format::Tar => {
                for i in order {
                    let file = &self.files[i];
                    let (Location::Tar { data }, Some(size)) = (file.at, file.size) else {
                        continue;
                    };
                    why.settle::<_, E>(g.seek(SeekFrom::Start(data)).map_err(ArchiveError::from))?;
                    let result = f(i, &mut Exact::new(&mut g, size));
                    why.settle::<_, E>(Ok(()))?;
                    result?;
                }
                Ok(())
            }
            Format::TarGz | Format::TarXz | Format::TarBz2 | Format::TarZst => {
                let mut feed = why.settle::<_, E>(self.tar_feed(&mut g))?;
                for i in order {
                    let file = &self.files[i];
                    let (Location::Tar { data }, Some(size)) = (file.at, file.size) else {
                        continue;
                    };
                    why.settle::<_, E>(feed.skip_to(data))?;
                    let result = f(i, &mut Exact::new(&mut feed, size));
                    why.settle::<_, E>(Ok(()))?;
                    result?;
                }
                // The stream's own checks run at its end.
                why.settle::<_, E>(tar::Walk::drain(&mut feed))
            }
        }
    }

    /// A reader of the TAR stream (decompressed when needed) from its start.
    fn tar_feed<'a, 'b: 'a, R: Read + Seek + 'a>(
        &self,
        g: &'a mut Guard<'b, R>,
    ) -> Result<tar::Feed<'a>, ArchiveError> {
        g.seek(SeekFrom::Start(0))?;
        Ok(tar::Feed::new(stream::decoder(g, self.format)?, STREAM_MAX))
    }
}

/// The listing being built: folders by path, files, bounds.
struct Tree {
    folders: Vec<Folder>,
    by_path: HashMap<Key, u32>,
    files: Vec<File>,
    names: usize,
    hidden: usize,
    cut: bool,
    entries: usize,
}
impl Tree {
    fn new(limits: Limits) -> Self {
        Self {
            folders: vec![Folder {
                name: Zeroizing::new(String::new()),
                parent: 0,
            }],
            by_path: HashMap::new(),
            files: Vec::new(),
            names: 0,
            hidden: 0,
            cut: false,
            entries: limits.entries,
        }
    }
    /// Room for one more entry named `name`; marks the listing cut when not.
    fn room(&mut self, name: &str) -> bool {
        if self.folders.len() + self.files.len() >= self.entries
            || self.names + name.len() > NAMES_MAX
        {
            self.cut = true;
            return false;
        }
        true
    }
    /// The folder for `parts`, made with its parents as needed.
    fn folder(&mut self, parts: &[Zeroizing<String>]) -> Option<u32> {
        let mut at = 0u32;
        for part in parts {
            if let Some(&id) = self.by_path.get(&Key(at, part.clone())) {
                at = id;
                continue;
            }
            if !self.room(part) {
                return None;
            }
            let id = u32::try_from(self.folders.len()).ok()?;
            self.names += part.len();
            self.folders.push(Folder {
                name: part.clone(),
                parent: at,
            });
            self.by_path.insert(Key(at, part.clone()), id);
            at = id;
        }
        Some(at)
    }
    /// Adds an entry whose raw path is `parts` (already split and checked):
    /// a folder, or a file with its size, state and location.
    fn add(
        &mut self,
        parts: Option<Vec<Zeroizing<String>>>,
        file: Option<(Option<u64>, State, Location)>,
    ) {
        let Some(mut parts) = parts else {
            self.hidden += 1;
            return;
        };
        // macOS resource forks are not content.
        if parts.first().is_some_and(|p| p.as_str() == "__MACOSX") {
            return;
        }
        match file {
            None => {
                let _ = self.folder(&parts);
            }
            Some((size, state, at)) => {
                let Some(name) = parts.pop() else {
                    self.hidden += 1;
                    return;
                };
                let Some(folder) = self.folder(&parts) else {
                    return;
                };
                if !self.room(&name) {
                    return;
                }
                self.names += name.len();
                self.files.push(File {
                    name,
                    folder,
                    size,
                    state,
                    at,
                });
            }
        }
    }
    fn finish(self, format: Format) -> Index {
        Index {
            format,
            folders: self.folders,
            files: self.files,
            hidden: self.hidden,
            cut: self.cut,
        }
    }
}

/// A folder's parent and name, as a map key.
#[derive(PartialEq, Eq)]
struct Key(u32, Zeroizing<String>);
impl std::hash::Hash for Key {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.0.hash(h);
        self.1.as_str().hash(h);
    }
}

/// The caller's reader, with the cancel check and a record of why reading
/// stopped, so a decompressor's error maps to the right [`ArchiveError`].
struct Guard<'a, R> {
    inner: &'a mut R,
    cancel: &'a dyn Fn() -> bool,
    failed: Why,
}
/// Why the caller's reader stopped, shared with whoever holds the guard.
#[derive(Clone, Default)]
struct Why(Rc<Cell<Option<ArchiveError>>>);
impl Why {
    /// A failure of the caller's reader or a cancel wins over what the
    /// parser made of it.
    fn settle<T, E: From<ArchiveError>>(&self, result: Result<T, ArchiveError>) -> Result<T, E> {
        match (result, self.0.get()) {
            (Ok(v), None) => Ok(v),
            (_, Some(why)) => Err(E::from(why)),
            (Err(e), None) => Err(E::from(e)),
        }
    }
    fn get(&self) -> Option<ArchiveError> {
        self.0.get()
    }
    fn set(&self, why: ArchiveError) {
        if self.0.get().is_none() {
            self.0.set(Some(why));
        }
    }
}
impl<'a, R: Read + Seek> Guard<'a, R> {
    fn new(inner: &'a mut R, cancel: &'a dyn Fn() -> bool) -> Self {
        Self {
            inner,
            cancel,
            failed: Why::default(),
        }
    }
    fn why(&self) -> Why {
        self.failed.clone()
    }
    fn result<T>(&self, result: Result<T, ArchiveError>) -> Result<T, ArchiveError> {
        self.failed.settle(result)
    }
    fn fail(&self, why: ArchiveError) -> io::Error {
        self.failed.set(why);
        io::Error::other("archive source")
    }
}
impl<R: Read + Seek> Read for Guard<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(why) = self.failed.get() {
            return Err(self.fail(why));
        }
        if (self.cancel)() {
            return Err(self.fail(ArchiveError::Cancelled));
        }
        self.inner
            .read(buf)
            .map_err(|_| self.fail(ArchiveError::Read))
    }
}
impl<R: Read + Seek> Seek for Guard<'_, R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        if let Some(why) = self.failed.get() {
            return Err(self.fail(why));
        }
        self.inner
            .seek(to)
            .map_err(|_| self.fail(ArchiveError::Read))
    }
}
impl From<io::Error> for ArchiveError {
    fn from(_: io::Error) -> Self {
        ArchiveError::Damaged
    }
}

/// Fills `buf` as far as the reader goes.
fn read_up_to(r: &mut impl Read, buf: &mut [u8]) -> Result<usize, ArchiveError> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(n)
}

/// Copies `r` to `out`, `TooLarge` past `limit` bytes.
fn copy(r: &mut dyn Read, out: &mut dyn Write, limit: u64) -> Result<u64, ArchiveError> {
    let mut buf = Zeroizing::new(vec![0u8; 64 * 1024]);
    let mut total = 0u64;
    loop {
        let n = match r.read(&mut buf) {
            Ok(0) => return Ok(total),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(
                    match e.get_ref().and_then(|e| e.downcast_ref::<Overflow>()) {
                        Some(_) => ArchiveError::TooLarge,
                        None => ArchiveError::Damaged,
                    },
                );
            }
        };
        total += n as u64;
        if total > limit {
            return Err(ArchiveError::TooLarge);
        }
        out.write_all(&buf[..n]).map_err(|_| ArchiveError::Read)?;
    }
}

/// The error a [`Capped`] reader gives past its limit.
#[derive(Debug)]
struct Overflow;
impl std::fmt::Display for Overflow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("over the limit")
    }
}
impl std::error::Error for Overflow {}

/// Fails once more than `left` bytes have been read.
struct Capped<R> {
    inner: R,
    left: u64,
}
impl<R: Read> Capped<R> {
    fn new(inner: R, left: u64) -> Self {
        Self { inner, left }
    }
}
impl<R: Read> Read for Capped<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n as u64 > self.left {
            return Err(io::Error::other(Overflow));
        }
        self.left -= n as u64;
        Ok(n)
    }
}

/// Exactly `size` bytes of `inner`: shorter is an error, not an end.
struct Exact<R> {
    inner: R,
    left: u64,
}
impl<R: Read> Exact<R> {
    fn new(inner: R, size: u64) -> Self {
        Self { inner, left: size }
    }
}
impl<R: Read> Read for Exact<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let want = buf
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let n = self.inner.read(&mut buf[..want])?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.left -= n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn detects_containers_by_content() {
        let mut tar = vec![0u8; 512];
        tar[257..262].copy_from_slice(b"ustar");
        assert_eq!(detect(b"PK\x03\x04rest"), Some(Container::Zip));
        assert_eq!(detect(b"PK\x05\x06rest"), Some(Container::Zip));
        assert_eq!(detect(b"\x1f\x8b\x08\x00"), Some(Container::Gzip));
        assert_eq!(detect(b"\xfd7zXZ\x00\x00"), Some(Container::Xz));
        assert_eq!(detect(b"BZh91AY&SY"), Some(Container::Bzip2));
        assert_eq!(detect(b"BZh01AY&SY"), None);
        assert_eq!(detect(b"\x28\xb5\x2f\xfd"), Some(Container::Zstd));
        assert_eq!(detect(&tar), Some(Container::Tar));
        assert_eq!(detect(b"PK\x01\x02"), None);
        assert_eq!(detect(b"%PDF-1.7"), None);
        assert_eq!(detect(b""), None);
    }
}
