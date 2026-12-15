// SPDX-License-Identifier: AGPL-3.0-or-later

//! Task actions (0016 §3.3). Each write is one worker operation over an
//! ordinary entry draft that changes only the task's shown parts.
use crate::controller::{AppError, Controller, FormEpoch};
use crate::tasks::{self, TaskStatus};
use crate::views::now;
use crate::workspace::{Screen, TaskForm, Undo, WsAction, WsField, on_ws};
use qv_core::{CancelToken, CoreError, EntryHandle, ItemHandle, Session};

/// An editable task: one version, live, hinted `task`.
fn edit(s: &Session, task: EntryHandle) -> Result<qv_core::EntryDraft, AppError> {
    if s.entry_version_count(task)? > 1 {
        return Err(AppError::Conflict);
    }
    let draft = s.edit_entry(task)?;
    let hint = zeroize::Zeroizing::new(draft.entry().type_hint.expose().to_lowercase());
    if qv_core::space_of(&hint) != qv_core::Space::Tasks {
        return Err(AppError::InvalidInput);
    }
    Ok(draft)
}

/// Runs one task action.
pub(crate) fn run(c: &Controller, epoch: FormEpoch, action: WsAction) -> Result<(), AppError> {
    match action {
        WsAction::TaskAdd => {
            // Tasks are not filed in groups (0016 §1.4): a new one goes to
            // the root, in the colour shown.
            let (title, colour) = c
                .with_ws(epoch, |ws, _| -> Result<_, AppError> {
                    if ws.screen != Screen::Tasks {
                        return Err(AppError::InvalidInput);
                    }
                    let title =
                        zeroize::Zeroizing::new(ws.text(WsField::TaskNew)?.trim().to_owned());
                    Ok((title, ws.task_filter))
                })
                .ok_or(AppError::InvalidInput)??;
            if title.is_empty() {
                return Ok(());
            }
            c.run_op(epoch, None, move |s, _, _| {
                let root = s.root()?;
                let mut draft = tasks::new_task(s, root, &title, None, now())?;
                tasks::set_colour(&mut draft, colour)?;
                s.save_entry(draft)?;
                Ok(on_ws(|ws| {
                    ws.inputs.remove(&WsField::TaskNew);
                }))
            })
        }
        WsAction::TaskMove(task, status) => c.run_op(epoch, None, move |s, _, _| {
            let mut draft = edit(s, task)?;
            if tasks::status_of(&draft) != status {
                tasks::moved(&mut draft, status, now())?;
                s.save_entry(draft)?;
            }
            Ok(on_ws(|_| {}))
        }),
        WsAction::TaskColour(task, colour) => c.run_op(epoch, None, move |s, _, _| {
            let mut draft = edit(s, task)?;
            if tasks::colour_of(&draft) != colour {
                tasks::set_colour(&mut draft, colour)?;
                s.save_entry(draft)?;
            }
            Ok(on_ws(|_| {}))
        }),
        WsAction::TaskSetColour(colour) => c
            .with_ws(epoch, |ws, _| -> Result<(), AppError> {
                let form = ws.task_form.as_mut().ok_or(AppError::InvalidInput)?;
                tasks::set_colour(&mut form.draft, colour)
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::TaskToggle(task) => c.run_op(epoch, None, move |s, _, _| {
            let mut draft = edit(s, task)?;
            let to = if tasks::status_of(&draft) == TaskStatus::Done {
                TaskStatus::Todo
            } else {
                TaskStatus::Done
            };
            tasks::moved(&mut draft, to, now())?;
            s.save_entry(draft)?;
            Ok(on_ws(|_| {}))
        }),
        WsAction::TaskOpen(task) => c
            .with_ws(epoch, |ws, s| -> Result<(), AppError> {
                if ws.screen != Screen::Tasks {
                    return Err(AppError::InvalidInput);
                }
                let draft = edit(s, task)?;
                let opened = Some(tasks::status_of(&draft));
                ws.task_form = Some(TaskForm {
                    draft,
                    task: Some(task),
                    back: Screen::Tasks,
                    opened,
                });
                ws.open_form(Screen::TaskEdit);
                Ok(())
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::TaskForEntry(entry) => c
            .with_ws(epoch, |ws, s| -> Result<(), AppError> {
                if ws.screen != Screen::Entry(entry) {
                    return Err(AppError::InvalidInput);
                }
                s.entry(entry)?;
                let draft = tasks::new_task(s, s.root()?, "", Some(&entry.id_hex()), now())?;
                ws.task_form = Some(TaskForm {
                    draft,
                    task: None,
                    back: Screen::Entry(entry),
                    opened: None,
                });
                ws.open_form(Screen::TaskEdit);
                Ok(())
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::TaskSetStatus(status) => c
            .with_ws(epoch, |ws, _| -> Result<(), AppError> {
                let form = ws.task_form.as_mut().ok_or(AppError::InvalidInput)?;
                Ok(tasks::set_status(&mut form.draft, status)?)
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::TaskUnlink => c
            .with_ws(epoch, |ws, _| -> Result<(), AppError> {
                let form = ws.task_form.as_mut().ok_or(AppError::InvalidInput)?;
                Ok(tasks::set_link(&mut form.draft, None)?)
            })
            .ok_or(AppError::InvalidInput)?,
        WsAction::TaskFilter(colour) => c
            .with_ws(epoch, |ws, _| ws.task_filter = colour)
            .ok_or(AppError::InvalidInput),
        WsAction::TaskSave => {
            let form = c
                .with_ws(epoch, |ws, _| -> Result<TaskForm, AppError> {
                    let form = ws.task_form.as_mut().ok_or(AppError::InvalidInput)?;
                    let title = form.draft.entry().title.expose().trim().to_owned();
                    if title.is_empty() {
                        return Err(AppError::NameRequired);
                    }
                    tasks::set_title(&mut form.draft, &title)?;
                    ws.task_form.take().ok_or(AppError::InvalidInput)
                })
                .ok_or(AppError::InvalidInput)??;
            let back = form.back.clone();
            let new = form.task.is_none();
            let mut draft = form.draft;
            // A new task, or a changed status, enters its column now.
            let status = tasks::status_of(&draft);
            if form.opened != Some(status) {
                tasks::moved(&mut draft, status, now())?;
            }
            c.run_op(epoch, None, move |s, _, _| {
                s.save_entry(draft)?;
                Ok(on_ws(move |ws| {
                    ws.land(back);
                    ws.notice = Some(if new { "Task added." } else { "Saved." });
                }))
            })
        }
        WsAction::TaskDelete => {
            let (task, back) = c
                .with_ws(epoch, |ws, _| -> Result<_, AppError> {
                    let form = ws.task_form.as_ref().ok_or(AppError::InvalidInput)?;
                    // A task never saved has nothing to delete: Cancel.
                    let task = form.task.ok_or(AppError::InvalidInput)?;
                    Ok((task, form.back.clone()))
                })
                .ok_or(AppError::InvalidInput)??;
            c.run_op(epoch, None, move |s, _, _| {
                s.delete(ItemHandle::Entry(task), false)?;
                Ok(on_ws(move |ws| {
                    ws.task_form = None;
                    ws.land(back);
                    ws.notice = Some("Moved to the trash.");
                    ws.undo = Some(Undo::Item(ItemHandle::Entry(task)));
                }))
            })
        }
        WsAction::TaskClearDone => {
            let (query, colour) = board_filter(c, epoch)?;
            c.run_op(epoch, None, move |s, cancel, _| {
                let done = shown_done(s, &query, colour, cancel)?;
                if done.is_empty() {
                    return Ok(on_ws(|_| {}));
                }
                s.delete_entries(&done)?;
                Ok(on_ws(move |ws| {
                    ws.notice = Some(if done.len() == 1 {
                        "Moved the done task to the trash."
                    } else {
                        "Moved the done tasks to the trash."
                    });
                    ws.undo = Some(Undo::Entries(done));
                }))
            })
        }
        WsAction::TaskDuplicate(task, to) => c.run_op(epoch, None, move |s, _, _| {
            let source = edit(s, task)?;
            let copy = tasks::duplicate(s, &source, to, now())?;
            s.save_entry(copy)?;
            Ok(on_ws(move |ws| {
                ws.notice = Some(match to {
                    TaskStatus::Todo => "Duplicated to To do.",
                    TaskStatus::Doing => "Duplicated to Doing.",
                    TaskStatus::Done => "Duplicated to Done.",
                });
            }))
        }),
        _ => Err(AppError::InvalidInput),
    }
}

/// The board's search and colour filter.
fn board_filter(
    c: &Controller,
    epoch: FormEpoch,
) -> Result<(zeroize::Zeroizing<String>, Option<u8>), AppError> {
    c.with_ws(epoch, |ws, _| -> Result<_, AppError> {
        if ws.screen != Screen::Tasks {
            return Err(AppError::InvalidInput);
        }
        Ok((
            zeroize::Zeroizing::new(ws.text(WsField::TaskQuery)?.to_owned()),
            ws.task_filter,
        ))
    })
    .ok_or(AppError::InvalidInput)?
}

/// The Done tasks the board shows: its search and colour filter apply
/// (0016 §3.3).
fn shown_done(
    s: &Session,
    query: &str,
    colour: Option<u8>,
    cancel: &CancelToken,
) -> Result<Vec<EntryHandle>, CoreError> {
    let (rows, _, _) = tasks::load(s, query, cancel)?;
    Ok(rows
        .iter()
        .filter(|r| r.status == TaskStatus::Done && (colour.is_none() || r.colour == colour))
        .map(|r| r.handle)
        .collect())
}

/// How many Done tasks *Clear done* would move to the trash, when any: it
/// asks first (0016 §3.3).
pub(crate) fn confirm(c: &Controller, epoch: FormEpoch, action: &WsAction) -> Option<usize> {
    if !matches!(action, WsAction::TaskClearDone) {
        return None;
    }
    let (query, colour) = board_filter(c, epoch).ok()?;
    c.read(epoch, move |s| {
        shown_done(s, &query, colour, &CancelToken::new()).map(|d| d.len())
    })
    .and_then(Result::ok)
    .filter(|n| *n > 0)
}

#[cfg(test)]
#[path = "task_tests.rs"]
mod task_tests;
