// SPDX-License-Identifier: AGPL-3.0-or-later

//! Archives in the viewer (0003 §6.4, 0016 §6.3; plan 0089): an archive
//! attachment lists as folders after its hash is verified; a file inside it
//! opens in protected memory (at most [`ENTRY_PREVIEW_MAX`]), saves as a
//! copy, or the whole archive becomes a Files folder. Archive bytes are
//! read only as individually authenticated ranges of the exact attachment
//! version; `qv-archive` parses them.
use std::cmp::Ordering;
use std::io::{Read, Seek, SeekFrom};

use qv_archive::{ArchiveError, Index, State};
use qv_core::{AttachmentHandle, CancelToken, SecretBytes, Session};

use crate::controller::{AppError, Controller, FormEpoch};
use crate::files::{self, FOLDER};
use crate::preview::{Kind, PreviewView, RANGE_MAX};
use crate::views::Z;
use crate::workspace::{Screen, WsAction, WsField, on_ws};

/// A file opened from an archive is at most this large.
pub(crate) const ENTRY_PREVIEW_MAX: u64 = 64 * 1024 * 1024;
/// Rows listed per archive folder (the Files space lists as many files).
pub(crate) const ROWS_MAX: usize = 5_000;
/// A file saved from an archive is at most this large (0003 §6.3).
pub(crate) const FILE_MAX: u64 = 2 * 1024 * 1024 * 1024;
/// A file Add to Files stores is at most this large: each is read into
/// protected memory first, because the vault cannot read the archive while
/// it stores a file (both take the one session lock).
pub(crate) const ADD_MAX: u64 = 256 * 1024 * 1024;

/// `Read + Seek` over an attachment's individually authenticated 64 KiB
/// ranges; the current chunk is kept in protected memory.
pub(crate) struct AttachmentReader<'a> {
    s: &'a Session,
    handle: AttachmentHandle,
    total: u64,
    pos: u64,
    chunk: Option<(u64, SecretBytes)>,
    cancel: Option<&'a CancelToken>,
}
impl<'a> AttachmentReader<'a> {
    pub(crate) fn new(
        s: &'a Session,
        handle: AttachmentHandle,
        total: u64,
        cancel: Option<&'a CancelToken>,
    ) -> Self {
        Self {
            s,
            handle,
            total,
            pos: 0,
            chunk: None,
            cancel,
        }
    }
}
impl Read for AttachmentReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.total || buf.is_empty() {
            return Ok(0);
        }
        let start = self.pos - self.pos % RANGE_MAX as u64;
        if self.chunk.as_ref().is_none_or(|(at, _)| *at != start) {
            self.chunk = None;
            let length = (self.total - start).min(RANGE_MAX as u64) as usize;
            let bytes = self
                .s
                .attachment_range(self.handle, start, length, self.cancel)
                .map_err(|_| std::io::Error::other("attachment range"))?;
            if bytes.len() != length {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            self.chunk = Some((start, bytes));
        }
        let Some((at, bytes)) = self.chunk.as_ref() else {
            return Ok(0);
        };
        let from = (self.pos - at) as usize;
        let n = (bytes.len() - from).min(buf.len());
        buf[..n].copy_from_slice(&bytes.expose_secret()[from..from + n]);
        self.pos += n as u64;
        Ok(n)
    }
}
impl Seek for AttachmentReader<'_> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.total.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        }
        .ok_or(std::io::ErrorKind::InvalidInput)?;
        self.pos = pos;
        Ok(pos)
    }
}

/// An open archive: its listing, bound to the exact attachment version.
pub(crate) struct OpenArchive {
    pub(crate) index: Index,
    pub(crate) handle: AttachmentHandle,
    pub(crate) total: u64,
    /// Changes with every archive opened, so a late result for an earlier
    /// one is not applied to a later one.
    pub(crate) serial: u64,
}

/// Why an archive shows no listing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveProblem {
    /// Damaged or using features the reader does not support.
    Damaged,
    /// One part of a split archive.
    Split,
}

