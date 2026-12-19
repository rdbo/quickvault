// SPDX-License-Identifier: AGPL-3.0-or-later

//! TAR: ustar, GNU (long names, base-256 sizes) and PAX (`path`, `size`)
//! headers, walked plain with seeks or through a decompressor.
use std::io::{self, Read, Seek, SeekFrom};

use zeroize::Zeroizing;

use crate::names::{decode, parts};
use crate::{
    ArchiveError, Format, HEADERS_MAX, Index, Limits, Location, PATH_MAX, State, Tree, read_up_to,
};

/// A PAX extended header's bytes at most.
const PAX_MAX: u64 = 64 * 1024;
/// A member's size at most.
const SIZE_MAX: u64 = 1 << 40;
const BLOCK: u64 = 512;

/// A TAR stream being walked: reads headers, skips content.
pub(crate) trait Walk: Read {
    /// Moves `n` bytes on; an error if fewer remain.
    fn skip(&mut self, n: u64) -> Result<(), ArchiveError>;
    /// Bytes of the TAR stream consumed so far.
    fn pos(&self) -> u64;
    /// The pass reached its decompression bound.
    fn over(&self) -> bool {
        false
    }
    /// Reads a stream to its end, so the compressor's own checks run.
    fn drain(&mut self) -> Result<(), ArchiveError> {
        Ok(())
    }
}

/// A plain TAR in a seekable reader of `len` bytes.
pub(crate) struct Seeking<'a, R> {
    r: &'a mut R,
    pos: u64,
    len: u64,
}
impl<'a, R: Read + Seek> Seeking<'a, R> {
    pub(crate) fn new(r: &'a mut R, len: u64) -> Self {
        Self { r, pos: 0, len }
    }
}
impl<R: Read + Seek> Read for Seeking<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.r.read(buf)?;
        self.pos += n as u64;
        Ok(n)
    }
}
impl<R: Read + Seek> Walk for Seeking<'_, R> {
    fn skip(&mut self, n: u64) -> Result<(), ArchiveError> {
        let to = self
            .pos
            .checked_add(n)
            .filter(|to| *to <= self.len)
            .ok_or(ArchiveError::Damaged)?;
        self.r.seek(SeekFrom::Start(to))?;
        self.pos = to;
        Ok(())
    }
    fn pos(&self) -> u64 {
        self.pos
    }
}

/// A decompressed TAR stream: content is skipped by reading it, at most
/// `max` bytes in all.
pub(crate) struct Feed<'a> {
    inner: Box<dyn Read + 'a>,
    pos: u64,
    max: u64,
    over: bool,
}
impl<'a> Feed<'a> {
    pub(crate) fn new(inner: Box<dyn Read + 'a>, max: u64) -> Self {
        Self {
            inner,
            pos: 0,
            max,
            over: false,
        }
    }
    /// Moves on to stream offset `at`, which may not lie behind.
    pub(crate) fn skip_to(&mut self, at: u64) -> Result<(), ArchiveError> {
        let n = at.checked_sub(self.pos).ok_or(ArchiveError::Damaged)?;
        self.skip(n)
    }
}
impl Read for Feed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let room = self.max.saturating_sub(self.pos);
        if room == 0 && !buf.is_empty() {
            self.over = true;
            return Err(io::Error::other("stream bound"));
        }
        let want = buf.len().min(usize::try_from(room).unwrap_or(usize::MAX));
        let n = self.inner.read(&mut buf[..want])?;
        self.pos += n as u64;
        Ok(n)
    }
}
impl Walk for Feed<'_> {
    fn skip(&mut self, mut n: u64) -> Result<(), ArchiveError> {
        let mut buf = Zeroizing::new(vec![0u8; 64 * 1024]);
        while n > 0 {
            let want = buf.len().min(usize::try_from(n).unwrap_or(usize::MAX));
            let got = self.read(&mut buf[..want])?;
            if got == 0 {
                return Err(ArchiveError::Damaged);
            }
            n -= got as u64;
        }
        Ok(())
    }
    fn pos(&self) -> u64 {
        self.pos
    }
    fn over(&self) -> bool {
        self.over
    }
    fn drain(&mut self) -> Result<(), ArchiveError> {
        let mut buf = Zeroizing::new(vec![0u8; 64 * 1024]);
        loop {
            match self.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(_) => {}
                Err(_) if self.over => return Ok(()),
                Err(e) => return Err(e.into()),
            }
        }
    }
}

