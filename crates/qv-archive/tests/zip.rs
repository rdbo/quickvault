// SPDX-License-Identifier: AGPL-3.0-or-later

//! ZIP listing and reading on archives from Info-ZIP and Python, and on
//! hostile archives built here (plan 0089).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::io::Cursor;

use common::*;
use qv_archive::{ArchiveError, Format, Index, Limits, PART_MAX, State};

const TREE: &[&str] = &[
    "Grüße.txt",
    "a-folder-whose-name-is-long-enough/",
    "a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/",
    "a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/in-a-tar-archive/",
    "a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/in-a-tar-archive/file.txt",
    "docs/",
    "docs/deep/",
    "docs/deep/data.bin",
    "docs/notes.md",
    "photos/",
    "readme.txt",
];

#[test]
fn info_zip_archive_lists_its_tree_and_reads_its_files() {
    let bytes = fixture("info.zip");
    let index = open(&bytes).unwrap();
    assert_eq!(index.format(), Format::Zip);
    assert_eq!(listing(&index), TREE);
    assert_eq!(index.hidden(), 1, "the symbolic link is not listed");
    assert!(!index.cut());
    let readme = find(&index, "readme.txt");
    assert_eq!(index.files()[readme].size, Some(24));
    assert_eq!(
        read(&index, &bytes, readme, 1 << 20).unwrap(),
        b"Hello from the archive.\n"
    );
    assert_eq!(
        read(&index, &bytes, find(&index, "docs/notes.md"), 1 << 20).unwrap(),
        notes()
    );
    assert_eq!(
        read(&index, &bytes, find(&index, "Grüße.txt"), 1 << 20).unwrap(),
        "Grüße\n".as_bytes()
    );
    // The same random bytes as GNU tar's copy: two independent writers agree.
    let tar = fixture("gnu.tar");
    let tar_index = open(&tar).unwrap();
    let from_tar = read(
        &tar_index,
        &tar,
        find(&tar_index, "tree/docs/deep/data.bin"),
        1 << 20,
    )
    .unwrap();
    let from_zip = read(&index, &bytes, find(&index, "docs/deep/data.bin"), 1 << 20).unwrap();
    assert_eq!(from_zip.len(), 3000);
    assert_eq!(from_zip, from_tar);
}

#[test]
fn zip64_records_are_read() {
    let bytes = fixture("zip64.zip");
    let index = open(&bytes).unwrap();
    assert_eq!(
        listing(&index),
        [
            "docs/",
            "docs/deep/",
            "docs/deep/data.bin",
            "docs/notes.md",
            "readme.txt"
        ]
    );
    assert_eq!(
        read(&index, &bytes, find(&index, "docs/notes.md"), 1 << 20).unwrap(),
        notes()
    );
    assert_eq!(
        read(&index, &bytes, find(&index, "docs/deep/data.bin"), 1 << 20)
            .unwrap()
            .len(),
        3000
    );
}

// 0012 §1: Hostile archive attachments
#[test]
fn protected_and_unsupported_entries_are_listed_but_not_read() {
    let bytes = fixture("protected.zip");
    let index = open(&bytes).unwrap();
    assert_eq!(state(&index, "readme.txt"), State::Protected);
    assert_eq!(
        read(&index, &bytes, find(&index, "readme.txt"), 1 << 20),
        Err(ArchiveError::Unreadable)
    );
    let bytes = fixture("bzip2-method.zip");
    let index = open(&bytes).unwrap();
    assert_eq!(state(&index, "readme.txt"), State::Unsupported);
    assert_eq!(
        read(&index, &bytes, find(&index, "readme.txt"), 1 << 20),
        Err(ArchiveError::Unreadable)
    );
    assert_eq!(
        read(&index, &bytes, find(&index, "stored.txt"), 1 << 20).unwrap(),
        b"stored\n"
    );
}

#[test]
fn names_follow_the_rules() {
    let mut cp437 = entry("", b"x");
    cp437.name = b"Gr\x81\xe1e.txt".to_vec();
    cp437.flags = 0;
    let mut dotdot = entry("../escape.txt", b"x");
    dotdot.flags = 0;
    let long = entry(&"n".repeat(PART_MAX + 1), b"x");
    let bytes = zip(
        &[
            cp437,
            entry("dir\\inner.txt", b"y"),
            entry("__MACOSX/._inner.txt", b"fork"),
            dotdot,
            long,
            entry("ctl\u{1}.txt", b"z"),
        ],
        End::default(),
    );
    let index = open(&bytes).unwrap();
    assert_eq!(
        listing(&index),
        ["Grüße.txt", "ctl\u{fffd}.txt", "dir/", "dir/inner.txt"]
    );
    assert_eq!(index.hidden(), 2, "the .. path and the overlong name");
}