/// An archive after its listing pass.
pub(crate) enum Listed {
    Index(Index),
    Problem(ArchiveProblem),
    /// A ZIP-based document: shown as an unsupported file.
    Document,
}

/// Lists the verified archive attachment `handle` of `size` bytes on the
/// worker (`prepare`'s second pass).
pub(crate) fn list(
    s: &Session,
    handle: AttachmentHandle,
    size: u64,
    cancel: Option<&CancelToken>,
) -> Result<Listed, AppError> {
    let mut reader = AttachmentReader::new(s, handle, size, cancel);
    let stop = || cancel.is_some_and(CancelToken::is_cancelled);
    match Index::open(&mut reader, size, &stop) {
        Ok(index) => Ok(Listed::Index(index)),
        Err(ArchiveError::Document) => Ok(Listed::Document),
        Err(ArchiveError::Split) => Ok(Listed::Problem(ArchiveProblem::Split)),
        Err(ArchiveError::Cancelled) => Err(AppError::Core(qv_core::CoreError::Cancelled)),
        Err(ArchiveError::Read) => Err(AppError::PreviewUnavailable),
        Err(_) => Ok(Listed::Problem(ArchiveProblem::Damaged)),
    }
}

/// One row of an archive folder's listing.
#[derive(Clone, PartialEq)]
pub struct ArchiveRow {
    /// A folder's or a file's index in the listing.
    pub id: u32,
    /// Escaped for display.
    pub name: Z,
    /// A folder row (`id` is a folder), or a file row.
    pub folder: bool,
    /// A file's size, if known.
    pub size: Option<u64>,
    /// A folder's direct contents.
    pub items: usize,
    /// Whether a file can be opened.
    pub state: State,
}

/// The renderer's view of an open archive.
#[derive(Clone, PartialEq)]
pub struct ArchiveView {
    /// The archive attachment's name, shown again when the listing returns.
    pub name: Z,
    /// The archive attachment's size.
    pub size: u64,
    /// The archive's place among its entry's attachments.
    pub at_index: usize,
    /// Its entry's attachment count.
    pub at_count: usize,
    /// The open archive this view belongs to (`OpenArchive::serial`).
    pub serial: u64,
    /// The folder listed (0: the top).
    pub folder: u32,
    /// The path to `folder` from the top: (folder, name) for each part.
    pub path: Vec<(u32, Z)>,
    /// The folder's contents: folders first, then files.
    pub rows: Vec<ArchiveRow>,
    /// Rows not listed past [`ROWS_MAX`].
    pub more: usize,
    /// Files in the whole archive.
    pub files: usize,
    /// Folders in the whole archive.
    pub folders: usize,
    /// The files' total known size.
    pub bytes: u64,
    /// Entries not listed (links, devices, unsafe names).
    pub hidden: usize,
    /// The listing stopped at a bound.
    pub cut: bool,
    /// The file shown, if one is open.
    pub open: Option<u32>,
    /// The file asked for is over [`ENTRY_PREVIEW_MAX`].
    pub too_large: bool,
    /// Why there is no listing.
    pub problem: Option<ArchiveProblem>,
}

