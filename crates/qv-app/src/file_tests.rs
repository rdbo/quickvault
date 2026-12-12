// SPDX-License-Identifier: AGPL-3.0-or-later

//! Files space flows through the real controller and core (0016 §6). One
//! vault per test: each costs a full key derivation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use crate::controller::AppError;
use crate::files::{self, Listing};
use crate::workspace::{ConfirmKind, FileDialog, Screen, Undo, WsAction, WsField};
use crate::workspace_tests::Env;
use qv_core::{CancelToken, EntryHandle, ItemFilter, PageLimit};
use zeroize::Zeroizing;

fn listing(env: &Env, folder: Option<EntryHandle>) -> Listing {
    env.read(|s| files::load(s, folder, "", &CancelToken::new()).map(|(l, _)| l))
}

fn folder(l: &Listing, title: &str) -> EntryHandle {
    l.folders
        .iter()
        .find(|f| f.title.as_str() == title)
        .unwrap_or_else(|| panic!("folder {title}"))
        .handle
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0]);
    b.resize(200, 0);
    b
}

fn jpeg(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8];
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&[1, 1, 0x11, 0]);
    b.resize(900, 0x55);
    b
}

/// The page's current thumbnail job's file.
fn job(env: &Env) -> Option<EntryHandle> {
    env.c
        .peek(env.epoch(), |ws| ws.thumb_job.as_ref().map(|j| j.file))
        .flatten()
}

fn pump(env: &Env) {
    env.c.pump();
    env.wait();
}

