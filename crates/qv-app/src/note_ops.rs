// SPDX-License-Identifier: AGPL-3.0-or-later

//! Note actions and saving (0016 §7.3). The open note is saved by the pump
//! about a second after typing stops, when it is left, at once on Ctrl+S, and
//! on lock; a clean shown note follows changes from elsewhere.
use crate::controller::{AppError, Controller, FormEpoch, Phase};
use crate::notes::{self, Content, NoteClosing};
use crate::workspace::{Screen, Undo, Workspace, WsAction, WsField, on_ws};
use qv_core::{CoreError, EntryHandle, ItemHandle, Session};
use std::sync::atomic::Ordering;

/// The open note, when the note page shows it and it can be edited.
fn open_note(ws: &mut Workspace) -> Result<&mut notes::NoteEdit, AppError> {
    let screen = ws.screen.clone();
    let note = ws.note.as_mut().ok_or(AppError::InvalidInput)?;
    if screen != Screen::Note(note.entry) || note.read_only.is_some() {
        return Err(AppError::InvalidInput);
    }
    Ok(note)
}

/// Runs one note action.
pub(crate) fn run(c: &Controller, epoch: FormEpoch, action: WsAction) -> Result<(), AppError> {
    match action {
        WsAction::NoteNew => {
            let here = c
                .peek(epoch, |ws| {
                    matches!(
                        crate::spaces::of(&ws.screen),
                        Some(crate::spaces::Space::Notes)
                    )
                })
                .unwrap_or(false);
            if !here {
                return Err(AppError::InvalidInput);
            }
            c.navigate(epoch, Screen::Note(None));
            Ok(())
        }
        WsAction::NoteEditPin(on) => c
            .with_ws(epoch, |ws, _| -> Result<(), AppError> {
                let note = open_note(ws)?;
                if note.pinned != on {
                    note.pinned = on;
                    note.changed_now();
                }
                Ok(())
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::NoteEditColour(colour) => c
            .with_ws(epoch, |ws, _| -> Result<(), AppError> {
                let note = open_note(ws)?;
                if note.colour != colour {
                    note.colour = colour;
                    note.changed_now();
                }
                Ok(())
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::NoteSaveNow => c
            .with_ws(epoch, |ws, _| -> Result<(), AppError> {
                let note = open_note(ws)?;
                note.failed = false;
                note.backdate();
                Ok(())
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::NotePin(note, on) => card(c, epoch, note, move |d| {
            notes::set_pinned(d, on)?;
            Ok(())
        }),
        WsAction::NoteColour(note, colour) => card(c, epoch, note, move |d| {
            if crate::tasks::colour_of(d) != colour {
                crate::tasks::set_colour(d, colour)?;
            }
            Ok(())
        }),
        WsAction::NoteEditDelete => {
            let entry = c
                .with_ws(epoch, |ws, _| -> Result<_, AppError> {
                    let screen = ws.screen.clone();
                    let note = ws.note.as_ref().ok_or(AppError::InvalidInput)?;
                    if screen != Screen::Note(note.entry) {
                        return Err(AppError::InvalidInput);
                    }
                    let entry = note.entry;
                    if entry.is_none() {
                        // A new note never stored: discard it.
                        ws.note = None;
                        ws.inputs.remove(&WsField::NoteTitle);
                        ws.inputs.remove(&WsField::NoteText);
                        ws.land(Screen::Notes);
                    }
                    Ok(entry)
                })
                .ok_or(AppError::InvalidInput)??;
            let Some(entry) = entry else {
                return Ok(());
            };
            c.run_op(epoch, None, move |s, _, _| {
                s.delete(ItemHandle::Entry(entry), false)?;
                Ok(on_ws(move |ws| {
                    ws.drop_note(entry);
                    ws.land(Screen::Notes);
                    ws.notice = Some("Moved to the trash.");
                    ws.undo = Some(Undo::Item(ItemHandle::Entry(entry)));
                }))
            })
        }
        _ => Err(AppError::InvalidInput),
    }
}

/// A card's pin or colour: one entry edit. A left note still waiting for
/// its save gets the same change, so that save does not undo it.
fn card(
    c: &Controller,
    epoch: FormEpoch,
    note: EntryHandle,
    change: impl FnOnce(&mut qv_core::EntryDraft) -> Result<(), AppError> + Send + 'static,
) -> Result<(), AppError> {
    c.run_op(epoch, None, move |s, _, _| {
        let mut draft = notes::edit(s, note)?;
        let before = (crate::tasks::colour_of(&draft), notes::pinned_of(&draft));
        change(&mut draft)?;
        let after = (crate::tasks::colour_of(&draft), notes::pinned_of(&draft));
        if after != before {
            s.save_entry(draft)?;
        }
        Ok(on_ws(move |ws| {
            for n in ws.note_closing.iter_mut().filter(|n| n.entry == Some(note)) {
                (n.content.colour, n.content.pinned) = after;
            }
        }))
    })
}

/// A finished save's effect: the open note learns its entry and what is
/// stored; a left note's failed save is kept for the lock.
fn apply_save(
    ws: &mut Workspace,
    id: u64,
    edits: Option<u64>,
    result: Result<Option<EntryHandle>, AppError>,
    revision: u64,
    closing: Option<NoteClosing>,
) {
    let created = match &result {
        Ok(Some(h)) => Some(*h),
        _ => None,
    };
    if let Some(h) = created {
        // A new note's first save: everything waiting for it now names it.
        for n in ws.note_closing.iter_mut().filter(|n| n.id == id) {
            n.entry.get_or_insert(h);
        }
        for s in ws.back.iter_mut().filter(|s| **s == Screen::Note(None)) {
            *s = Screen::Note(Some(h));
        }
    }
    let open = ws.note.as_mut().filter(|n| n.id == id);
    match result {
        Ok(_) => {
            if let Some(n) = open {
                if n.entry.is_none()
                    && let Some(h) = created
                {
                    n.entry = Some(h);
                    if ws.screen == Screen::Note(None) {
                        ws.screen = Screen::Note(Some(h));
                    }
                }
                n.saving = None;
                n.revision = revision;
                if let Some(e) = edits {
                    n.saved = e;
                }
            }
        }
        Err(e) => {
            if let Some(n) = open {
                n.saving = None;
                n.failed = true;
            }
            if let Some(mut n) = closing {
                n.failed = true;
                ws.note_closing.insert(0, n);
            }
            ws.error = Some(e);
        }
    }
}

impl Controller {
    /// The pump's note work (every 200 ms, never while an operation runs):
    /// save a left note, save the open one a second after its last change,
    /// or reload a clean open note the vault changed under.
    pub(crate) fn pump_note(&self) {
        enum Job {
            Save {
                id: u64,
                entry: Option<EntryHandle>,
                content: Content,
                /// The open note's change count; `None` for a left note.
                edits: Option<u64>,
                closing: Option<NoteClosing>,
            },
            Reload(u64, EntryHandle, u64),
        }
        let (epoch, job) = {
            let mut s = self.state();
            if s.phase != Phase::Unlocked || self.0.working.load(Ordering::SeqCst) {
                return;
            }
            let epoch = FormEpoch(s.epoch);
            let Some(ws) = s.workspace.as_mut() else {
                return;
            };
            let job = if let Some(i) = ws.note_closing.iter().position(|n| !n.failed) {
                let n = ws.note_closing.remove(i);
                Some(Job::Save {
                    id: n.id,
                    entry: n.entry,
                    content: n.content.clone(),
                    edits: None,
                    closing: Some(n),
                })
            } else if ws.note.as_ref().is_some_and(notes::NoteEdit::due) {
                match ws.note_content() {
                    Ok(content) => ws.note.as_mut().map(|n| {
                        n.saving = Some(n.edits);
                        Job::Save {
                            id: n.id,
                            entry: n.entry,
                            content,
                            edits: Some(n.edits),
                            closing: None,
                        }
                    }),
                    Err(_) => None,
                }
            } else {
                ws.note
                    .as_ref()
                    .filter(|n| !n.dirty() && n.saving.is_none())
                    .and_then(|n| n.entry.map(|e| Job::Reload(n.id, e, n.revision)))
            };
            (epoch, job)
        };
        match job {
            None => {}
            Some(Job::Reload(id, entry, revision)) => {
                let Some(Ok(now)) = self.read(epoch, Session::view_revision) else {
                    return;
                };
                if now == revision {
                    return;
                }
                let fresh = self.read(epoch, |s| {
                    notes::read(s, entry).map_err(|e| match e {
                        AppError::Core(c) => c,
                        _ => CoreError::InvalidInput,
                    })
                });
                self.with_ws(epoch, move |ws, _| {
                    let still = ws
                        .note
                        .as_ref()
                        .is_some_and(|n| n.id == id && !n.dirty() && n.saving.is_none());
                    if !still {
                        return;
                    }
                    match fresh {
                        Some(Ok(loaded)) => ws.show_note(id, Some(entry), loaded),
                        Some(Err(_)) => {
                            // Gone (trashed or purged elsewhere): back to the list.
                            ws.drop_note(entry);
                            if ws.screen == Screen::Note(Some(entry)) {
                                ws.screen = Screen::Notes;
                            }
                        }
                        None => {}
                    }
                });
            }
            Some(Job::Save {
                id,
                entry,
                content,
                edits,
                closing,
            }) => {
                let back = std::sync::Arc::new(std::sync::Mutex::new(closing));
                let mine = back.clone();
                let started = self.run_background(epoch, move |s, _, _| {
                    let result = notes::save(s, entry, &content);
                    let revision = s.view_revision().unwrap_or(0);
                    let closing = mine.lock().ok().and_then(|mut c| c.take());
                    Ok(on_ws(move |ws| {
                        apply_save(ws, id, edits, result, revision, closing);
                    }))
                });
                if started.is_err() {
                    // Not started (an operation won the race): try again later.
                    let closing = back.lock().ok().and_then(|mut c| c.take());
                    self.with_ws(epoch, |ws, _| {
                        if let Some(n) = closing {
                            ws.note_closing.insert(0, n);
                        }
                        if let Some(n) = ws.note.as_mut().filter(|n| n.id == id) {
                            n.saving = None;
                        }
                    });
                }
            }
        }
    }

    /// On lock or a vault switch: left notes and the open note's unsaved
    /// changes are saved first when no other operation runs (0016 §7.3).
    /// Errors are dropped: the vault is closing.
    pub(crate) fn flush_note(&self) {
        let (session, jobs) = {
            let mut s = self.state();
            if s.phase != Phase::Unlocked || self.0.working.load(Ordering::SeqCst) {
                return;
            }
            let Some(session) = s.session.clone() else {
                return;
            };
            let Some(ws) = s.workspace.as_mut() else {
                return;
            };
            let mut jobs: Vec<(Option<EntryHandle>, Content)> = ws
                .note_closing
                .drain(..)
                .map(|n| (n.entry, n.content))
                .collect();
            let open = ws
                .note
                .as_ref()
                .filter(|n| n.dirty() && n.read_only.is_none() && n.saving.is_none())
                .map(|n| n.entry);
            if let Some(entry) = open
                && let Ok(content) = ws.note_content()
            {
                jobs.push((entry, content));
                ws.note = None;
            }
            (session, jobs)
        };
        for (entry, content) in jobs {
            let _ = notes::save(&session, entry, &content);
        }
    }
}

#[cfg(test)]
#[path = "note_tests.rs"]
mod note_tests;