/// Case-insensitive name order without allocating copies of the names.
fn by_name(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

/// The archive's name without its archive extension: the name of the
/// folder Add to Files makes, and of a single compressed file inside.
pub(crate) fn stem(name: &str) -> String {
    const ENDINGS: [&str; 15] = [
        ".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tgz", ".txz", ".tbz2", ".tbz", ".tzst",
        ".tar", ".zip", ".gz", ".xz", ".bz2", ".zst",
    ];
    let lower = name.to_ascii_lowercase();
    let cut = ENDINGS
        .iter()
        .find(|e| lower.ends_with(*e))
        .map_or(name.len(), |e| name.len() - e.len());
    name.get(..cut).unwrap_or(name).trim().to_owned()
}

/// A file's name for display: a single compressed file without a stored
/// name takes the archive's.
pub(crate) fn file_name(index: &Index, i: usize, archive: &str) -> String {
    let name = index.files()[i].name.as_str();
    if name.is_empty() {
        let stem = stem(archive);
        if stem.is_empty() {
            "content".to_owned()
        } else {
            stem
        }
    } else {
        name.to_owned()
    }
}

impl ArchiveView {
    /// A problem card: no listing.
    pub(crate) fn problem(name: Z, size: u64, at: (usize, usize), problem: ArchiveProblem) -> Self {
        Self {
            name,
            size,
            at_index: at.0,
            at_count: at.1,
            serial: 0,
            folder: 0,
            path: Vec::new(),
            rows: Vec::new(),
            more: 0,
            files: 0,
            folders: 0,
            bytes: 0,
            hidden: 0,
            cut: false,
            open: None,
            too_large: false,
            problem: Some(problem),
        }
    }

    /// The top folder of `archive`.
    pub(crate) fn new(archive: &OpenArchive, name: Z, size: u64, at: (usize, usize)) -> Self {
        let index = &archive.index;
        let mut view = Self {
            name,
            size,
            at_index: at.0,
            at_count: at.1,
            serial: archive.serial,
            folder: 0,
            path: Vec::new(),
            rows: Vec::new(),
            more: 0,
            files: index.files().len(),
            folders: index.folders().len().saturating_sub(1),
            bytes: index
                .files()
                .iter()
                .filter_map(|f| f.size)
                .fold(0, u64::saturating_add),
            hidden: index.hidden(),
            cut: index.cut(),
            open: None,
            too_large: false,
            problem: None,
        };
        view.show(index, 0);
        view
    }

    /// Lists `folder` (folders first, then files, by name ignoring case).
    pub(crate) fn show(&mut self, index: &Index, folder: u32) {
        let folders = index.folders();
        let files = index.files();
        let mut items = vec![0usize; folders.len()];
        for f in folders.iter().skip(1) {
            items[f.parent as usize] += 1;
        }
        for f in files {
            items[f.folder as usize] += 1;
        }
        let mut sub: Vec<u32> = (1..folders.len() as u32)
            .filter(|&id| folders[id as usize].parent == folder)
            .collect();
        sub.sort_by(|a, b| {
            by_name(&folders[*a as usize].name, &folders[*b as usize].name).then(a.cmp(b))
        });
        let mut inside = self.files_in(index, folder);
        let total = sub.len() + inside.len();
        let mut rows: Vec<ArchiveRow> = sub
            .into_iter()
            .map(|id| ArchiveRow {
                id,
                name: crate::views::z(&folders[id as usize].name),
                folder: true,
                size: None,
                items: items[id as usize],
                state: State::Ok,
            })
            .collect();
        inside.truncate(ROWS_MAX.saturating_sub(rows.len()));
        rows.truncate(ROWS_MAX);
        rows.extend(inside.into_iter().map(|i| ArchiveRow {
            id: i as u32,
            name: crate::views::z(&file_name(index, i, &self.name)),
            folder: false,
            size: files[i].size,
            items: 0,
            state: files[i].state,
        }));
        self.more = total - rows.len();
        self.rows = rows;
        self.folder = folder;
        let mut path = Vec::new();
        let mut at = folder;
        while at != 0 {
            let f = &folders[at as usize];
            path.push((at, crate::views::z(&f.name)));
            at = f.parent;
        }
        path.reverse();
        self.path = path;
    }

    /// The files of `folder` in listing order.
    fn files_in(&self, index: &Index, folder: u32) -> Vec<usize> {
        let files = index.files();
        let mut inside: Vec<usize> = (0..files.len())
            .filter(|&i| files[i].folder == folder)
            .collect();
        inside.sort_by(|a, b| {
            by_name(
                &file_name(index, *a, &self.name),
                &file_name(index, *b, &self.name),
            )
            .then(a.cmp(b))
        });
        inside
    }

    /// The readable files of the folder of file `i`, in listing order: what
    /// ← and → step through.
    pub(crate) fn siblings(&self, index: &Index, i: usize) -> Vec<usize> {
        let folder = index.files()[i].folder;
        self.files_in(index, folder)
            .into_iter()
            .filter(|&f| index.files()[f].state == State::Ok)
            .collect()
    }
}

/// File `i` of `archive`, decompressed into protected memory: its bytes,
/// or `None` when it is over [`ENTRY_PREVIEW_MAX`].
pub(crate) fn read_file(
    s: &Session,
    archive: &OpenArchive,
    i: usize,
    cancel: &CancelToken,
) -> Result<Option<SecretBytes>, AppError> {
    let file = archive.index.files().get(i).ok_or(AppError::InvalidInput)?;
    if file.state != State::Ok {
        return Err(AppError::InvalidInput);
    }
    if file.size.is_some_and(|n| n > ENTRY_PREVIEW_MAX) {
        return Ok(None);
    }
    let mut reader = AttachmentReader::new(s, archive.handle, archive.total, Some(cancel));
    let mut out = Gather::new(file.size);
    let stop = || cancel.is_cancelled();
    match archive
        .index
        .read(&mut reader, i, &mut out, ENTRY_PREVIEW_MAX, &stop)
    {
        Ok(_) => Ok(Some(out.finish())),
        Err(ArchiveError::TooLarge) => Ok(None),
        Err(ArchiveError::Cancelled) => Err(AppError::Core(qv_core::CoreError::Cancelled)),
        Err(_) => Err(AppError::PreviewUnavailable),
    }
}

/// Collects a file into protected memory: one buffer of the declared size,
/// or 1 MiB pieces joined at the end when the size is unknown.
struct Gather {
    exact: Option<(SecretBytes, usize)>,
    pieces: Vec<SecretBytes>,
    last: usize,
}
const PIECE: usize = 1024 * 1024;
impl Gather {
    fn new(size: Option<u64>) -> Self {
        Self {
            exact: size
                .and_then(|n| usize::try_from(n).ok())
                .map(|n| (SecretBytes::zeroed(n), 0)),
            pieces: Vec::new(),
            last: PIECE,
        }
    }
    fn finish(self) -> SecretBytes {
        if let Some((bytes, _)) = self.exact {
            return bytes;
        }
        let len = self.pieces.len().saturating_sub(1) * PIECE
            + if self.pieces.is_empty() { 0 } else { self.last };
        let mut out = SecretBytes::zeroed(len);
        let mut at = 0;
        for (n, piece) in self.pieces.iter().enumerate() {
            let take = if n + 1 == self.pieces.len() {
                self.last
            } else {
                PIECE
            };
            out.expose_secret_mut()[at..at + take].copy_from_slice(&piece.expose_secret()[..take]);
            at += take;
        }
        out
    }
    /// The gathered bytes in order, read in place.
    fn reader(&self) -> Slices<'_> {
        let parts = match &self.exact {
            Some((bytes, at)) => vec![&bytes.expose_secret()[..*at]],
            None => {
                let n = self.pieces.len();
                self.pieces
                    .iter()
                    .enumerate()
                    .map(|(k, p)| &p.expose_secret()[..if k + 1 == n { self.last } else { PIECE }])
                    .collect()
            }
        };
        Slices(parts.into())
    }
}
/// Reads a run of slices one after another.
struct Slices<'a>(std::collections::VecDeque<&'a [u8]>);
impl Read for Slices<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while let Some(front) = self.0.front_mut() {
            if front.is_empty() {
                self.0.pop_front();
                continue;
            }
            return front.read(buf);
        }
        Ok(0)
    }
}
impl std::io::Write for Gather {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if let Some((bytes, at)) = self.exact.as_mut() {
            let end = at
                .checked_add(data.len())
                .filter(|e| *e <= bytes.len())
                .ok_or(std::io::ErrorKind::InvalidData)?;
            bytes.expose_secret_mut()[*at..end].copy_from_slice(data);
            *at = end;
            return Ok(data.len());
        }
        let mut rest = data;
        while !rest.is_empty() {
            if self.last == PIECE {
                self.pieces.push(SecretBytes::zeroed(PIECE));
                self.last = 0;
            }
            let Some(piece) = self.pieces.last_mut() else {
                return Err(std::io::ErrorKind::InvalidData.into());
            };
            let n = (PIECE - self.last).min(rest.len());
            piece.expose_secret_mut()[self.last..self.last + n].copy_from_slice(&rest[..n]);
            self.last += n;
            rest = &rest[n..];
        }
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A count with thousands separators ("20,000").
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The name a saved copy of file `i` of the open archive `handle` suggests.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) fn suggested_name(
    c: &Controller,
    epoch: FormEpoch,
    handle: AttachmentHandle,
    i: u32,
) -> String {
    let archive_name = c
        .peek(epoch, |ws| {
            ws.preview
                .as_ref()
                .filter(|p| p.handle == handle)
                .and_then(|p| p.archive.as_ref())
                .map(|v| v.name.to_string())
        })
        .flatten()
        .unwrap_or_default();
    crate::preview::archive(handle)
        .filter(|a| (i as usize) < a.index.files().len())
        .map_or_else(
            || "file".to_owned(),
            |a| file_name(&a.index, i as usize, &archive_name),
        )
}