#[test]
fn folders_and_files_are_added_thumbnailed_moved_renamed_and_deleted() {
    let env = Env::unlocked();
    env.c.navigate(env.epoch(), Screen::Files(None));
    assert_eq!(env.screen(), Screen::Files(None));

    // New folder: a blank name is refused; a name adds it at the top.
    env.act(WsAction::FileDialog(Some(FileDialog::NewFolder)));
    env.put(WsField::FolderName, "  ");
    env.act(WsAction::FolderNew);
    assert_eq!(env.error(), Some(AppError::NameRequired));
    env.put(WsField::FolderName, " Photos ");
    env.act(WsAction::FolderNew);
    assert_eq!(env.error(), None);
    assert_eq!(env.notice(), Some("Folder added."));
    let photos = folder(&listing(&env, None), "Photos");

    // Add a file inside it: entry and content together.
    env.c.navigate(env.epoch(), Screen::Files(Some(photos)));
    let input = env.dir.join("pic.png");
    std::fs::write(&input, png(4000, 3000)).unwrap();
    env.put(WsField::Path, input.to_str().unwrap());
    env.act(WsAction::FileAdd(Some(photos)));
    assert_eq!(env.error(), None);
    assert_eq!(env.notice(), Some("File added."));
    let inside = listing(&env, Some(photos));
    assert_eq!(inside.path.len(), 1);
    assert_eq!(inside.files.len(), 1);
    let pic = &inside.files[0];
    assert_eq!(pic.title.as_str(), "pic.png");
    assert_eq!(pic.size, 200);
    assert_eq!(pic.kind, files::FileKind::Image);
    assert!(pic.content.is_some() && pic.thumb.is_none());
    let pic = pic.handle;
    assert!(listing(&env, None).files.is_empty(), "not at the top level");

    // The pump hands the page the thumbnail to make; the notice stays.
    pump(&env);
    assert_eq!(job(&env), Some(pic));
    assert_eq!(env.notice(), Some("File added."));
    // A thumbnail that fails the checks is dropped and ends the job.
    env.act(WsAction::FileThumb(
        pic,
        Zeroizing::new(b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec()),
    ));
    assert_eq!(job(&env), None);
    pump(&env);
    assert!(listing(&env, Some(photos)).files[0].thumb.is_none());
    // "Make thumbnails" queues it again; a good one is stored with its field.
    env.act(WsAction::FileThumbs);
    pump(&env);
    assert_eq!(job(&env), Some(pic));
    env.act(WsAction::FileThumb(pic, Zeroizing::new(jpeg(320, 240))));
    pump(&env);
    let row = listing(&env, Some(photos)).files.remove(0);
    let thumb = row.thumb.expect("stored thumbnail");
    assert_ne!(Some(thumb), row.content, "the content stays the content");
    assert_eq!(row.size, 200);
    // Its route serves it verified, and only while it lives.
    let weak = env.c.session_weak(env.epoch()).unwrap();
    let owner = env.c.peek(env.epoch(), |ws| ws.thumb_owner).unwrap();
    let url = crate::thumbs::thumb_url(owner, &weak, thumb).unwrap();
    let path = &url[url.find("/thumb/").unwrap()..];
    assert_eq!(
        crate::thumbs::describe(path),
        Some(("image/jpeg", jpeg(320, 240).len() as u64))
    );
    assert_eq!(
        crate::thumbs::read(path, 0, 4).unwrap().expose_secret(),
        &[0xff, 0xd8, 0xff, 0xc0]
    );
    assert_eq!(
        crate::thumbs::thumb_url(owner, &weak, thumb).unwrap(),
        url,
        "stable"
    );
    // A file with a thumbnail is not queued again.
    env.act(WsAction::FileThumbs);
    assert_eq!(
        env.notice(),
        Some("Every file here already has its thumbnail.")
    );

    // Rename; move the file to the top level.
    env.act(WsAction::FileDialog(Some(FileDialog::Rename(pic))));
    let shown = env
        .c
        .peek(env.epoch(), |ws| ws.input(WsField::FileName).to_vec());
    assert_eq!(
        shown.as_deref(),
        Some(&b"pic.png"[..]),
        "starts from its name"
    );
    env.put(WsField::FileName, "Beach.png");
    env.act(WsAction::FileRename(pic));
    assert_eq!(env.notice(), Some("Renamed."));
    env.act(WsAction::FileMove(pic, None));
    assert_eq!(env.notice(), Some("Moved."));
    let top = listing(&env, None);
    assert_eq!(top.files[0].title.as_str(), "Beach.png");
    assert_eq!(top.folders[0].items, 0);

    // A folder cannot move into itself or below itself.
    env.act(WsAction::FileDialog(Some(FileDialog::NewFolder)));
    env.put(WsField::FolderName, "2026");
    env.act(WsAction::FolderNew);
    let year = folder(&listing(&env, Some(photos)), "2026");
    env.act(WsAction::FileMove(photos, Some(photos)));
    assert_eq!(env.error(), Some(AppError::FolderLoop));
    env.act(WsAction::FileMove(photos, Some(year)));
    assert_eq!(env.error(), Some(AppError::FolderLoop));
    let to = env.read(|s| files::destinations(s, Some(photos), &CancelToken::new()));
    assert!(to.is_empty(), "only Photos and what is below it exist");
    env.act(WsAction::FileMove(pic, Some(year)));
    assert_eq!(listing(&env, Some(year)).path.len(), 2);

    // Search finds names in every folder, with their place.
    let found = env.read(|s| files::load(s, None, "BEACH", &CancelToken::new()));
    assert_eq!(found.0.files.len(), 1);
    assert_eq!(
        found.0.files[0].place.as_deref().map(|p| p.as_str()),
        Some("2026")
    );

    // Files stay out of the Vault's lists.
    let vault = env.read(|s| {
        s.items_page(
            ItemFilter::default(),
            None,
            PageLimit::default(),
            &CancelToken::new(),
        )
    });
    assert!(vault.items.is_empty());

    // Deleting a folder that holds anything asks first, then trashes it
    // with everything below it; Undo puts them all back.
    env.c.navigate(env.epoch(), Screen::Files(None));
    env.act(WsAction::FileDelete(photos));
    assert_eq!(
        env.c.pending(env.epoch()),
        Some(ConfirmKind::DeleteFolder(2))
    );
    env.act(WsAction::Answer(true));
    assert_eq!(env.error(), None);
    assert!(listing(&env, None).folders.is_empty());
    let undo = env.c.peek(env.epoch(), |ws| ws.undo.clone()).flatten();
    let Some(Undo::Entries(all)) = undo else {
        panic!("a batch undo");
    };
    assert_eq!(all.len(), 3);
    env.act(Undo::Entries(all).action());
    assert_eq!(listing(&env, Some(year)).files.len(), 1);
    // An empty folder or a file goes without asking.
    env.act(WsAction::FileDelete(pic));
    assert_eq!(env.c.pending(env.epoch()), None);
    assert!(listing(&env, Some(year)).files.is_empty());
}

#[test]
fn thumbnails_off_makes_none_and_leaving_files_ends_the_work() {
    let env = Env::unlocked();
    env.c.navigate(env.epoch(), Screen::Files(None));
    let input = env.dir.join("clip.png");
    std::fs::write(&input, png(10, 10)).unwrap();

    env.c.set_thumbnails(false).unwrap();
    assert!(!env.c.thumbnails());
    assert!(crate::prefs::Prefs::load(&env.dir).thumbnails_off);
    env.put(WsField::Path, input.to_str().unwrap());
    env.act(WsAction::FileAdd(None));
    assert_eq!(env.error(), None);
    pump(&env);
    assert_eq!(job(&env), None);
    env.act(WsAction::FileThumbs);
    pump(&env);
    assert_eq!(job(&env), None);

    // On again: the job starts, and leaving the space ends it.
    env.c.set_thumbnails(true).unwrap();
    env.act(WsAction::FileThumbs);
    pump(&env);
    let file = listing(&env, None).files[0].handle;
    assert_eq!(job(&env), Some(file));
    env.c.navigate(env.epoch(), Screen::Tasks);
    assert_eq!(job(&env), None);
    // A late thumbnail is ignored without an error.
    env.c.navigate(env.epoch(), Screen::Files(None));
    env.act(WsAction::FileThumb(file, Zeroizing::new(jpeg(10, 10))));
    assert_eq!(env.error(), None);
    pump(&env);
    assert!(listing(&env, None).files[0].thumb.is_none());
    // The Files home is the folder shown last.
    env.c.navigate(env.epoch(), Screen::Tasks);
    env.c.switch_space(env.epoch(), crate::spaces::Space::Files);
    assert_eq!(env.screen(), Screen::Files(None));
}

