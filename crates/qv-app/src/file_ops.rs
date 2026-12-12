// SPDX-License-Identifier: AGPL-3.0-or-later

//! Files actions (0016 §6.3–6.4). Each write is one worker operation over
//! ordinary entry drafts that changes only the folder's or file's shown
//! parts; a new file and a thumbnail are each one transaction.
use std::time::Instant;

use qv_core::{EntryHandle, Session};
use zeroize::Zeroizing;

use crate::controller::{AppError, Controller, FormEpoch};
use crate::files::{self, FILE, FOLDER};
use crate::preview::Kind;
use crate::workspace::{FileDialog, Screen, ThumbJob, Undo, WsAction, WsField, on_ws};

/// How long the page may take to make one thumbnail.
pub(crate) const THUMB_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// An editable folder or file: one version, live, of the Files space.
fn edit(s: &Session, item: EntryHandle) -> Result<qv_core::EntryDraft, AppError> {
    if s.entry_version_count(item)? > 1 {
        return Err(AppError::Conflict);
    }
    let draft = s.edit_entry(item)?;
    if !files::is(&draft, FOLDER) && !files::is(&draft, FILE) {
        return Err(AppError::InvalidInput);
    }
    Ok(draft)
}

/// The folder shown, if the screen is the Files space.
fn shown(c: &Controller, epoch: FormEpoch) -> Result<Option<EntryHandle>, AppError> {
    c.peek(epoch, |ws| match ws.screen {
        Screen::Files(f) => Some(f),
        _ => None,
    })
    .flatten()
    .ok_or(AppError::InvalidInput)
}

/// A trimmed, non-empty name from an input.
fn name(c: &Controller, epoch: FormEpoch, field: WsField) -> Result<Zeroizing<String>, AppError> {
    let name = c
        .peek(epoch, |ws| {
            ws.text(field).map(|t| Zeroizing::new(t.trim().to_owned()))
        })
        .ok_or(AppError::InvalidInput)??;
    if name.is_empty() {
        return Err(AppError::NameRequired);
    }
    Ok(name)
}

/// What the page needs to make a file's thumbnail, when it gets one: its
/// content is an allowed image or video (0016 §6.4) and it has none yet.
pub(crate) fn plan(
    s: &Session,
    file: EntryHandle,
) -> Result<Option<(qv_core::AttachmentHandle, Kind, &'static str, u64)>, AppError> {
    let draft = s.edit_entry(file)?;
    if !files::is(&draft, FILE) {
        return Ok(None);
    }
    let thumb = files::thumb_of(&draft).map(|t| crate::setup_hex(&t));
    let rows = s.attachments(file)?;
    if thumb
        .as_deref()
        .is_some_and(|t| rows.iter().any(|r| r.handle.id_hex() == t))
    {
        return Ok(None);
    }
    let Some(content) = rows
        .iter()
        .find(|r| Some(r.handle.id_hex()) != thumb && !r.conflicted)
    else {
        return Ok(None);
    };
    if content.size == 0 {
        return Ok(None);
    }
    let head_len = usize::try_from(content.size.min(crate::preview::RANGE_MAX as u64))
        .map_err(|_| AppError::InvalidInput)?;
    let head = s.attachment_range(content.handle, 0, head_len, None)?;
    Ok(crate::thumbs::eligible(head.expose_secret(), content.size)
        .map(|(kind, mime)| (content.handle, kind, mime, content.size)))
}

/// Stores a made thumbnail as background work from the pump: one
/// transaction adds it and names it in the file's `Thumbnail` field; an
/// older one is removed afterwards.
pub(crate) fn store_thumb(
    c: &Controller,
    epoch: FormEpoch,
    file: EntryHandle,
    bytes: Zeroizing<Vec<u8>>,
) {
    let _ = c.run_background(epoch, move |s, token, _| {
        let mime = crate::thumbs::check(&bytes)?;
        let draft = edit(s, file)?;
        if !files::is(&draft, FILE) {
            return Err(AppError::InvalidInput);
        }
        // An older thumbnail goes in the same transaction.
        let old = files::thumb_of(&draft).map(|t| crate::setup_hex(&t));
        let replaces = old.and_then(|old| {
            s.attachments(file).ok().and_then(|rows| {
                rows.into_iter()
                    .find(|r| r.handle.id_hex() == old && !r.conflicted)
                    .map(|r| r.handle)
            })
        });
        s.add_attachment_saving(
            draft,
            qv_core::NewAttachment {
                name: files::THUMB_NAME,
                mime,
                replaces,
            },
            &mut bytes.as_slice(),
            Some(token),
            files::set_thumb,
        )?;
        Ok(on_ws(|_| {}))
    });
}