/// The open preview's archive view, when the preview is archive `handle`.
fn view_of(p: &mut PreviewView, handle: AttachmentHandle) -> Option<&mut ArchiveView> {
    if p.handle != handle {
        return None;
    }
    p.archive.as_mut()
}

/// Shows the archive's listing again in place of an open file.
fn back_to_listing(p: &mut PreviewView) -> Result<(), AppError> {
    let handle = p.handle;
    let Some(view) = p.archive.as_mut() else {
        return Err(AppError::InvalidInput);
    };
    crate::preview::show_listing(handle, view.serial)?;
    view.open = None;
    view.too_large = false;
    p.kind = Kind::Archive;
    p.mime = "application/octet-stream";
    p.src = None;
    p.text = None;
    p.cut = false;
    p.image_load = None;
    p.pdf = None;
    p.name = view.name.clone();
    p.size = view.size;
    p.index = view.at_index;
    p.count = view.at_count;
    Ok(())
}

/// The total declared size of what Add to Files would store, for the
/// large-total question.
pub(crate) fn declared(handle: AttachmentHandle) -> Option<u64> {
    let archive = crate::preview::archive(handle)?;
    Some(
        archive
            .index
            .files()
            .iter()
            .filter(|f| f.state == State::Ok)
            .filter_map(|f| f.size)
            .filter(|n| *n <= ADD_MAX)
            .fold(0, u64::saturating_add),
    )
}

