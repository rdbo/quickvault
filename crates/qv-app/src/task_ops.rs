// SPDX-License-Identifier: AGPL-3.0-or-later

//! Task actions (0016 §3.3). Each write is one worker operation over an
//! ordinary entry draft that changes only the task's shown parts.
use crate::controller::{AppError, Controller, FormEpoch};
use crate::tasks::{self, TaskStatus};
use crate::workspace::{Screen, TaskForm, Undo, WsAction, WsField, on_ws};
use qv_core::{EntryHandle, ItemHandle, Session};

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
            let (title, group) = c
                .with_ws(epoch, |ws, s| -> Result<_, AppError> {
                    if ws.screen != Screen::Tasks {
                        return Err(AppError::InvalidInput);
                    }
                    let title =
                        zeroize::Zeroizing::new(ws.text(WsField::TaskNew)?.trim().to_owned());
                    let group = match ws.task_filter {
                        Some(g) => g,
                        None => s.root()?,
                    };
                    Ok((title, group))
                })
                .ok_or(AppError::InvalidInput)??;
            if title.is_empty() {
                return Ok(());
            }
            c.run_op(epoch, None, move |s, _, _| {
                let draft = tasks::new_task(s, group, &title, None)?;
                s.save_entry(draft)?;
                Ok(on_ws(|ws| {
                    ws.inputs.remove(&WsField::TaskNew);
                }))
            })
        }
        WsAction::TaskMove(task, status) => c.run_op(epoch, None, move |s, _, _| {
            let mut draft = edit(s, task)?;
            if tasks::status_of(&draft) != status {
                tasks::set_status(&mut draft, status)?;
                s.save_entry(draft)?;
            }
            Ok(on_ws(|_| {}))
        }),
        WsAction::TaskToggle(task) => c.run_op(epoch, None, move |s, _, _| {
            let mut draft = edit(s, task)?;
            let to = if tasks::status_of(&draft) == TaskStatus::Done {
                TaskStatus::Todo
            } else {
                TaskStatus::Done
            };
            tasks::set_status(&mut draft, to)?;
            s.save_entry(draft)?;
            Ok(on_ws(|_| {}))
        }),
        WsAction::TaskOpen(task) => c
            .with_ws(epoch, |ws, s| -> Result<(), AppError> {
                if ws.screen != Screen::Tasks {
                    return Err(AppError::InvalidInput);
                }
                let draft = edit(s, task)?;
                ws.task_form = Some(TaskForm {
                    draft,
                    task: Some(task),
                    back: Screen::Tasks,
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
                let detail = s.entry(entry)?;
                let group = match detail.group {
                    Some(g) => g,
                    None => s.root()?,
                };
                let draft = tasks::new_task(s, group, "", Some(&entry.id_hex()))?;
                ws.task_form = Some(TaskForm {
                    draft,
                    task: None,
                    back: Screen::Entry(entry),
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
        WsAction::TaskFilter(group) => c
            .with_ws(epoch, |ws, _| ws.task_filter = group)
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
            c.run_op(epoch, None, move |s, _, _| {
                s.save_entry(form.draft)?;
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
        _ => Err(AppError::InvalidInput),
    }
}

#[cfg(test)]
#[path = "task_tests.rs"]
mod task_tests;