/// The page's job for a planned thumbnail, with its `/make/` route.
pub(crate) fn job(
    owner: u64,
    session: &std::sync::Weak<Session>,
    file: EntryHandle,
    planned: (qv_core::AttachmentHandle, Kind, &'static str, u64),
) -> Option<ThumbJob> {
    let (content, kind, mime, size) = planned;
    let src = crate::thumbs::make_url(owner, session, content, size, mime)?;
    Some(ThumbJob {
        file,
        kind,
        mime,
        size,
        src,
        since: Instant::now(),
    })
}

/// Runs one Files action.
pub(crate) fn run(c: &Controller, epoch: FormEpoch, action: WsAction) -> Result<(), AppError> {
    match action {
        WsAction::FileDialog(dialog) => c
            .with_ws(epoch, |ws, s| {
                if !matches!(ws.screen, Screen::Files(_)) {
                    return Err(AppError::InvalidInput);
                }
                ws.inputs.remove(&WsField::FolderName);
                ws.inputs.remove(&WsField::FileName);
                ws.inputs.remove(&WsField::FileText);
                match dialog {
                    // Renaming starts from the name it has.
                    Some(FileDialog::Rename(item)) => {
                        let draft = edit(s, item)?;
                        let title =
                            crate::workspace::protect(draft.entry().title.expose().as_bytes())?;
                        ws.inputs.insert(WsField::FileName, title);
                    }
                    Some(FileDialog::Text(None)) => {
                        ws.inputs.insert(
                            WsField::FileName,
                            crate::workspace::protect(b"Untitled.txt")?,
                        );
                    }
                    // Editing starts from the file's verified text.
                    Some(FileDialog::Text(Some(item))) => {
                        let draft = edit(s, item)?;
                        let content = content_of(s, item)?.ok_or(AppError::InvalidInput)?;
                        let text = read_text(s, content.handle, content.size)?;
                        ws.inputs.insert(
                            WsField::FileName,
                            crate::workspace::protect(draft.entry().title.expose().as_bytes())?,
                        );
                        ws.inputs.insert(WsField::FileText, text);
                    }
                    _ => {}
                }
                ws.file_dialog = dialog;
                Ok(())
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::FolderNew => {
            let folder = shown(c, epoch)?;
            let name = name(c, epoch, WsField::FolderName)?;
            c.run_op(epoch, None, move |s, _, _| {
                let root = s.root()?;
                s.save_entry(files::new_item(s, root, FOLDER, &name, folder)?)?;
                Ok(on_ws(|ws| {
                    ws.inputs.remove(&WsField::FolderName);
                    ws.file_dialog = None;
                    ws.notice = Some("Folder added.");
                }))
            })
        }
        WsAction::FileAdd(folder) => {
            let source = c
                .peek(epoch, crate::documents::attachment_source)
                .ok_or(AppError::InvalidInput)??;
            let thumbs = c.thumbnails();
            c.run_op(epoch, None, move |s, token, ctl| {
                // Android may have chosen several documents (0016 §6.3).
                #[cfg(target_os = "android")]
                let count = crate::android::picked_count().clamp(1, files::MAX_ADD);
                #[cfg(not(target_os = "android"))]
                let count = 1;
                let mut added = Vec::new();
                let mut failed = 0usize;
                for i in 0..count {
                    #[cfg(target_os = "android")]
                    if count > 1 && !crate::android::select_picked(i) {
                        failed += 1;
                        continue;
                    }
                    let _ = i;
                    let file = crate::documents::open_attachment(ctl, source.clone(), token)
                        .and_then(|(mut reader, name)| {
                            create_file(
                                s,
                                folder,
                                &name,
                                "application/octet-stream",
                                &mut reader,
                                token,
                            )
                        });
                    match file {
                        Ok(f) => added.push(f),
                        // One file: its own error, as before.
                        Err(e) if count == 1 => return Err(e),
                        Err(AppError::Core(qv_core::CoreError::Cancelled)) => break,
                        Err(_) => failed += 1,
                    }
                }
                Ok(on_ws(move |ws| {
                    ws.notice = Some(added_notice(added.len(), failed));
                    if thumbs && matches!(ws.screen, Screen::Files(_)) {
                        ws.thumb_queue.extend(added);
                    }
                }))
            })
        }
        WsAction::FileRename(item) => {
            let name = name(c, epoch, WsField::FileName)?;
            c.run_op(epoch, None, move |s, _, _| {
                let mut draft = edit(s, item)?;
                if draft.entry().title.expose() != name.as_str() {
                    files::set_title(&mut draft, &name)?;
                    s.save_entry(draft)?;
                }
                Ok(on_ws(|ws| {
                    ws.inputs.remove(&WsField::FileName);
                    ws.file_dialog = None;
                    ws.notice = Some("Renamed.");
                }))
            })
        }
        WsAction::FileMove(item, to) => c.run_op(epoch, None, move |s, token, _| {
            if !files::can_move(s, item, to, token)? {
                return Err(AppError::FolderLoop);
            }
            let mut draft = edit(s, item)?;
            let target = to.map(|t| t.id_hex());
            if files::parent_of(&draft).map(|p| crate::setup_hex(&p)) != target {
                files::set_parent(&mut draft, to)?;
                s.save_entry(draft)?;
            }
            Ok(on_ws(|ws| {
                ws.file_dialog = None;
                ws.notice = Some("Moved.");
            }))
        }),
        WsAction::FileDelete(item) => c.run_op(epoch, None, move |s, token, _| {
            let draft = edit(s, item)?;
            let all: Vec<EntryHandle> = if files::is(&draft, FOLDER) {
                let (folders, inside) = files::below(s, item, token)?;
                folders.into_iter().chain(inside).collect()
            } else {
                vec![item]
            };
            drop(draft);
            s.delete_entries(&all)?;
            Ok(on_ws(move |ws| {
                if let Screen::Files(Some(f)) = ws.screen
                    && all.contains(&f)
                {
                    ws.screen = Screen::Files(None);
                }
                ws.file_dialog = None;
                ws.notice = Some("Moved to the trash.");
                ws.undo = Some(if all.len() == 1 {
                    Undo::Item(qv_core::ItemHandle::Entry(item))
                } else {
                    Undo::Entries(all)
                });
            }))
        }),
        WsAction::FileThumbs => {
            let folder = shown(c, epoch)?;
            if !c.thumbnails() {
                return Ok(());
            }
            c.run_op(epoch, None, move |s, token, _| {
                let (listing, _) = files::load(s, folder, "", token)?;
                let missing: Vec<EntryHandle> = listing
                    .files
                    .iter()
                    .filter(|f| f.thumb.is_none() && f.content.is_some())
                    .map(|f| f.handle)
                    .collect();
                let none = missing.is_empty();
                Ok(on_ws(move |ws| {
                    for f in missing {
                        if !ws.thumb_queue.contains(&f) {
                            ws.thumb_queue.push_back(f);
                        }
                    }
                    if none {
                        ws.notice = Some("Every file here already has its thumbnail.");
                    }
                }))
            })
        }
        // A late or refused thumbnail ends quietly: the tile keeps its icon.
        WsAction::FileThumb(file, bytes) => c
            .with_ws(epoch, |ws, _| {
                if ws.thumb_job.as_ref().is_none_or(|j| j.file != file) {
                    return;
                }
                ws.thumb_job = None;
                crate::thumbs::end_make(ws.thumb_owner);
                if crate::thumbs::check(&bytes).is_ok() {
                    ws.thumb_ready = Some((file, bytes));
                }
            })
            .ok_or(AppError::InvalidInput),
        WsAction::FileThumbFailed(file) => c
            .with_ws(epoch, |ws, _| {
                if ws.thumb_job.as_ref().is_some_and(|j| j.file == file) {
                    ws.thumb_job = None;
                    crate::thumbs::end_make(ws.thumb_owner);
                }
            })
            .ok_or(AppError::InvalidInput),
        WsAction::FileAddPaths(folder, paths) => {
            if paths.is_empty() || paths.len() > files::MAX_ADD {
                return Err(AppError::InvalidInput);
            }
            let thumbs = c.thumbnails();
            c.run_op(epoch, None, move |s, token, ctl| {
                let mut added = Vec::new();
                let mut failed = 0usize;
                for path in paths {
                    if token.is_cancelled() {
                        break;
                    }
                    // Each file is its own transaction: one that cannot be
                    // read (a folder, a link, too large) leaves the others.
                    let file = crate::documents::open_attachment(
                        ctl,
                        crate::documents::Source::Path(path),
                        token,
                    )
                    .and_then(|(mut reader, name)| {
                        create_file(
                            s,
                            folder,
                            &name,
                            "application/octet-stream",
                            &mut reader,
                            token,
                        )
                    });
                    match file {
                        Ok(f) => added.push(f),
                        Err(AppError::Core(qv_core::CoreError::Cancelled)) => break,
                        Err(_) => failed += 1,
                    }
                }
                Ok(on_ws(move |ws| {
                    ws.notice = Some(added_notice(added.len(), failed));
                    if thumbs && matches!(ws.screen, Screen::Files(_)) {
                        ws.thumb_queue.extend(added);
                    }
                }))
            })
        }
        WsAction::FileTextSave => {
            let (folder, item, name, text) = c
                .peek(epoch, |ws| -> Result<_, AppError> {
                    let Screen::Files(folder) = ws.screen else {
                        return Err(AppError::InvalidInput);
                    };
                    let Some(FileDialog::Text(item)) = ws.file_dialog else {
                        return Err(AppError::InvalidInput);
                    };
                    let mut name = ws.text(WsField::FileName)?.trim().to_owned();
                    if name.is_empty() {
                        return Err(AppError::NameRequired);
                    }
                    // A name without an extension is a text file's.
                    if !name.contains('.') {
                        name.push_str(".txt");
                    }
                    let text = crate::workspace::protect(ws.input(WsField::FileText))?;
                    Ok((folder, item, Zeroizing::new(name), text))
                })
                .ok_or(AppError::InvalidInput)??;
            c.run_op(epoch, None, move |s, token, _| {
                let mut source = text.expose_secret();
                match item {
                    None => {
                        create_file(s, folder, &name, files::TEXT_MIME, &mut source, token)?;
                    }
                    Some(item) => {
                        let mut draft = edit(s, item)?;
                        files::set_title(&mut draft, &name)?;
                        let replaces = content_of(s, item)?.map(|c| c.handle);
                        s.add_attachment_saving(
                            draft,
                            qv_core::NewAttachment {
                                name: &name,
                                mime: files::TEXT_MIME,
                                replaces,
                            },
                            &mut source,
                            Some(token),
                            |_, _| Ok(()),
                        )?;
                    }
                }
                Ok(on_ws(move |ws| {
                    ws.inputs.remove(&WsField::FileName);
                    ws.inputs.remove(&WsField::FileText);
                    ws.file_dialog = None;
                    ws.notice = Some(if item.is_some() {
                        "Saved."
                    } else {
                        "File added."
                    });
                }))
            })
        }
        WsAction::FileCapture(folder, kind) => {
            let here = c
                .peek(epoch, |ws| ws.screen == Screen::Files(folder))
                .unwrap_or(false);
            if !here {
                return Err(AppError::InvalidInput);
            }
            let title = match folder {
                None => Zeroizing::new("Files".to_owned()),
                Some(f) => c
                    .read(epoch, |s| Ok(crate::views::z(s.entry(f)?.title.expose())))
                    .ok_or(AppError::InvalidInput)??,
            };
            c.with_ws(epoch, |ws, _| -> Result<(), AppError> {
                if ws.preview.take().is_some() {
                    crate::preview::close();
                }
                ws.file_dialog = None;
                ws.inputs.remove(&WsField::CaptureName);
                ws.capture = Some(crate::capture::Capture::open(
                    kind,
                    crate::capture::CaptureTo::Files(folder),
                    title,
                )?);
                Ok(())
            })
            .ok_or(AppError::InvalidInput)?
        }
        _ => Err(AppError::InvalidInput),
    }
}

impl Controller {
    /// Files dragged over the window, or no longer (desktop): the Files
    /// space shows where they would go.
    #[cfg(not(target_os = "android"))]
    #[cfg_attr(not(feature = "ui"), allow(dead_code))]
    pub(crate) fn file_drag(&self, over: bool) {
        let mut s = self.state();
        if s.phase != crate::controller::Phase::Unlocked {
            return;
        }
        let Some(ws) = s.workspace.as_mut() else {
            return;
        };
        let over = over && matches!(ws.screen, Screen::Files(_));
        if ws.file_drag != over {
            ws.file_drag = over;
            s.revision = s.revision.wrapping_add(1);
        }
    }
    /// Files dropped on the window (desktop, 0016 §6.3): added to the shown
    /// folder; elsewhere ignored.
    #[cfg(not(target_os = "android"))]
    #[cfg_attr(not(feature = "ui"), allow(dead_code))]
    pub(crate) fn file_drop(&self, mut paths: Vec<std::path::PathBuf>) {
        self.file_drag(false);
        let epoch = self.snapshot().epoch;
        let Some(Screen::Files(folder)) = self.screen(epoch) else {
            return;
        };
        if paths.is_empty() {
            return;
        }
        paths.truncate(files::MAX_ADD);
        self.act(epoch, WsAction::FileAddPaths(folder, paths));
    }
}

/// The notice after adding files.
fn added_notice(added: usize, failed: usize) -> &'static str {
    match (added, failed) {
        (0, _) => "The files could not be added.",
        (1, 0) => "File added.",
        (_, 0) => "Files added.",
        _ => "Some files could not be added.",
    }
}

/// Stores `source` as a new file in `folder` (`None`: the top level), the
/// entry and its content in one transaction (0016 §6.3). The folder must
/// still be a live folder.
pub(crate) fn create_file(
    s: &Session,
    folder: Option<EntryHandle>,
    name: &str,
    mime: &str,
    source: &mut impl std::io::Read,
    token: &qv_core::CancelToken,
) -> Result<EntryHandle, AppError> {
    if let Some(f) = folder {
        let d = s.edit_entry(f)?;
        if !files::is(&d, FOLDER) {
            return Err(AppError::InvalidInput);
        }
    }
    let root = s.root()?;
    let draft = files::new_item(s, root, FILE, name, folder)?;
    let (entry, _) = s.add_attachment_saving(
        draft,
        qv_core::NewAttachment {
            name,
            mime,
            replaces: None,
        },
        source,
        Some(token),
        |_, _| Ok(()),
    )?;
    Ok(entry)
}

/// A file's content: its first attachment, by record ID, other than the
/// thumbnail its `Thumbnail` field names (0016 §6.1).
pub(crate) fn content_of(
    s: &Session,
    file: EntryHandle,
) -> Result<Option<qv_core::AttachmentSummary>, AppError> {
    let draft = s.edit_entry(file)?;
    let thumb = files::thumb_of(&draft).map(|t| crate::setup_hex(&t));
    Ok(s.attachments(file)?
        .into_iter()
        .find(|r| Some(r.handle.id_hex()) != thumb))
}

/// A text file's content, verified whole, as protected bytes: at most
/// [`files::TEXT_MAX`], UTF-8 without NUL bytes.
fn read_text(
    s: &Session,
    content: qv_core::AttachmentHandle,
    size: u64,
) -> Result<qv_core::SecretBytes, AppError> {
    let len = usize::try_from(size)
        .ok()
        .filter(|n| *n <= files::TEXT_MAX)
        .ok_or(AppError::TooLargeForApp)?;
    let mut out = qv_core::SecretBytes::zeroed(len);
    let mut cursor = std::io::Cursor::new(out.expose_secret_mut());
    s.save_attachment(content, &mut cursor, None)
        .map_err(|_| AppError::PreviewUnavailable)?;
    if cursor.position() != len as u64 {
        return Err(AppError::PreviewUnavailable);
    }
    let text = out.expose_secret();
    if text.contains(&0) || std::str::from_utf8(text).is_err() {
        return Err(AppError::PreviewUnavailable);
    }
    Ok(out)
}

/// The confirmation a Files action needs: trashing a folder that holds
/// anything names how many items go with it (0016 §6.3).
pub(crate) fn confirm(c: &Controller, epoch: FormEpoch, action: &WsAction) -> Option<usize> {
    let WsAction::FileDelete(item) = action else {
        return None;
    };
    let item = *item;
    c.read(epoch, move |s| {
        let draft = s.edit_entry(item)?;
        if !files::is(&draft, FOLDER) {
            return Ok(0);
        }
        let (folders, inside) = files::below(s, item, &qv_core::CancelToken::new())?;
        Ok(folders.len().saturating_sub(1) + inside.len())
    })
    .and_then(Result::ok)
    .filter(|n| *n > 0)
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod file_tests;