/// Whether ← and → step inside an open archive (a file of it is shown).
pub(crate) fn stepping(c: &Controller, epoch: FormEpoch) -> bool {
    c.peek(epoch, |ws| {
        ws.preview
            .as_ref()
            .and_then(|p| p.archive.as_ref())
            .is_some_and(|v| v.open.is_some())
    })
    .unwrap_or(false)
}

/// The previous or next readable file of the open file's folder.
pub(crate) fn step(
    c: &Controller,
    epoch: FormEpoch,
    step: i8,
    over_budget: bool,
) -> Result<(), AppError> {
    let (handle, open, view) = c
        .peek(epoch, |ws| {
            let p = ws.preview.as_ref()?;
            let view = p.archive.clone()?;
            Some((p.handle, view.open?, view))
        })
        .flatten()
        .ok_or(AppError::InvalidInput)?;
    let archive = crate::preview::archive(handle).ok_or(AppError::PreviewUnavailable)?;
    let order = view.siblings(&archive.index, open as usize);
    if order.is_empty() {
        return Err(AppError::InvalidInput);
    }
    let n = order.len();
    let at = order.iter().position(|&i| i == open as usize).unwrap_or(0);
    let next = (at + n).wrapping_add_signed(isize::from(step)) % n;
    crate::ops::run(
        c,
        epoch,
        WsAction::ArchiveOpen(handle, order[next] as u32),
        over_budget,
    )
}