#[test]
fn zip_based_documents_are_not_listed() {
    let ooxml = zip(
        &[
            entry("[Content_Types].xml", b"<Types/>"),
            entry("word/document.xml", b"<w/>"),
        ],
        End::default(),
    );
    assert_eq!(open(&ooxml).err(), Some(ArchiveError::Document));
    let epub = zip(
        &[
            entry("mimetype", b"application/epub+zip"),
            entry("OEBPS/a.xhtml", b"<x/>"),
        ],
        End::default(),
    );
    assert_eq!(open(&epub).err(), Some(ArchiveError::Document));
    // A file named mimetype that is not first is ordinary content.
    let plain = zip(
        &[entry("a.txt", b"a"), entry("mimetype", b"m")],
        End::default(),
    );
    assert_eq!(listing(&open(&plain).unwrap()), ["a.txt", "mimetype"]);
}

// 0012 §1: Hostile archive attachments
#[test]
fn malformed_archives_are_refused() {
    let good = zip(
        &[entry("a.txt", b"alpha"), entry("b.txt", b"beta")],
        End::default(),
    );
    assert!(open(&good).is_ok());
    assert_eq!(
        open(&good[..good.len() - 5]).err(),
        Some(ArchiveError::Damaged),
        "truncated"
    );
    assert_eq!(
        open(&good[..40]).err(),
        Some(ArchiveError::Damaged),
        "no end record"
    );
    let mut trailing = good.clone();
    trailing.push(0);
    assert_eq!(
        open(&trailing).err(),
        Some(ArchiveError::Damaged),
        "comment length mismatch"
    );
    let split = zip(
        &[entry("a.txt", b"alpha")],
        End {
            disk: 1,
            ..End::default()
        },
    );
    assert_eq!(open(&split).err(), Some(ArchiveError::Split));
    let past = zip(
        &[entry("a.txt", b"alpha")],
        End {
            dir_offset: Some(1 << 20),
            ..End::default()
        },
    );
    assert_eq!(
        open(&past).err(),
        Some(ArchiveError::Damaged),
        "directory past the end"
    );
    let too_many = zip(
        &[entry("a.txt", b"alpha")],
        End {
            count: Some(500),
            ..End::default()
        },
    );
    assert_eq!(
        open(&too_many).err(),
        Some(ArchiveError::Damaged),
        "more entries than fit"
    );
    assert_eq!(open(b"PK\x05\x06").err(), Some(ArchiveError::Damaged));
    assert_eq!(open(b"").err(), Some(ArchiveError::Damaged));
}

// 0012 §1: Hostile archive attachments
#[test]
fn overlapping_entries_are_refused() {
    // Two directory entries sharing one local header: the classic
    // overlapping-file bomb.
    let mut second = entry("b.txt", b"alpha");
    second.offset = Some(0);
    let bytes = zip(&[entry("a.txt", b"alpha"), second], End::default());
    assert_eq!(open(&bytes).err(), Some(ArchiveError::Damaged));
}

// 0012 §1: Hostile archive attachments
#[test]
fn content_must_match_what_the_directory_declares() {
    let mut bad_crc = entry("crc.txt", b"alpha");
    bad_crc.crc = Some(1);
    let mut short = entry("short.txt", b"alpha");
    short.deflate = true;
    short.size = Some(4);
    let mut long = entry("long.txt", b"alpha");
    long.deflate = true;
    long.size = Some(9);
    let mut stored_mismatch = entry("stored.txt", b"alpha");
    stored_mismatch.size = Some(3);
    // A local header whose extra field pushes the data into the next entry.
    let mut shifted = entry("shifted.txt", b"alpha");
    shifted.local_extra = vec![0; 16];
    let bytes = zip(
        &[
            bad_crc,
            short,
            long,
            stored_mismatch,
            shifted,
            entry("last.txt", b"z"),
        ],
        End::default(),
    );
    let index = open(&bytes).unwrap();
    for name in ["crc.txt", "short.txt", "long.txt", "stored.txt"] {
        assert_eq!(
            read(&index, &bytes, find(&index, name), 1 << 20),
            Err(ArchiveError::Damaged),
            "{name}"
        );
    }
    assert_eq!(
        read(&index, &bytes, find(&index, "last.txt"), 1 << 20).unwrap(),
        b"z"
    );
}

