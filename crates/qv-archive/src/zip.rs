// SPDX-License-Identifier: AGPL-3.0-or-later

//! ZIP: the central directory, and one entry's content (APPNOTE 6.3
//! subset: stored and deflate entries, ZIP64, one disk).
use std::io::{self, Read, Seek, SeekFrom};

use zeroize::Zeroizing;

use crate::names::{decode, parts};
use crate::{ArchiveError, DIRECTORY_MAX, File, Format, Index, Limits, Location, State, Tree};

const END: u32 = 0x0605_4b50;
const END64: u32 = 0x0606_4b50;
const LOCATOR64: u32 = 0x0706_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;
/// A local header's fixed part.
const LOCAL_LEN: u64 = 30;
/// A central header's fixed part.
const CENTRAL_LEN: usize = 46;

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn u64_at(b: &[u8], i: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[i..i + 8]);
    u64::from_le_bytes(a)
}

/// Lists a ZIP archive of `len` bytes from its central directory.
pub(crate) fn list<R: Read + Seek>(
    r: &mut R,
    len: u64,
    limits: Limits,
) -> Result<Index, ArchiveError> {
    let damaged = ArchiveError::Damaged;
    if len < 22 {
        return Err(damaged);
    }
    // The end record: the last one whose comment reaches the end exactly.
    let tail_len = len.min(22 + 65_535);
    let start = len - tail_len;
    r.seek(SeekFrom::Start(start))?;
    let mut tail = vec![0u8; tail_len as usize];
    r.read_exact(&mut tail)?;
    let p = (0..=tail.len() - 22)
        .rev()
        .find(|&p| {
            u32_at(&tail, p) == END && p + 22 + usize::from(u16_at(&tail, p + 20)) == tail.len()
        })
        .ok_or(damaged)?;
    let e = &tail[p..];
    let end_at = start + p as u64;
    let (disk, dir_disk) = (u16_at(e, 4), u16_at(e, 6));
    let (on_disk, count16) = (u16_at(e, 8), u16_at(e, 10));
    let (size32, offset32) = (u32_at(e, 12), u32_at(e, 16));
    let (count, dir_size, dir_at, end) = if p >= 20 && u32_at(&tail, p - 20) == LOCATOR64 {
        let l = &tail[p - 20..p];
        let (z_disk, z_at, disks) = (u32_at(l, 4), u64_at(l, 8), u32_at(l, 16));
        if z_disk != 0 || disks > 1 {
            return Err(ArchiveError::Split);
        }
        if z_at.checked_add(56).is_none_or(|e| e > end_at - 20) {
            return Err(damaged);
        }
        r.seek(SeekFrom::Start(z_at))?;
        let mut z = [0u8; 56];
        r.read_exact(&mut z)?;
        if u32_at(&z, 0) != END64 {
            return Err(damaged);
        }
        if u32_at(&z, 16) != 0 || u32_at(&z, 20) != 0 || u64_at(&z, 24) != u64_at(&z, 32) {
            return Err(ArchiveError::Split);
        }
        (u64_at(&z, 32), u64_at(&z, 40), u64_at(&z, 48), z_at)
    } else {
        if disk != 0 || dir_disk != 0 || on_disk != count16 {
            return Err(ArchiveError::Split);
        }
        if count16 == u16::MAX || size32 == u32::MAX || offset32 == u32::MAX {
            return Err(damaged);
        }
        (
            u64::from(count16),
            u64::from(size32),
            u64::from(offset32),
            end_at,
        )
    };
    if dir_size > DIRECTORY_MAX
        || dir_at.checked_add(dir_size).is_none_or(|e| e > end)
        || count > dir_size / CENTRAL_LEN as u64
    {
        return Err(damaged);
    }
    r.seek(SeekFrom::Start(dir_at))?;
    let mut dir = Zeroizing::new(vec![0u8; dir_size as usize]);
    r.read_exact(&mut dir)?;

    let mut tree = Tree::new(limits);
    // Every entry's local header offset and packed size, to check that no
    // two entries share data (overlapping-entry bombs).
    let mut spans: Vec<(u64, u64)> = Vec::new();
    let mut first: Option<(u64, bool)> = None;
    let mut content_types = false;
    let mut at = 0usize;
    for _ in 0..count {
        let h = dir.get(at..at + CENTRAL_LEN).ok_or(damaged)?;
        if u32_at(h, 0) != CENTRAL {
            return Err(damaged);
        }
        let made_by = u16_at(h, 4);
        let flags = u16_at(h, 8);
        let method = u16_at(h, 10);
        let crc = u32_at(h, 16);
        let mut packed = u64::from(u32_at(h, 20));
        let mut size = u64::from(u32_at(h, 24));
        let (n, x, c) = (
            usize::from(u16_at(h, 28)),
            usize::from(u16_at(h, 30)),
            usize::from(u16_at(h, 32)),
        );
        let mut disk_start = u32::from(u16_at(h, 34));
        let external = u32_at(h, 38);
        let mut offset = u64::from(u32_at(h, 42));
        let name_at = at + CENTRAL_LEN;
        let next = name_at + n + x + c;
        let raw = dir.get(name_at..name_at + n).ok_or(damaged)?;
        let extra = dir.get(name_at + n..name_at + n + x).ok_or(damaged)?;
        if next > dir.len() {
            return Err(damaged);
        }
        at = next;
        // ZIP64: saturated fields come from the extra field, in this order.
        let wide = [
            size == u64::from(u32::MAX),
            packed == u64::from(u32::MAX),
            offset == u64::from(u32::MAX),
            disk_start == u32::from(u16::MAX),
        ];
        if wide.iter().any(|w| *w) {
            let z = zip64_extra(extra).ok_or(damaged)?;
            let mut i = 0usize;
            let mut take8 = |v: &mut u64| -> Result<(), ArchiveError> {
                *v = u64_at(z.get(i..i + 8).ok_or(damaged)?, 0);
                i += 8;
                Ok(())
            };
            if wide[0] {
                take8(&mut size)?;
            }
            if wide[1] {
                take8(&mut packed)?;
            }
            if wide[2] {
                take8(&mut offset)?;
            }
            if wide[3] {
                disk_start = u32_at(z.get(i..i + 4).ok_or(damaged)?, 0);
            }
        }
        if disk_start != 0 {
            return Err(ArchiveError::Split);
        }
        spans.push((offset, packed));
        let is_mimetype = raw == b"mimetype";
        if first.is_none_or(|(o, _)| offset < o) {
            first = Some((offset, is_mimetype));
        }
        if raw == b"[Content_Types].xml" {
            content_types = true;
        }
        // Unix modes: links, devices, FIFOs and sockets are not listed.
        let mode = if made_by >> 8 == 3 { external >> 16 } else { 0 };
        let kind = mode & 0o170_000;
        let name = decode(raw, flags & 0x800 != 0);
        let split = parts(&name);
        if matches!(
            kind,
            0o120_000 | 0o020_000 | 0o060_000 | 0o010_000 | 0o140_000
        ) {
            tree.add(None, None);
        } else if raw.last().is_some_and(|b| matches!(b, b'/' | b'\\')) || kind == 0o040_000 {
            tree.add(split, None);
        } else {
            let state = if flags & 1 != 0 || method == 99 {
                State::Protected
            } else if !matches!(method, 0 | 8) {
                State::Unsupported
            } else {
                State::Ok
            };
            let at = Location::Zip {
                header: offset,
                packed,
                method,
                crc,
                bound: 0,
            };
            tree.add(split, Some((Some(size), state, at)));
        }
    }
    if content_types || first.is_some_and(|(_, m)| m) {
        return Err(ArchiveError::Document);
    }
    // Entries in offset order may not overlap, and all end before the
    // directory; each file's data must end before the next entry.
    spans.sort_unstable();
    for pair in spans.windows(2) {
        let end = pair[0]
            .0
            .checked_add(LOCAL_LEN)
            .and_then(|e| e.checked_add(pair[0].1));
        if end.is_none_or(|e| e > pair[1].0) {
            return Err(damaged);
        }
    }
    if let Some(&(o, l)) = spans.last()
        && o.checked_add(LOCAL_LEN)
            .and_then(|e| e.checked_add(l))
            .is_none_or(|e| e > dir_at)
    {
        return Err(damaged);
    }
    for file in &mut tree.files {
        if let Location::Zip { header, bound, .. } = &mut file.at {
            let next = spans.partition_point(|s| s.0 <= *header);
            *bound = spans.get(next).map_or(dir_at, |s| s.0);
        }
    }
    Ok(tree.finish(Format::Zip))
}