/// Archive actions (plan 0089).
pub(crate) fn run(c: &Controller, epoch: FormEpoch, action: WsAction) -> Result<(), AppError> {
    match action {
        WsAction::ArchiveFolder(handle, folder) => {
            let archive = crate::preview::archive(handle).ok_or(AppError::PreviewUnavailable)?;
            if folder as usize >= archive.index.folders().len() {
                return Err(AppError::InvalidInput);
            }
            c.with_ws(epoch, |ws, _| {
                let p = ws.preview.as_mut().ok_or(AppError::InvalidInput)?;
                let view = view_of(p, handle)
                    .filter(|v| v.serial == archive.serial)
                    .ok_or(AppError::InvalidInput)?;
                if view.open.is_some() {
                    back_to_listing(p)?;
                }
                let view = p.archive.as_mut().ok_or(AppError::InvalidInput)?;
                view.show(&archive.index, folder);
                Ok(())
            })
            .ok_or(AppError::InvalidInput)?
        }
        WsAction::ArchiveBack => c
            .with_ws(epoch, |ws, _| {
                let p = ws
                    .preview
                    .as_mut()
                    .filter(|p| p.archive.as_ref().is_some_and(|v| v.open.is_some()))
                    .ok_or(AppError::InvalidInput)?;
                back_to_listing(p)
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::ArchiveOpen(handle, i) => {
            let archive = crate::preview::archive(handle).ok_or(AppError::PreviewUnavailable)?;
            let i = i as usize;
            let file = archive.index.files().get(i).ok_or(AppError::InvalidInput)?;
            if file.state != State::Ok {
                return Err(AppError::InvalidInput);
            }
            let view = c
                .peek(epoch, |ws| {
                    let p = ws.preview.as_ref().filter(|p| p.handle == handle)?;
                    p.archive.clone().filter(|v| v.serial == archive.serial)
                })
                .flatten()
                .ok_or(AppError::InvalidInput)?;
            let name = crate::views::z(&file_name(&archive.index, i, &view.name));
            let order = view.siblings(&archive.index, i);
            let (index, count) = (order.iter().position(|&f| f == i).unwrap_or(0), order.len());
            let declared = file.size;
            let serial = archive.serial;
            c.run_op(epoch, None, move |s, token, _| {
                let shown = match read_file(s, &archive, i, token)? {
                    Some(bytes) => Some(crate::preview::prepare_bytes(bytes)?),
                    None => None,
                };
                Ok(Box::new(move |state: &mut crate::controller::State| {
                    let Some(ws) = state.workspace.as_mut() else {
                        return;
                    };
                    let current = ws.preview.as_ref().is_some_and(|p| {
                        p.handle == handle && p.archive.as_ref().is_some_and(|v| v.serial == serial)
                    });
                    if !current {
                        return;
                    }
                    let Some(p) = ws.preview.as_mut() else {
                        return;
                    };
                    let result = match shown {
                        // Over the preview bound: say so, offer saving.
                        None => crate::preview::show_listing(handle, serial).map(|()| {
                            p.kind = Kind::Unsupported;
                            p.mime = "application/octet-stream";
                            p.src = None;
                            p.text = None;
                            p.cut = false;
                            p.image_load = None;
                            p.pdf = None;
                            p.size = declared.unwrap_or(0);
                            true
                        }),
                        Some((prepared, memory)) => {
                            let size = memory.as_ref().map(|m| m.len() as u64);
                            crate::preview::open_file(prepared, memory, handle, serial).map(|o| {
                                p.kind = o.kind;
                                p.mime = o.mime;
                                p.src = o.src;
                                p.text = o.text;
                                p.cut = o.cut;
                                p.image_load = o.image_load;
                                p.pdf = o.pdf;
                                p.size = size.or(declared).unwrap_or(0);
                                false
                            })
                        }
                    };
                    match result {
                        Ok(too_large) => {
                            p.name = name;
                            p.index = index;
                            p.count = count;
                            if let Some(v) = p.archive.as_mut() {
                                v.open = Some(i as u32);
                                v.too_large = too_large;
                            }
                            // Each file starts without a Find query.
                            ws.inputs.remove(&WsField::PdfQuery);
                        }
                        Err(e) => ws.error = Some(e),
                    }
                }))
            })
        }
        WsAction::SaveArchiveFile(handle, i) => {
            let target = c
                .peek(epoch, crate::documents::attachment_target)
                .ok_or(AppError::InvalidInput)??;
            let archive = crate::preview::archive(handle).ok_or(AppError::PreviewUnavailable)?;
            let i = i as usize;
            let file = archive.index.files().get(i).ok_or(AppError::InvalidInput)?;
            if file.state != State::Ok {
                return Err(AppError::InvalidInput);
            }
            if file.size.is_some_and(|n| n > FILE_MAX) {
                return Err(AppError::TooLargeForApp);
            }
            c.run_op(epoch, None, move |s, token, ctl| {
                let mut sink = crate::documents::create_output(ctl, target, token)?;
                let mut reader = AttachmentReader::new(s, archive.handle, archive.total, Some(token));
                let stop = || token.is_cancelled();
                let result = archive
                    .index
                    .read(&mut reader, i, &mut sink, FILE_MAX, &stop)
                    .map_err(|_| AppError::PreviewUnavailable)
                    .and_then(|_| sink.finish());
                match result {
                    Ok(()) => Ok(on_ws(|ws| ws.notice = Some("File saved."))),
                    Err(_) => Ok(on_ws(|ws| {
                        ws.notice = Some(
                            "Saving failed; the chosen destination may contain incomplete plaintext.",
                        );
                    })),
                }
            })
        }
        WsAction::ArchiveToFiles(handle) => {
            let archive = crate::preview::archive(handle).ok_or(AppError::PreviewUnavailable)?;
            let (into, name) = c
                .peek(epoch, |ws| {
                    let p = ws.preview.as_ref().filter(|p| p.handle == handle)?;
                    let view = p.archive.as_ref().filter(|v| v.serial == archive.serial)?;
                    let into = match ws.screen {
                        Screen::Files(folder) => folder,
                        _ => None,
                    };
                    Some((into, view.name.clone()))
                })
                .flatten()
                .ok_or(AppError::InvalidInput)?;
            let index = &archive.index;
            let wanted = index
                .files()
                .iter()
                .filter(|f| f.state == State::Ok && f.size.is_none_or(|n| n <= ADD_MAX))
                .count();
            if wanted > files::MAX_FILES || index.folders().len() > files::MAX_FOLDERS {
                return Err(AppError::ArchiveTooBig);
            }
            let thumbs = c.thumbnails();
            c.run_op(epoch, None, move |s, token, _| {
                let outcome = add_to_files(s, &archive, into, &name, token)?;
                Ok(on_ws(move |ws| {
                    ws.notice = Some(match outcome.end {
                        End::Done if outcome.failed == 0 && outcome.big == 0 => "Added to Files.",
                        End::Done if outcome.failed == 0 => {
                            "Added to Files; files over 256 MB were left out. Save those with Save a copy."
                        }
                        End::Done => "Added to Files; some items couldn't be added.",
                        End::Stopped => "Adding stopped; what was added stays in Files.",
                    });
                    if thumbs && matches!(ws.screen, Screen::Files(_)) {
                        ws.thumb_queue.extend(outcome.added);
                    }
                }))
            })
        }
        _ => Err(AppError::InvalidInput),
    }
}

/// How Add to Files ended.
enum End {
    Done,
    Stopped,
}
struct Added {
    added: Vec<qv_core::EntryHandle>,
    failed: usize,
    /// Files over [`ADD_MAX`], left out.
    big: usize,
    end: End,
}
/// Why a pass over the archive stopped early.
enum Halt {
    Archive,
    Cancelled,
}
impl From<ArchiveError> for Halt {
    fn from(e: ArchiveError) -> Self {
        match e {
            ArchiveError::Cancelled => Halt::Cancelled,
            _ => Halt::Archive,
        }
    }
}

/// Stores the archive's folders and files under a new folder in `into`
/// (a single compressed file goes into `into` itself). Each folder and
/// each file is its own transaction (0016 §6.3).
fn add_to_files(
    s: &Session,
    archive: &OpenArchive,
    into: Option<qv_core::EntryHandle>,
    name: &str,
    token: &CancelToken,
) -> Result<Added, AppError> {
    use qv_archive::Format;
    let index = &archive.index;
    let root = s.root()?;
    let single = matches!(
        index.format(),
        Format::Gz | Format::Xz | Format::Bz2 | Format::Zst
    );
    let top = if single {
        into
    } else {
        let stem = stem(name);
        let title = if stem.is_empty() {
            "Archive"
        } else {
            stem.as_str()
        };
        Some(s.save_entry(files::new_item(s, root, FOLDER, title, into)?)?)
    };
    let mut made: Vec<Option<qv_core::EntryHandle>> = vec![None; index.folders().len()];
    if let Some(first) = made.first_mut() {
        *first = top;
    }
    let mut failed = index
        .files()
        .iter()
        .filter(|f| f.state != State::Ok)
        .count();
    let big = index
        .files()
        .iter()
        .filter(|f| f.state == State::Ok && f.size.is_some_and(|n| n > ADD_MAX))
        .count();
    let mut added = Vec::new();
    // A folder of the archive as a Files folder, its parents first.
    let mut folder_for = |id: u32| -> Result<Option<qv_core::EntryHandle>, AppError> {
        let mut chain = Vec::new();
        let mut at = id;
        while at != 0 && made[at as usize].is_none() {
            chain.push(at);
            at = index.folders()[at as usize].parent;
        }
        for id in chain.into_iter().rev() {
            let f = &index.folders()[id as usize];
            let parent = made[f.parent as usize];
            let folder = s.save_entry(files::new_item(s, root, FOLDER, &f.name, parent)?)?;
            made[id as usize] = Some(folder);
        }
        Ok(made[id as usize])
    };
    // Folders without files are made too.
    for id in 1..index.folders().len() as u32 {
        if token.is_cancelled() {
            return Ok(Added {
                added,
                failed,
                big,
                end: End::Stopped,
            });
        }
        folder_for(id)?;
    }
    let mut reader = AttachmentReader::new(s, archive.handle, archive.total, Some(token));
    let stop = || token.is_cancelled();
    let pass = index.each::<_, Halt>(&mut reader, ADD_MAX, &stop, &mut |i, r| {
        if token.is_cancelled() {
            return Err(Halt::Cancelled);
        }
        let file = &index.files()[i];
        // The whole file first: storing it holds the session lock, which
        // reading the archive's ranges also takes.
        let mut whole = Gather::new(file.size);
        if std::io::copy(r, &mut whole).is_err() {
            failed += 1;
            return Ok(());
        }
        let parent = folder_for(file.folder).map_err(|_| Halt::Archive)?;
        let title = file_name(index, i, name);
        match crate::file_ops::create_file(
            s,
            parent,
            &title,
            "application/octet-stream",
            &mut whole.reader(),
            token,
        ) {
            Ok(entry) => added.push(entry),
            Err(AppError::Core(qv_core::CoreError::Cancelled)) => return Err(Halt::Cancelled),
            Err(_) => failed += 1,
        }
        Ok(())
    });
    let end = match pass {
        Ok(()) => End::Done,
        Err(Halt::Cancelled) => End::Stopped,
        Err(Halt::Archive) => {
            failed += 1;
            End::Done
        }
    };
    Ok(Added {
        added,
        failed,
        big,
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_drop_archive_extensions_only() {
        assert_eq!(stem("photos.tar.gz"), "photos");
        assert_eq!(stem("Photos.TGZ"), "Photos");
        assert_eq!(stem("backup.zip"), "backup");
        assert_eq!(stem("notes.md.zst"), "notes.md");
        assert_eq!(stem("report.pdf"), "report.pdf");
        assert_eq!(stem(".zip"), "");
    }

    #[test]
    fn names_order_ignoring_case() {
        let mut names = vec!["beta", "Alpha", "alpha2", "Ärger", "ZED"];
        names.sort_by(|a, b| by_name(a, b));
        assert_eq!(names, ["Alpha", "alpha2", "beta", "ZED", "Ärger"]);
    }
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod archive_tests;