/// Whether `block` is a TAR header: ustar magic and a valid checksum.
pub(crate) fn is_header(block: &[u8]) -> bool {
    block.len() == BLOCK as usize && &block[257..262] == b"ustar" && checksum_ok(block)
}

fn checksum_ok(block: &[u8]) -> bool {
    let Some(stored) = octal(&block[148..156]) else {
        return false;
    };
    let field = 148..156;
    let (mut unsigned, mut signed) = (0u64, 0i64);
    for (i, &b) in block.iter().enumerate() {
        let b = if field.contains(&i) { b' ' } else { b };
        unsigned += u64::from(b);
        signed += i64::from(b as i8);
    }
    stored == unsigned || i64::try_from(stored).is_ok_and(|s| s == signed)
}

/// An octal field (leading spaces, then digits up to a NUL or space).
fn octal(field: &[u8]) -> Option<u64> {
    let digits = field
        .iter()
        .skip_while(|b| **b == b' ')
        .take_while(|b| **b != 0 && **b != b' ');
    let mut v = 0u64;
    for &d in digits {
        if !(b'0'..=b'7').contains(&d) {
            return None;
        }
        v = v.checked_mul(8)?.checked_add(u64::from(d - b'0'))?;
    }
    Some(v)
}

/// The size field: octal, or GNU base-256 (high bit set); at most 2^40.
fn size(field: &[u8]) -> Option<u64> {
    let v = if field[0] & 0x80 != 0 {
        if field[0] & 0x40 != 0 {
            return None; // negative
        }
        let mut v = u64::from(field[0] & 0x3f);
        for &b in &field[1..] {
            v = v.checked_mul(256)?.checked_add(u64::from(b))?;
        }
        v
    } else {
        octal(field)?
    };
    (v <= SIZE_MAX).then_some(v)
}

/// A NUL-terminated field.
fn text(field: &[u8]) -> &[u8] {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    &field[..end]
}

/// Reads exactly `n` bytes (bounded by the caller) and skips the padding.
fn body(w: &mut impl Walk, n: u64) -> Result<Zeroizing<Vec<u8>>, ArchiveError> {
    let mut v = Zeroizing::new(vec![
        0u8;
        usize::try_from(n).map_err(|_| ArchiveError::Damaged)?
    ]);
    w.read_exact(&mut v)?;
    w.skip(n.next_multiple_of(BLOCK) - n)?;
    Ok(v)
}

/// A PAX extended header's `path` and `size`.
type Pax = (Option<Zeroizing<Vec<u8>>>, Option<u64>);

/// The `path` and `size` records of a PAX extended header.
fn pax(data: &[u8]) -> Result<Pax, ArchiveError> {
    let damaged = ArchiveError::Damaged;
    let (mut path, mut size) = (None, None);
    let mut rest = data;
    while !rest.is_empty() && rest[0] != 0 {
        let space = rest.iter().position(|b| *b == b' ').ok_or(damaged)?;
        let len: usize = std::str::from_utf8(&rest[..space])
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or(damaged)?;
        let record = rest.get(space + 1..len).ok_or(damaged)?;
        let record = record.strip_suffix(b"\n").ok_or(damaged)?;
        let eq = record.iter().position(|b| *b == b'=').ok_or(damaged)?;
        let (key, value) = (&record[..eq], &record[eq + 1..]);
        match key {
            b"path" => path = Some(Zeroizing::new(value.to_vec())),
            b"size" => {
                let v: u64 = std::str::from_utf8(value)
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .filter(|v| *v <= SIZE_MAX)
                    .ok_or(damaged)?;
                size = Some(v);
            }
            _ => {}
        }
        rest = &rest[len..];
    }
    Ok((path, size))
}

/// Lists a TAR stream.
pub(crate) fn list(
    w: &mut impl Walk,
    format: Format,
    limits: Limits,
) -> Result<Index, ArchiveError> {
    let mut tree = Tree::new(limits);
    match walk(w, &mut tree).and_then(|()| if tree.cut { Ok(()) } else { w.drain() }) {
        Ok(()) => {}
        // A pass that reached the decompression bound lists what it saw.
        Err(_) if w.over() => tree.cut = true,
        Err(e) => return Err(e),
    }
    Ok(tree.finish(format))
}

