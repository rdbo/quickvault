// SPDX-License-Identifier: AGPL-3.0-or-later

//! TAR, compressed TAR and single compressed files, on archives from GNU
//! tar, gzip, xz, bzip2 and zstd, and on hostile archives built here
//! (plan 0089).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::io::Cursor;

use common::*;
use qv_archive::{ArchiveError, Format, Limits, State};

const TREE: &[&str] = &[
    "tree/",
    "tree/Grüße.txt",
    "tree/a-folder-whose-name-is-long-enough/",
    "tree/a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/",
    "tree/a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/in-a-tar-archive/",
    "tree/a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/in-a-tar-archive/file.txt",
    "tree/docs/",
    "tree/docs/deep/",
    "tree/docs/deep/data.bin",
    "tree/docs/notes.md",
    "tree/photos/",
    "tree/readme.txt",
];

#[test]
fn every_tar_format_lists_and_reads_the_same_tree() {
    let reference = fixture("gnu.tar");
    let ref_index = open(&reference).unwrap();
    let data = read(
        &ref_index,
        &reference,
        find(&ref_index, "tree/docs/deep/data.bin"),
        1 << 20,
    )
    .unwrap();
    for (name, format) in [
        ("gnu.tar", Format::Tar),
        ("pax.tar", Format::Tar),
        ("pax.tar.gz", Format::TarGz),
        ("pax.tar.xz", Format::TarXz),
        ("pax.tar.bz2", Format::TarBz2),
        ("pax.tar.zst", Format::TarZst),
    ] {
        let bytes = fixture(name);
        let index = open(&bytes).unwrap();
        assert_eq!(index.format(), format, "{name}");
        assert_eq!(listing(&index), TREE, "{name}");
        assert_eq!(index.hidden(), 1, "{name}: the symbolic link");
        let long = "tree/a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/in-a-tar-archive/file.txt";
        assert_eq!(
            read(&index, &bytes, find(&index, long), 1 << 20).unwrap(),
            b"deep\n",
            "{name}"
        );
        assert_eq!(
            read(&index, &bytes, find(&index, "tree/docs/notes.md"), 1 << 20).unwrap(),
            notes(),
            "{name}"
        );
        assert_eq!(
            read(
                &index,
                &bytes,
                find(&index, "tree/docs/deep/data.bin"),
                1 << 20
            )
            .unwrap(),
            data,
            "{name}"
        );
        assert_eq!(
            index.files()[find(&index, "tree/readme.txt")].size,
            Some(24)
        );
    }
    let bytes = fixture("ustar.tar");
    let index = open(&bytes).unwrap();
    assert_eq!(
        listing(&index),
        [
            "tree/",
            "tree/docs/",
            "tree/docs/deep/",
            "tree/docs/deep/data.bin",
            "tree/docs/notes.md",
            "tree/readme.txt"
        ]
    );
}

#[test]
fn each_visits_every_file_once_in_order() {
    for name in ["pax.tar", "pax.tar.xz"] {
        let bytes = fixture(name);
        let index = open(&bytes).unwrap();
        let mut seen = Vec::new();
        index
            .each::<_, ArchiveError>(&mut Cursor::new(&bytes), 1 << 20, &never, &mut |i, r| {
                let mut data = Vec::new();
                r.read_to_end(&mut data)
                    .map_err(|_| ArchiveError::Damaged)?;
                assert_eq!(Some(data.len() as u64), index.files()[i].size);
                seen.push(i);
                Ok(())
            })
            .unwrap();
        assert_eq!(seen.len(), 5, "{name}");
        let mut sorted = seen.clone();
        sorted.dedup();
        assert_eq!(sorted.len(), 5, "{name}: once each");
    }
}