// 0012 §1: Hostile archive attachments
#[test]
fn a_local_header_pushing_data_past_its_bound_is_refused() {
    // A local header that claims a longer extra field than it has: its
    // data would start inside the next entry.
    let mut a = entry("a.txt", b"alpha");
    a.local_extra = vec![0; 8];
    let mut bytes = zip(&[a, entry("b.txt", b"beta")], End::default());
    let index_ok = open(&bytes).unwrap();
    assert_eq!(
        read(&index_ok, &bytes, find(&index_ok, "a.txt"), 1 << 20).unwrap(),
        b"alpha"
    );
    bytes[28] = 40; // local extra length: 40 bytes, past b.txt's header
    let index = open(&bytes).unwrap();
    assert_eq!(
        read(&index, &bytes, find(&index, "a.txt"), 1 << 20),
        Err(ArchiveError::Damaged)
    );
}

// 0012 §1: Hostile archive attachments
#[test]
fn links_and_devices_are_not_listed() {
    let mut link = entry("link", b"/etc/passwd");
    link.made_by = 3 << 8 | 20;
    link.external = 0o120_777 << 16;
    let mut fifo = entry("fifo", b"");
    fifo.made_by = 3 << 8 | 20;
    fifo.external = 0o010_644 << 16;
    let bytes = zip(&[link, fifo, entry("file.txt", b"f")], End::default());
    let index = open(&bytes).unwrap();
    assert_eq!(listing(&index), ["file.txt"]);
    assert_eq!(index.hidden(), 2);
}

// 0012 §1: Hostile archive attachments
#[test]
fn a_deflate_bomb_stops_at_the_limit() {
    let zeros = vec![0u8; 8 * 1024 * 1024];
    let mut bomb = entry("zeros.bin", &zeros);
    bomb.deflate = true;
    let bytes = zip(&[bomb], End::default());
    assert!(bytes.len() < 64 * 1024, "compresses well");
    let index = open(&bytes).unwrap();
    // The declared size over the limit: refused before reading.
    assert_eq!(
        read(&index, &bytes, 0, 1024 * 1024),
        Err(ArchiveError::TooLarge)
    );
    // A size that lies low: the content stops at the declared size.
    let mut liar = entry("zeros.bin", &zeros);
    liar.deflate = true;
    liar.size = Some(1024);
    let bytes = zip(&[liar], End::default());
    let index = open(&bytes).unwrap();
    assert_eq!(
        read(&index, &bytes, 0, 1024 * 1024),
        Err(ArchiveError::Damaged)
    );
}

// 0012 §1: Hostile archive attachments
#[test]
fn listings_are_cut_at_the_entry_bound() {
    let entries: Vec<Entry> = (0..30).map(|i| entry(&format!("f{i}.txt"), b"x")).collect();
    let bytes = zip(&entries, End::default());
    let index = open_limited(
        &bytes,
        Limits {
            entries: 10,
            ..Limits::default()
        },
    )
    .unwrap();
    assert!(index.cut());
    assert_eq!(index.folders().len() + index.files().len(), 10);
}

#[test]
fn each_visits_readable_files_once_in_archive_order() {
    let bytes = fixture("info.zip");
    let index = open(&bytes).unwrap();
    let mut seen = Vec::new();
    index
        .each::<_, ArchiveError>(&mut Cursor::new(&bytes), 1 << 20, &never, &mut |i, r| {
            let mut data = Vec::new();
            r.read_to_end(&mut data)
                .map_err(|_| ArchiveError::Damaged)?;
            seen.push((index.files()[i].name.to_string(), data.len()));
            Ok(())
        })
        .unwrap();
    let mut names: Vec<_> = seen.iter().map(|(n, _)| n.clone()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "Grüße.txt",
            "data.bin",
            "file.txt",
            "notes.md",
            "readme.txt"
        ]
    );
    assert!(seen.contains(&("notes.md".into(), notes().len())));
    // Files over the limit are not passed.
    let mut small = 0;
    index
        .each::<_, ArchiveError>(&mut Cursor::new(&bytes), 100, &never, &mut |_, _| {
            small += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(small, 3);
}

#[test]
fn cancel_and_reader_failures_are_reported_as_such() {
    let bytes = fixture("info.zip");
    let cancelled = Index::open(&mut Cursor::new(&bytes), bytes.len() as u64, &|| true);
    assert_eq!(cancelled.err(), Some(ArchiveError::Cancelled));
    struct Failing;
    impl std::io::Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("gone"))
        }
    }
    impl std::io::Seek for Failing {
        fn seek(&mut self, _: std::io::SeekFrom) -> std::io::Result<u64> {
            Ok(0)
        }
    }
    assert_eq!(
        Index::open(&mut Failing, 1000, &never).err(),
        Some(ArchiveError::Read)
    );
}
