// SPDX-License-Identifier: AGPL-3.0-or-later

//! Archives in the viewer through the controller (plan 0089): listing,
//! folders, files opened from memory, Back, stepping, the bounds, Save a
//! copy and Add to Files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::PoisonError;

use crate::controller::AppError;
use crate::preview::{Kind, PreviewView};
use crate::workspace::{ConfirmKind, Screen, WsAction};
use crate::workspace_tests::{Env, KDF};

/// A 1 × 1 PNG.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xff\xff?\0\x05\xfe\x02\xfe\xa75\x81\x84\0\0\0\0IEND\xaeB`\x82";

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// One stored ZIP entry: name, data, general purpose flags and a size to
/// declare instead of the real one.
struct Item<'a>(&'a str, &'a [u8], u16, Option<u32>);

/// A ZIP of stored entries.
fn zip(items: &[Item<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut dir = Vec::new();
    for Item(name, data, flags, size) in items {
        let offset = out.len() as u32;
        let size = size.unwrap_or(data.len() as u32);
        let mut head = Vec::new();
        head.extend_from_slice(&20u16.to_le_bytes());
        head.extend_from_slice(&(flags | 0x800).to_le_bytes());
        head.extend_from_slice(&0u16.to_le_bytes());
        head.extend_from_slice(&[0; 4]);
        head.extend_from_slice(&crc32(data).to_le_bytes());
        head.extend_from_slice(&(data.len() as u32).to_le_bytes());
        head.extend_from_slice(&size.to_le_bytes());
        head.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&head);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        dir.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        dir.extend_from_slice(&20u16.to_le_bytes());
        dir.extend_from_slice(&head);
        dir.extend_from_slice(&[0; 12]);
        dir.extend_from_slice(&offset.to_le_bytes());
        dir.extend_from_slice(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend_from_slice(&dir);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(items.len() as u16).to_le_bytes());
    out.extend_from_slice(&(items.len() as u16).to_le_bytes());
    out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
    out.extend_from_slice(&at.to_le_bytes());
    out.extend_from_slice(&[0; 2]);
    out
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/../qv-archive/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn preview(env: &Env) -> PreviewView {
    env.c
        .peek(env.epoch(), |ws| ws.preview.clone())
        .flatten()
        .unwrap()
}

/// The listed row named `name`: (id, folder).
fn row(env: &Env, name: &str) -> u32 {
    let p = preview(env);
    let view = p.archive.unwrap();
    view.rows
        .iter()
        .find(|r| r.name.as_str() == name)
        .unwrap()
        .id
}

fn names(env: &Env) -> Vec<String> {
    preview(env)
        .archive
        .unwrap()
        .rows
        .iter()
        .map(|r| r.name.to_string())
        .collect()
}

/// An entry with the archive `bytes` as its attachment, shown on its screen.
fn with_archive(env: &Env, name: &str, bytes: &[u8]) -> qv_core::AttachmentHandle {
    let e = env.read(|s| s.save_entry(s.new_entry(s.root()?, "note", "Archives")?));
    let h = env.read(|s| s.add_attachment(e, name, "application/zip", &mut &bytes[..], None));
    env.c.navigate(env.epoch(), Screen::Entry(e));
    h
}

/// The route part of a media URL.
fn route(src: &str) -> String {
    src[src.find("/preview/").unwrap()..].to_owned()
}

// 0012 §1: Hostile archive attachments
#[test]
fn archives_list_open_files_from_memory_and_go_back() {
    let _k = KDF.lock().unwrap_or_else(PoisonError::into_inner);
    let env = Env::unlocked();
    let pdf = crate::preview::tests::two_page_pdf();
    let bytes = zip(&[
        Item("readme.txt", b"hello from the archive", 0, None),
        Item("photos/one.png", PNG, 0, None),
        Item("docs/a.pdf", &pdf, 0, None),
        Item("docs/b.txt", b"second", 0, None),
        Item("docs/locked.txt", b"secret", 1, None),
    ]);
    let h = with_archive(&env, "bundle.zip", &bytes);
    env.act(WsAction::Preview(h));
    assert_eq!(env.error(), None);
    let p = preview(&env);
    assert_eq!(p.kind, Kind::Archive);
    let view = p.archive.clone().unwrap();
    assert_eq!((view.files, view.folders, view.problem), (5, 2, None));
    assert_eq!(names(&env), ["docs", "photos", "readme.txt"]);
    assert!(crate::preview::archive(h).is_some());

    // A folder, then an image in it: served from memory at its route.
    env.act(WsAction::ArchiveFolder(h, row(&env, "photos")));
    assert_eq!(names(&env), ["one.png"]);
    assert_eq!(preview(&env).archive.unwrap().path.len(), 1);
    env.act(WsAction::ArchiveOpen(h, row(&env, "one.png")));
    assert_eq!(env.error(), None);
    let p = preview(&env);
    assert_eq!(
        (p.kind, p.name.as_str(), p.size),
        (Kind::Image, "one.png", PNG.len() as u64)
    );
    let src = route(p.src.as_deref().unwrap());
    let served = crate::preview::test_range(&src, 0, PNG.len()).unwrap();
    assert_eq!(served.expose_secret(), PNG);
    assert!(crate::preview::test_range(&src, 0, PNG.len() + 1).is_none());

    // Back: the listing again, the file's route revoked.
    env.act(WsAction::ArchiveBack);
    let p = preview(&env);
    assert_eq!((p.kind, p.name.as_str()), (Kind::Archive, "bundle.zip"));
    assert!(p.src.is_none());
    assert!(crate::preview::test_range(&src, 0, 4).is_none());
    assert_eq!(names(&env), ["one.png"], "the folder stays");

    // Text and a PDF; stepping wraps within the folder and skips the
    // protected file.
    env.act(WsAction::ArchiveFolder(h, 0));
    env.act(WsAction::ArchiveOpen(h, row(&env, "readme.txt")));
    let p = preview(&env);
    assert_eq!(
        (p.kind, p.text.as_ref().map(|t| t.as_str())),
        (Kind::Text, Some("hello from the archive"))
    );
    env.act(WsAction::ArchiveFolder(h, row(&env, "docs")));
    assert_eq!(
        preview(&env).archive.unwrap().open,
        None,
        "a folder click ends the file"
    );
    assert_eq!(names(&env), ["a.pdf", "b.txt", "locked.txt"]);
    env.act(WsAction::ArchiveOpen(h, row(&env, "locked.txt")));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    env.act(WsAction::Dismiss);
    env.act(WsAction::ArchiveOpen(h, row(&env, "a.pdf")));
    let p = preview(&env);
    assert_eq!(p.kind, Kind::Pdf);
    assert_eq!(p.pdf.as_ref().unwrap().pages.len(), 2);
    assert_eq!((p.index, p.count), (0, 2));
    let base = p.pdf.unwrap().base.unwrap();
    let base = &base[base.find("/pdf/").unwrap()..];
    assert!(crate::preview::describe_pdf(&format!("{base}/0/256")).is_some());
    env.act(WsAction::PreviewStep(1));
    assert_eq!(preview(&env).name.as_str(), "b.txt");
    env.act(WsAction::PreviewStep(1));
    assert_eq!(preview(&env).name.as_str(), "a.pdf");
    assert!(
        crate::preview::describe_pdf(&format!("{base}/0/256")).is_none(),
        "the old file's pages went"
    );

    // Closing drops the archive; a lock drops a shown file.
    env.act(WsAction::ClosePreview);
    assert!(crate::preview::archive(h).is_none());
    env.act(WsAction::Preview(h));
    env.act(WsAction::ArchiveFolder(h, row(&env, "photos")));
    env.act(WsAction::ArchiveOpen(h, row(&env, "one.png")));
    let src = route(preview(&env).src.as_deref().unwrap());
    env.c.lock();
    assert!(crate::preview::test_range(&src, 0, 4).is_none());
    assert!(crate::preview::archive(h).is_none());
}

// 0012 §1: Hostile archive attachments
#[test]
fn stale_ids_big_files_documents_and_damage_are_handled() {
    let _k = KDF.lock().unwrap_or_else(PoisonError::into_inner);
    let env = Env::unlocked();
    // A stored entry that declares 70 MiB: refused before any read.
    let bytes = zip(&[
        Item("big.bin", b"tiny", 0, Some(70 << 20)),
        Item("ok.txt", b"ok", 0, None),
    ]);
    let h = with_archive(&env, "big.zip", &bytes);
    env.act(WsAction::Preview(h));
    env.act(WsAction::ArchiveOpen(h, row(&env, "big.bin")));
    assert_eq!(env.error(), None);
    let p = preview(&env);
    let view = p.archive.unwrap();
    assert!(view.too_large);
    assert_eq!(
        (p.kind, p.name.as_str(), p.size),
        (Kind::Unsupported, "big.bin", 70 << 20)
    );
    // Out-of-range ids and another attachment's handle are refused.
    env.act(WsAction::ArchiveOpen(h, 99));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    env.act(WsAction::Dismiss);
    env.act(WsAction::ArchiveFolder(h, 99));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    env.act(WsAction::Dismiss);
    let other = with_archive(&env, "other.zip", &bytes);
    env.act(WsAction::ArchiveOpen(other, 0));
    assert!(env.error().is_some());
    env.act(WsAction::Dismiss);

    // A ZIP-based document is a file, not a folder.
    let docx = zip(&[Item("[Content_Types].xml", b"<Types/>", 0, None)]);
    let d = with_archive(&env, "report.docx", &docx);
    env.act(WsAction::Preview(d));
    let p = preview(&env);
    assert_eq!(p.kind, Kind::Unsupported);
    assert!(p.archive.is_none());

    // A damaged archive shows its problem; a compressed TAR lists.
    let mut broken = b"PK\x03\x04".to_vec();
    broken.extend_from_slice(&[0x55; 300]);
    let b = with_archive(&env, "broken.zip", &broken);
    env.act(WsAction::Preview(b));
    assert_eq!(
        preview(&env).archive.unwrap().problem,
        Some(crate::archive::ArchiveProblem::Damaged)
    );
    let t = with_archive(&env, "pax.tar.xz", &fixture("pax.tar.xz"));
    env.act(WsAction::Preview(t));
    assert_eq!(names(&env), ["tree"]);
    env.act(WsAction::ArchiveFolder(t, row(&env, "tree")));
    env.act(WsAction::ArchiveFolder(t, row(&env, "docs")));
    env.act(WsAction::ArchiveOpen(t, row(&env, "notes.md")));
    let p = preview(&env);
    assert_eq!(p.kind, Kind::Text);
    assert!(p.text.unwrap().starts_with("Line 0 of the notes"));
}

#[test]
fn add_to_files_makes_the_tree_and_skips_what_cannot_be_read() {
    let _k = KDF.lock().unwrap_or_else(PoisonError::into_inner);
    let env = Env::unlocked();
    let bytes = zip(&[
        Item("top.txt", b"top", 0, None),
        Item("a/b/deep.txt", b"deep", 0, None),
        Item("a/empty/", b"", 0, None),
        Item("a/locked.txt", b"x", 1, None),
    ]);
    // From the Files space: into the shown folder.
    env.c.navigate(env.epoch(), Screen::Files(None));
    let file = env.read(|s| {
        crate::file_ops::create_file(
            s,
            None,
            "bundle.zip",
            "application/zip",
            &mut &bytes[..],
            &qv_core::CancelToken::new(),
        )
        .map_err(|_| qv_core::CoreError::InvalidInput)
    });
    let content = env.read(|s| {
        Ok(crate::file_ops::content_of(s, file)
            .unwrap()
            .unwrap()
            .handle)
    });
    env.act(WsAction::Preview(content));
    assert_eq!(env.error(), None);
    env.act(WsAction::ArchiveToFiles(content));
    assert_eq!(
        env.notice(),
        Some("Added to Files; some items couldn't be added.")
    );
    let space =
        env.read(|s| crate::files::load(s, None, "", &qv_core::CancelToken::new()).map(|(l, _)| l));
    let folder = space
        .folders
        .iter()
        .find(|f| f.title.as_str() == "bundle")
        .expect("the new folder");
    let inside = env.read(|s| {
        crate::files::load(s, Some(folder.handle), "", &qv_core::CancelToken::new()).map(|(l, _)| l)
    });
    assert_eq!(
        inside
            .files
            .iter()
            .map(|f| f.title.to_string())
            .collect::<Vec<_>>(),
        ["top.txt"]
    );
    assert_eq!(
        inside
            .folders
            .iter()
            .map(|f| f.title.to_string())
            .collect::<Vec<_>>(),
        ["a"]
    );
    let a = inside.folders[0].handle;
    let in_a = env
        .read(|s| crate::files::load(s, Some(a), "", &qv_core::CancelToken::new()).map(|(l, _)| l));
    let mut sub: Vec<String> = in_a.folders.iter().map(|f| f.title.to_string()).collect();
    sub.sort();
    assert_eq!(sub, ["b", "empty"]);
    assert!(in_a.files.is_empty(), "the protected file was skipped");
    let b = in_a
        .folders
        .iter()
        .find(|f| f.title.as_str() == "b")
        .unwrap()
        .handle;
    let in_b = env
        .read(|s| crate::files::load(s, Some(b), "", &qv_core::CancelToken::new()).map(|(l, _)| l));
    let deep_content = in_b
        .files
        .iter()
        .find(|f| f.title.as_str() == "deep.txt")
        .unwrap()
        .content
        .unwrap();
    let mut out = Vec::new();
    env.read(|s| s.save_attachment(deep_content, &mut out, None));
    assert_eq!(out, b"deep");

    // From a Vault item: at the top level of Files.
    let h = with_archive(&env, "loose.tar.gz", &fixture("pax.tar.gz"));
    env.act(WsAction::Preview(h));
    env.act(WsAction::ArchiveToFiles(h));
    assert_eq!(env.notice(), Some("Added to Files."));
    let space =
        env.read(|s| crate::files::load(s, None, "", &qv_core::CancelToken::new()).map(|(l, _)| l));
    assert!(space.folders.iter().any(|f| f.title.as_str() == "loose"));

    // A single compressed file goes in as one file, named from inside.
    let g = with_archive(&env, "notes.md.gz", &fixture("notes.md.gz"));
    env.act(WsAction::Preview(g));
    env.act(WsAction::ArchiveToFiles(g));
    assert_eq!(env.notice(), Some("Added to Files."));
    let space =
        env.read(|s| crate::files::load(s, None, "", &qv_core::CancelToken::new()).map(|(l, _)| l));
    assert!(space.files.iter().any(|f| f.title.as_str() == "notes.md"));
}

#[test]
fn add_to_files_stores_files_past_the_first_range() {
    let _k = KDF.lock().unwrap_or_else(PoisonError::into_inner);
    let env = Env::unlocked();
    // Files spanning several 64 KiB ranges: storing one must not read the
    // archive under the session lock (it froze the app).
    let one: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
    let two: Vec<u8> = (0..150_000u32).map(|i| (i * 13 % 241) as u8).collect();
    let bytes = zip(&[
        Item("one.bin", &one, 0, None),
        Item("two.bin", &two, 0, None),
        // Declares more than Add to Files reads into memory: left out.
        Item("huge.bin", b"tiny", 0, Some(300 << 20)),
    ]);
    let h = with_archive(&env, "spans.zip", &bytes);
    env.act(WsAction::Preview(h));
    env.act(WsAction::ArchiveToFiles(h));
    assert_eq!(
        env.notice(),
        Some("Added to Files; files over 256 MB were left out. Save those with Save a copy.")
    );
    let space =
        env.read(|s| crate::files::load(s, None, "", &qv_core::CancelToken::new()).map(|(l, _)| l));
    let folder = space
        .folders
        .iter()
        .find(|f| f.title.as_str() == "spans")
        .expect("the new folder")
        .handle;
    let inside = env.read(|s| {
        crate::files::load(s, Some(folder), "", &qv_core::CancelToken::new()).map(|(l, _)| l)
    });
    let mut stored: Vec<(String, Vec<u8>)> = inside
        .files
        .iter()
        .map(|f| {
            let mut out = Vec::new();
            env.read(|s| s.save_attachment(f.content.unwrap(), &mut out, None));
            (f.title.to_string(), out)
        })
        .collect();
    stored.sort();
    assert_eq!(
        stored,
        [("one.bin".to_owned(), one), ("two.bin".to_owned(), two)]
    );
}

#[test]
fn add_to_files_refuses_archives_over_its_limits_and_saving_asks_first() {
    let _k = KDF.lock().unwrap_or_else(PoisonError::into_inner);
    let env = Env::unlocked();
    let names: Vec<String> = (0..=crate::files::MAX_FILES)
        .map(|i| format!("f{i}.txt"))
        .collect();
    let items: Vec<Item<'_>> = names.iter().map(|n| Item(n, b"x", 0, None)).collect();
    let bytes = zip(&items);
    let h = with_archive(&env, "many.zip", &bytes);
    env.act(WsAction::Preview(h));
    let before = env
        .read(|s| crate::files::load(s, None, "", &qv_core::CancelToken::new()).map(|(l, _)| l))
        .folders
        .len();
    env.act(WsAction::ArchiveToFiles(h));
    assert_eq!(env.error(), Some(AppError::ArchiveTooBig));
    let after = env
        .read(|s| crate::files::load(s, None, "", &qv_core::CancelToken::new()).map(|(l, _)| l))
        .folders
        .len();
    assert_eq!(before, after, "nothing written");
    env.act(WsAction::Dismiss);

    // Save a copy asks first, as an attachment's does, then writes the
    // file's exact bytes (where this host's folders pass 0011 §4).
    let bytes = zip(&[Item("keep.txt", b"keep these bytes", 0, None)]);
    let k = with_archive(&env, "keep.zip", &bytes);
    env.act(WsAction::Preview(k));
    let out = env.dir.join("keep-copy.txt");
    env.put(crate::workspace::WsField::Path, out.to_str().unwrap());
    env.act(WsAction::SaveArchiveFile(k, row(&env, "keep.txt")));
    assert_eq!(
        env.c.pending(env.epoch()),
        Some(ConfirmKind::SaveAttachment)
    );
    env.act(WsAction::Answer(true));
    if !crate::workspace_tests::ancestors_safe(&out) {
        assert!(env.error().is_some());
        return;
    }
    assert_eq!(env.notice(), Some("File saved."));
    assert_eq!(std::fs::read(&out).unwrap(), b"keep these bytes");
}