fn walk(w: &mut impl Walk, tree: &mut Tree) -> Result<(), ArchiveError> {
    let damaged = ArchiveError::Damaged;
    let mut long_name: Option<Zeroizing<Vec<u8>>> = None;
    let (mut pax_path, mut pax_size): Pax = (None, None);
    for _ in 0..HEADERS_MAX {
        let mut block = Zeroizing::new([0u8; BLOCK as usize]);
        match read_up_to(w, &mut *block)? {
            0 => return Ok(()),
            n if n < BLOCK as usize => return Err(damaged),
            _ => {}
        }
        if block.iter().all(|b| *b == 0) {
            return Ok(());
        }
        if !checksum_ok(&*block) {
            return Err(damaged);
        }
        let header_size = size(&block[124..136]).ok_or(damaged)?;
        let kind = block[156];
        match kind {
            b'L' => {
                if header_size > PATH_MAX as u64 + 1 {
                    return Err(damaged);
                }
                let mut name = body(w, header_size)?;
                let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
                name.truncate(end);
                long_name = Some(name);
                continue;
            }
            b'x' => {
                if header_size > PAX_MAX {
                    return Err(damaged);
                }
                let data = body(w, header_size)?;
                (pax_path, pax_size) = pax(&data)?;
                continue;
            }
            b'K' | b'g' => {
                w.skip(header_size.next_multiple_of(BLOCK))?;
                continue;
            }
            _ => {}
        }
        let raw: Zeroizing<Vec<u8>> = match (pax_path.take(), long_name.take()) {
            (Some(p), _) => p,
            (None, Some(l)) => l,
            (None, None) => {
                let name = text(&block[0..100]);
                let prefix = text(&block[345..500]);
                // POSIX ustar has a prefix field; GNU's magic does not.
                if &block[257..263] == b"ustar\0" && !prefix.is_empty() {
                    let mut v = Zeroizing::new(prefix.to_vec());
                    v.push(b'/');
                    v.extend_from_slice(name);
                    v
                } else {
                    Zeroizing::new(name.to_vec())
                }
            }
        };
        let member_size = pax_size.take().unwrap_or(header_size);
        let data = w.pos();
        let name = decode(&raw, true);
        let split = parts(&name);
        let folder_name = raw.last() == Some(&b'/');
        match kind {
            b'0' | 0 | b'7' if !folder_name => tree.add(
                split,
                Some((Some(member_size), State::Ok, Location::Tar { data })),
            ),
            b'0' | 0 | b'7' | b'5' => tree.add(split, None),
            b'S' => tree.add(
                split,
                Some((
                    Some(member_size),
                    State::Unsupported,
                    Location::Tar { data },
                )),
            ),
            _ => tree.add(None, None),
        }
        // Links and folders carry no content, whatever their size says.
        let content = if matches!(kind, b'1' | b'2' | b'3' | b'4' | b'5' | b'6') {
            0
        } else {
            member_size
        };
        w.skip(content.next_multiple_of(BLOCK))?;
        if tree.cut {
            return Ok(());
        }
    }
    tree.cut = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn sizes_are_octal_or_base_256_and_bounded() {
        assert_eq!(size(b"00000001750\0"), Some(1000));
        assert_eq!(size(b"     1750 \0\0"), Some(1000));
        assert_eq!(size(b"\0\0\0\0\0\0\0\0\0\0\0\0"), Some(0));
        let mut big = [0u8; 12];
        big[0] = 0x80;
        big[7] = 1; // 2^32
        assert_eq!(size(&big), Some(1 << 32));
        big[5] = 0x02; // over 2^40
        assert_eq!(size(&big), None);
        let mut negative = [0xffu8; 12];
        negative[0] = 0xff;
        assert_eq!(size(&negative), None);
        assert_eq!(size(b"0000000019\0\0"), None);
    }

    #[test]
    fn pax_records_give_path_and_size() {
        let data = b"29 path=a/very/long/name.txt\n13 size=4096\n18 mtime=1.234567\n";
        let (path, size) = pax(data).unwrap();
        assert_eq!(path.unwrap().as_slice(), b"a/very/long/name.txt");
        assert_eq!(size, Some(4096));
        assert!(pax(b"99 path=x\n").is_err());
        assert!(pax(b"12 size=-1\n").is_err());
        assert!(pax(b"x path=y\n").is_err());
    }
}