#[test]
fn each_can_skip_reading_a_file() {
    let bytes = fixture("pax.tar.gz");
    let index = open(&bytes).unwrap();
    let mut read_some = 0;
    index
        .each::<_, ArchiveError>(&mut Cursor::new(&bytes), 1 << 20, &never, &mut |i, r| {
            // Read only the notes; the walk moves past the others itself.
            if index.files()[i].name.as_str() == "notes.md" {
                let mut data = Vec::new();
                r.read_to_end(&mut data)
                    .map_err(|_| ArchiveError::Damaged)?;
                assert_eq!(data, notes());
                read_some += 1;
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(read_some, 1);
}

#[test]
fn single_compressed_files_are_one_file() {
    for (name, format, inner) in [
        ("notes.md.gz", Format::Gz, "notes.md"),
        ("notes.md.xz", Format::Xz, ""),
        ("notes.md.bz2", Format::Bz2, ""),
        ("notes.md.zst", Format::Zst, ""),
    ] {
        let bytes = fixture(name);
        let index = open(&bytes).unwrap();
        assert_eq!(index.format(), format, "{name}");
        assert_eq!(index.files().len(), 1);
        let file = &index.files()[0];
        assert_eq!(file.name.as_str(), inner, "{name}");
        assert_eq!(file.size, None);
        assert_eq!(read(&index, &bytes, 0, 1 << 20).unwrap(), notes(), "{name}");
        assert_eq!(
            read(&index, &bytes, 0, 100),
            Err(ArchiveError::TooLarge),
            "{name}"
        );
        let mut seen = 0;
        index
            .each::<_, ArchiveError>(&mut Cursor::new(&bytes), 100, &never, &mut |_, r| {
                let mut data = Vec::new();
                assert!(r.read_to_end(&mut data).is_err(), "over the limit");
                seen += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(seen, 1);
    }
}

// 0012 §1: Hostile archive attachments
#[test]
fn hostile_headers_are_refused_or_not_listed() {
    let mut good = tar_member("ok.txt", b'0', b"fine");
    good.extend(tar_end());
    assert_eq!(listing(&open(&good).unwrap()), ["ok.txt"]);

    let mut bad_sum = tar_member("ok.txt", b'0', b"fine");
    bad_sum[148] = b'7';
    bad_sum.extend(tar_end());
    assert_eq!(
        open(&bad_sum).err(),
        Some(ArchiveError::Damaged),
        "checksum"
    );

    let mut truncated = tar_header("big.bin", b'0', 4096).to_vec();
    truncated.extend_from_slice(&[1u8; 600]);
    assert_eq!(
        open(&truncated).err(),
        Some(ArchiveError::Damaged),
        "content past the end"
    );

    let mut odd = tar_member("ok.txt", b'0', b"fine");
    odd.extend_from_slice(&[0u8; 100]);
    assert_eq!(
        open(&odd).err(),
        Some(ArchiveError::Damaged),
        "a partial block"
    );

    let mut mixed = Vec::new();
    mixed.extend(tar_member("../escape.txt", b'0', b"x"));
    mixed.extend(tar_member("link", b'2', b""));
    mixed.extend(tar_member("hard", b'1', b""));
    mixed.extend(tar_member("dev", b'3', b""));
    mixed.extend(tar_member("fifo", b'6', b""));
    mixed.extend(tar_member("sparse.img", b'S', b"data"));
    mixed.extend(tar_member("dir/", b'5', b""));
    mixed.extend(tar_member("dir/kept.txt", b'0', b"kept"));
    mixed.extend(tar_end());
    let index = open(&mixed).unwrap();
    assert_eq!(listing(&index), ["dir/", "dir/kept.txt", "sparse.img"]);
    assert_eq!(index.hidden(), 5);
    assert_eq!(state(&index, "sparse.img"), State::Unsupported);
    assert_eq!(
        read(&index, &mixed, find(&index, "sparse.img"), 1 << 20),
        Err(ArchiveError::Unreadable)
    );
    assert_eq!(
        read(&index, &mixed, find(&index, "dir/kept.txt"), 1 << 20).unwrap(),
        b"kept"
    );

    // A PAX header over 64 KiB, and a GNU long name over the path bound.
    let mut pax = tar_header("././@PaxHeader", b'x', 70_000).to_vec();
    pax.resize(512 + 70_144, b'1');
    pax.extend(tar_end());
    assert_eq!(open(&pax).err(), Some(ArchiveError::Damaged), "PAX bound");
    let mut long = tar_header("././@LongLink", b'L', 5_000).to_vec();
    long.resize(512 + 5_120, b'a');
    long.extend(tar_end());
    assert_eq!(
        open(&long).err(),
        Some(ArchiveError::Damaged),
        "long name bound"
    );
}

#[test]
fn pax_and_long_names_apply_to_the_next_member() {
    let path = "p".repeat(150) + "/inner.txt";
    let record = format!("path={path}\n");
    let mut len = record.len() + 4;
    len = record.len() + 1 + len.to_string().len();
    let pax = format!("{len} {record}");
    let mut bytes = tar_member("PaxHeader", b'x', pax.as_bytes());
    bytes.extend(tar_member("short-name", b'0', b"via pax"));
    let mut long = ("l".repeat(120) + "/gnu.txt").into_bytes();
    long.push(0);
    bytes.extend(tar_member("././@LongLink", b'L', &long));
    bytes.extend(tar_member("short-again", b'0', b"via gnu"));
    bytes.extend(tar_end());
    let index = open(&bytes).unwrap();
    let pax_file = format!("{}/inner.txt", "p".repeat(150));
    let gnu_file = format!("{}/gnu.txt", "l".repeat(120));
    assert_eq!(
        read(&index, &bytes, find(&index, &pax_file), 1 << 20).unwrap(),
        b"via pax"
    );
    assert_eq!(
        read(&index, &bytes, find(&index, &gnu_file), 1 << 20).unwrap(),
        b"via gnu"
    );
}

// 0012 §1: Hostile archive attachments
#[test]
fn a_compressed_listing_is_cut_at_the_stream_bound() {
    let bytes = fixture("pax.tar.gz");
    let index = open_limited(
        &bytes,
        Limits {
            stream: 6 * 1024,
            ..Limits::default()
        },
    )
    .unwrap();
    assert!(index.cut());
    assert!(!index.files().is_empty());
    assert!(index.files().len() < 5);
}

// 0012 §1: Hostile archive attachments
#[test]
fn damaged_streams_are_refused() {
    for name in ["pax.tar.gz", "pax.tar.xz", "pax.tar.bz2", "pax.tar.zst"] {
        let mut bytes = fixture(name);
        let middle = bytes.len() / 2;
        for b in &mut bytes[middle..middle + 64] {
            *b ^= 0x5a;
        }
        // Either refused, or (when the damage hides the TAR header) a single
        // file that fails to read. The listing reads to the stream's end, so
        // its own check (CRC, checksum) runs even when the damage is in
        // file content.
        match open(&bytes) {
            Err(_) => {}
            Ok(index) => {
                assert!(
                    matches!(
                        index.format(),
                        Format::Gz | Format::Xz | Format::Bz2 | Format::Zst
                    ),
                    "{name}"
                );
                assert!(read(&index, &bytes, 0, 1 << 30).is_err(), "{name}");
            }
        }
        let cut = &fixture(name)[..middle];
        assert!(open(cut).is_err(), "{name} truncated");
    }
    // A gzip stream of a TAR whose data runs past the end.
    let mut tar = tar_header("big.bin", b'0', 1 << 20).to_vec();
    tar.extend_from_slice(&[7u8; 4096]);
    assert_eq!(open(&gzip(&tar)).err(), Some(ArchiveError::Damaged));
}

#[test]
fn a_gzip_of_plain_text_is_a_single_file() {
    let bytes = gzip(b"just text, not a tar");
    let index = open(&bytes).unwrap();
    assert_eq!(index.format(), Format::Gz);
    assert_eq!(
        read(&index, &bytes, 0, 1 << 20).unwrap(),
        b"just text, not a tar"
    );
}
