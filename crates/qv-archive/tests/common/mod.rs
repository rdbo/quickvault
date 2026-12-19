// SPDX-License-Identifier: AGPL-3.0-or-later

//! Shared helpers: fixtures, listings as paths, and builders for hostile
//! ZIP and TAR bytes.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Cursor, Write};

use qv_archive::{ArchiveError, Index, Limits, State};

pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

pub fn never() -> bool {
    false
}

pub fn open(bytes: &[u8]) -> Result<Index, ArchiveError> {
    Index::open(&mut Cursor::new(bytes), bytes.len() as u64, &never)
}

pub fn open_limited(bytes: &[u8], limits: Limits) -> Result<Index, ArchiveError> {
    Index::open_limited(&mut Cursor::new(bytes), bytes.len() as u64, &never, limits)
}

/// A folder's path from the top, `a/b`.
pub fn folder_path(index: &Index, mut id: u32) -> String {
    let mut parts = Vec::new();
    while id != 0 {
        let f = &index.folders()[id as usize];
        parts.push(f.name.to_string());
        id = f.parent;
    }
    parts.reverse();
    parts.join("/")
}

/// Every file as `path` and every folder as `path/`, sorted.
pub fn listing(index: &Index) -> Vec<String> {
    let mut out: Vec<String> = (1..index.folders().len() as u32)
        .map(|id| format!("{}/", folder_path(index, id)))
        .collect();
    for f in index.files() {
        let folder = folder_path(index, f.folder);
        out.push(if folder.is_empty() {
            f.name.to_string()
        } else {
            format!("{folder}/{}", f.name.as_str())
        });
    }
    out.sort();
    out
}

/// The index of the file at `path`.
pub fn find(index: &Index, path: &str) -> usize {
    index
        .files()
        .iter()
        .position(|f| {
            let folder = folder_path(index, f.folder);
            let full = if folder.is_empty() {
                f.name.to_string()
            } else {
                format!("{folder}/{}", f.name.as_str())
            };
            full == path
        })
        .unwrap_or_else(|| panic!("no file {path}"))
}

pub fn read(index: &Index, bytes: &[u8], i: usize, limit: u64) -> Result<Vec<u8>, ArchiveError> {
    let mut out = Vec::new();
    index.read(&mut Cursor::new(bytes), i, &mut out, limit, &never)?;
    Ok(out)
}

pub fn state(index: &Index, path: &str) -> State {
    index.files()[find(index, path)].state
}

/// The notes file the fixtures hold.
pub fn notes() -> Vec<u8> {
    let mut s = String::new();
    for i in 0..200 {
        s.push_str(&format!(
            "Line {i} of the notes, repeated so that it compresses.\n"
        ));
    }
    s.into_bytes()
}

/// One ZIP entry for [`zip`].
#[derive(Clone)]
pub struct Entry {
    pub name: Vec<u8>,
    pub data: Vec<u8>,
    pub deflate: bool,
    pub flags: u16,
    /// Version made by (high byte: host, 3 = Unix) and external attributes.
    pub made_by: u16,
    pub external: u32,
    /// Overrides for the central header.
    pub size: Option<u32>,
    pub crc: Option<u32>,
    pub offset: Option<u32>,
    pub method: Option<u16>,
    /// Extra bytes in the local header only.
    pub local_extra: Vec<u8>,
}

pub fn entry(name: &str, data: &[u8]) -> Entry {
    Entry {
        name: name.as_bytes().to_vec(),
        data: data.to_vec(),
        deflate: false,
        flags: 0x800,
        made_by: 20,
        external: 0,
        size: None,
        crc: None,
        offset: None,
        method: None,
        local_extra: Vec::new(),
    }
}

/// End record fields to override.
#[derive(Default, Clone, Copy)]
pub struct End {
    pub disk: u16,
    pub dir_offset: Option<u32>,
    pub count: Option<u16>,
}

fn crc32(data: &[u8]) -> u32 {
    let mut h = crc32fast::Hasher::new();
    h.update(data);
    h.finalize()
}

/// A ZIP archive of `entries`.
pub fn zip(entries: &[Entry], end: End) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for e in entries {
        let offset = out.len() as u32;
        let packed = if e.deflate {
            let mut enc =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            enc.write_all(&e.data).unwrap();
            enc.finish().unwrap()
        } else {
            e.data.clone()
        };
        let method = e.method.unwrap_or(if e.deflate { 8 } else { 0 });
        let crc = e.crc.unwrap_or_else(|| crc32(&e.data));
        let size = e.size.unwrap_or(e.data.len() as u32);
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&e.flags.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
        out.extend_from_slice(&(e.local_extra.len() as u16).to_le_bytes());
        out.extend_from_slice(&e.name);
        out.extend_from_slice(&e.local_extra);
        out.extend_from_slice(&packed);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&e.made_by.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&e.flags.to_le_bytes());
        central.extend_from_slice(&method.to_le_bytes());
        central.extend_from_slice(&[0; 4]);
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0; 4]); // extra and comment lengths
        central.extend_from_slice(&[0; 4]); // disk, internal attributes
        central.extend_from_slice(&e.external.to_le_bytes());
        central.extend_from_slice(&e.offset.unwrap_or(offset).to_le_bytes());
        central.extend_from_slice(&e.name);
    }
    let dir_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&end.disk.to_le_bytes());
    out.extend_from_slice(&end.disk.to_le_bytes());
    let count = end.count.unwrap_or(entries.len() as u16);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&end.dir_offset.unwrap_or(dir_offset).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// One TAR header block with a valid checksum (ustar magic).
pub fn tar_header(name: &str, kind: u8, size: u64) -> [u8; 512] {
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[100..107].copy_from_slice(b"0000644");
    h[108..115].copy_from_slice(b"0000000");
    h[116..123].copy_from_slice(b"0000000");
    h[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
    h[136..147].copy_from_slice(b"00000000000");
    h[156] = kind;
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    seal(&mut h);
    h
}

/// Writes the header's checksum.
pub fn seal(h: &mut [u8; 512]) {
    h[148..156].copy_from_slice(b"        ");
    let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
    h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
}

/// A TAR member: header, data, padding.
pub fn tar_member(name: &str, kind: u8, data: &[u8]) -> Vec<u8> {
    let mut v = tar_header(name, kind, data.len() as u64).to_vec();
    v.extend_from_slice(data);
    v.resize(v.len().next_multiple_of(512), 0);
    v
}

/// The two zero blocks that end a TAR.
pub fn tar_end() -> Vec<u8> {
    vec![0u8; 1024]
}

pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(data).unwrap();
    enc.finish().unwrap()
}