/// The ZIP64 extended information field's data, if present.
fn zip64_extra(mut extra: &[u8]) -> Option<&[u8]> {
    while extra.len() >= 4 {
        let (id, len) = (u16_at(extra, 0), usize::from(u16_at(extra, 2)));
        let data = extra.get(4..4 + len)?;
        if id == 1 {
            return Some(data);
        }
        extra = &extra[4 + len..];
    }
    None
}

/// A file's content: decompressed, and checked against its declared size
/// and CRC-32 at the end.
pub(crate) fn content<'a, R: Read + Seek + 'a>(
    r: &'a mut R,
    file: &File,
) -> Result<Box<dyn Read + 'a>, ArchiveError> {
    let damaged = ArchiveError::Damaged;
    let (
        Location::Zip {
            header,
            packed,
            method,
            crc,
            bound,
        },
        Some(size),
    ) = (file.at, file.size)
    else {
        return Err(damaged);
    };
    r.seek(SeekFrom::Start(header))?;
    let mut h = [0u8; LOCAL_LEN as usize];
    r.read_exact(&mut h)?;
    if u32_at(&h, 0) != LOCAL {
        return Err(damaged);
    }
    let data = header + LOCAL_LEN + u64::from(u16_at(&h, 26)) + u64::from(u16_at(&h, 28));
    if data.checked_add(packed).is_none_or(|e| e > bound) {
        return Err(damaged);
    }
    r.seek(SeekFrom::Start(data))?;
    let raw = r.take(packed);
    let inner: Box<dyn Read + 'a> = match method {
        0 if packed == size => Box::new(raw),
        8 => Box::new(flate2::read::DeflateDecoder::new(raw)),
        0 => return Err(damaged),
        _ => return Err(ArchiveError::Unreadable),
    };
    Ok(Box::new(Checked {
        inner,
        left: size,
        crc: crc32fast::Hasher::new(),
        want: crc,
    }))
}

/// Exactly the declared size, with the declared CRC-32; anything else is
/// an error, never a silent end.
struct Checked<'a> {
    inner: Box<dyn Read + 'a>,
    left: u64,
    crc: crc32fast::Hasher,
    want: u32,
}
impl Read for Checked<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let invalid = || io::Error::from(io::ErrorKind::InvalidData);
        if buf.is_empty() {
            return Ok(0);
        }
        let n = self.inner.read(buf)?;
        if n == 0 {
            if self.left != 0 || self.crc.clone().finalize() != self.want {
                return Err(invalid());
            }
            return Ok(0);
        }
        if n as u64 > self.left {
            return Err(invalid());
        }
        self.left -= n as u64;
        self.crc.update(&buf[..n]);
        Ok(n)
    }
}