#[test]
fn text_files_are_written_and_edited_and_several_files_add_at_once() {
    let env = Env::unlocked();
    env.c.navigate(env.epoch(), Screen::Files(None));

    // A new text file: the name starts as Untitled.txt; no extension gets .txt.
    env.act(WsAction::FileDialog(Some(FileDialog::Text(None))));
    let name = env
        .c
        .peek(env.epoch(), |ws| ws.input(WsField::FileName).to_vec());
    assert_eq!(name.as_deref(), Some(&b"Untitled.txt"[..]));
    env.put(WsField::FileName, "Shopping");
    env.put(WsField::FileText, "milk\neggs ✓\n");
    env.act(WsAction::FileTextSave);
    assert_eq!((env.error(), env.notice()), (None, Some("File added.")));
    let top = listing(&env, None);
    let note = &top.files[0];
    assert_eq!(note.title.as_str(), "Shopping.txt");
    assert!(note.editable());
    let read = |env: &Env, file: EntryHandle| -> Vec<u8> {
        let content = env
            .read(|s| Ok(crate::file_ops::content_of(s, file).unwrap()))
            .unwrap();
        let mut out = Vec::new();
        env.read(|s| s.save_attachment(content.handle, &mut out, None));
        out
    };
    assert_eq!(read(&env, note.handle), "milk\neggs ✓\n".as_bytes());

    // Editing starts from the text and replaces the content in one go.
    let file = note.handle;
    env.act(WsAction::FileDialog(Some(FileDialog::Text(Some(file)))));
    let text = env
        .c
        .peek(env.epoch(), |ws| ws.input(WsField::FileText).to_vec());
    assert_eq!(text.as_deref(), Some("milk\neggs ✓\n".as_bytes()));
    env.put(WsField::FileText, "milk\neggs ✓\nbread\n");
    env.act(WsAction::FileTextSave);
    assert_eq!((env.error(), env.notice()), (None, Some("Saved.")));
    assert_eq!(read(&env, file), b"milk\neggs \xe2\x9c\x93\nbread\n");
    assert_eq!(
        env.read(|s| s.attachments(file)).len(),
        1,
        "the old text is gone"
    );
    // A blank name is refused.
    env.act(WsAction::FileDialog(Some(FileDialog::Text(None))));
    env.put(WsField::FileName, " ");
    env.act(WsAction::FileTextSave);
    assert_eq!(env.error(), Some(AppError::NameRequired));
    env.act(WsAction::FileDialog(None));

    // Several files at once: a folder among them is skipped, the rest added.
    let a = env.dir.join("a.png");
    let b = env.dir.join("b.txt");
    std::fs::write(&a, png(10, 10)).unwrap();
    std::fs::write(&b, b"bee").unwrap();
    env.act(WsAction::FileAddPaths(
        None,
        vec![a.clone(), env.dir.clone(), b.clone()],
    ));
    assert_eq!(env.notice(), Some("Some files could not be added."));
    let names: Vec<String> = listing(&env, None)
        .files
        .iter()
        .map(|f| f.title.to_string())
        .collect();
    assert_eq!(names, ["a.png", "b.txt", "Shopping.txt"]);
    env.act(WsAction::FileAddPaths(None, vec![b]));
    assert_eq!(env.notice(), Some("File added."));
    // Too many at once is refused whole.
    env.act(WsAction::FileAddPaths(None, vec![a; files::MAX_ADD + 1]));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
}

#[test]
fn a_folder_restored_from_the_trash_brings_back_what_was_inside() {
    let env = Env::unlocked();
    env.c.navigate(env.epoch(), Screen::Files(None));
    env.act(WsAction::FileDialog(Some(FileDialog::NewFolder)));
    env.put(WsField::FolderName, "Taxes");
    env.act(WsAction::FolderNew);
    let taxes = folder(&listing(&env, None), "Taxes");
    env.c.navigate(env.epoch(), Screen::Files(Some(taxes)));
    env.act(WsAction::FileDialog(Some(FileDialog::Text(None))));
    env.put(WsField::FileName, "2026.txt");
    env.put(WsField::FileText, "due in April");
    env.act(WsAction::FileTextSave);
    env.c.navigate(env.epoch(), Screen::Files(None));
    env.act(WsAction::FileDelete(taxes));
    env.act(WsAction::Answer(true));
    assert!(listing(&env, None).folders.is_empty());
    // From the Trash, later (not Undo): the folder brings its file back.
    env.act(WsAction::Dismiss);
    env.act(WsAction::Restore(qv_core::ItemHandle::Entry(taxes)));
    assert_eq!(env.error(), None);
    assert_eq!(listing(&env, Some(taxes)).files.len(), 1);
}
