// SPDX-License-Identifier: AGPL-3.0-or-later

//! Section pages and the LAN panel.
use super::super::refs::Target;
use super::{Ctx, convert, items};
use crate::controller::View;
use crate::page_read::{Lane, Rows, Spec};
use crate::views;
use crate::workspace::{Pane, Report, RevealKey, Screen, WsField};
use qv_ui_api as api;
use qv_ui_api::{Icon, Z};
use zeroize::Zeroizing;

pub(super) fn page(
    ctx: &mut Ctx<'_>,
    view: &View,
    screen: &Screen,
    report: Option<Report>,
) -> api::Page {
    if !matches!(screen, Screen::Board(_)) {
        ctx.ui.item_picker = false;
    }
    let key = match screen {
        Screen::Settings(p) => format!("{}-Settings-{p:?}", ctx.epoch.0),
        s => format!("{}-{s:?}", ctx.epoch.0),
    };
    let body = match screen {
        Screen::Generator => generator(ctx),
        Screen::Devices => devices(ctx, view),
        Screen::Trash => trash(ctx),
        Screen::Conflicts => conflicts(ctx),
        Screen::ConflictRecord(r) => compare(ctx, r),
        Screen::Snapshots => snapshots(ctx),
        Screen::Archives => api::PageBody::Archives(api::Archives {
            picker: items::picker(),
        }),
        Screen::Settings(p) => settings(ctx, view, *p),
        Screen::More => settings(ctx, view, Pane::Overview),
        Screen::Autofill => autofill(ctx),
        Screen::Tasks | Screen::TaskEdit => tasks(ctx),
        Screen::Boards => boards(ctx),
        Screen::Board(h) => board(ctx, *h),
        Screen::Files(f) => files(ctx, *f),
        Screen::Notes => notes(ctx),
        Screen::Note(_) => note(ctx),
        _ => api::PageBody::Empty,
    };
    api::Page {
        key,
        report: report.as_ref().map(super::shell::report),
        body,
    }
}

fn task_link(refs: &mut super::super::refs::Refs, l: &crate::tasks::LinkRow) -> api::TaskLink {
    api::TaskLink {
        id: refs.issue(Target::Entry(l.handle)),
        title: Z::from(l.title.clone()),
        hue: convert::item_hue(l.colour, &l.handle.id_hex()).to_owned(),
    }
}

/// The Tasks space: the board, its filters and the open form (0016 §3).
fn tasks(ctx: &mut Ctx<'_>) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let text = |b: &[u8]| Zeroizing::new(String::from_utf8_lossy(b).into_owned());
    let Some((filter, query, draft)) = c.peek(epoch, |ws| {
        (
            ws.task_filter,
            text(ws.input(WsField::TaskQuery)),
            text(ws.input(WsField::TaskNew)),
        )
    }) else {
        return unreadable(None);
    };
    let (_, read) = ctx.hooks.page(
        c,
        epoch,
        "tasks",
        Lane::Main,
        2,
        Spec::Tasks {
            query: query.clone(),
        },
    );
    let page = read.as_ref().and_then(|r| r.page.clone());
    let (rows, more) = match page.as_deref().map(|p| &p.rows) {
        Some(Rows::Tasks { rows, more }) => (rows.clone(), *more),
        _ => (Vec::new(), false),
    };
    // Colour labels (0016 §3.5): a chip for each colour in use, and the
    // one shown even when no task has it any more.
    let mut used = [0usize; 12];
    for r in &rows {
        if let Some(n) = r.colour {
            used[usize::from(n) % 12] += 1;
        }
    }
    let mut chips = vec![api::TaskChip {
        colour: None,
        count: rows.len(),
        on: filter.is_none(),
    }];
    chips.extend(
        (0..12u8)
            .filter(|n| used[usize::from(*n)] > 0 || filter == Some(*n))
            .map(|n| api::TaskChip {
                colour: Some(n),
                count: used[usize::from(n)],
                on: filter == Some(n),
            }),
    );
    let columns = crate::tasks::TaskStatus::ALL
        .iter()
        .map(|status| api::TaskColumn {
            status: convert::task_status(*status),
            label: status.label().to_owned(),
            cards: rows
                .iter()
                .filter(|r| r.status == *status && (filter.is_none() || r.colour == filter))
                .map(|r| api::TaskCard {
                    id: ctx.refs.issue(Target::Entry(r.handle)),
                    title: Z::from(r.title.clone()),
                    due: r.due.clone(),
                    link: r.link.as_ref().map(|l| task_link(ctx.refs, l)),
                    colour: r.colour,
                    conflict: r.conflict,
                    since: r.since.map(|t| t.0),
                })
                .collect(),
        })
        .collect();
    let form = c
        .peek(epoch, |ws| {
            ws.task_form.as_ref().map(|f| {
                let e = f.draft.entry();
                (
                    Z::from(e.title.expose()),
                    Z::from(e.notes.as_ref().map_or("", qv_core::Text::expose)),
                    e.expires_at.map(crate::tasks::due_date).unwrap_or_default(),
                    crate::tasks::status_of(&f.draft),
                    crate::tasks::link_of(&f.draft),
                    crate::tasks::colour_of(&f.draft),
                    f.task.is_none(),
                    // A new task has no times yet.
                    f.opened.map(|saved| {
                        (
                            e.created_at.0,
                            crate::tasks::time_of(&f.draft, crate::tasks::STARTED).map(|t| t.0),
                            crate::tasks::time_of(&f.draft, crate::tasks::SINCE).map(|t| t.0),
                            saved,
                        )
                    }),
                )
            })
        })
        .flatten();
    let form = form.map(|(title, notes, due, status, link, colour, new, times)| {
        let link = link.and_then(|id| {
            let read = c.read(epoch, |s| {
                Ok(s.linked_entries(&[id])?
                    .pop()
                    .flatten()
                    .map(|e| crate::tasks::LinkRow {
                        handle: e.handle,
                        title: Zeroizing::new(e.title.expose().to_owned()),
                        colour: crate::editor::colour(e.icon.as_ref().map(qv_core::Text::expose)),
                    }))
            });
            ctx.hooks
                .last("tasks.form-link", read)
                .and_then(Result::ok)
                .flatten()
                .map(|l| task_link(ctx.refs, &l))
        });
        api::TaskForm {
            title,
            notes,
            due,
            status: convert::task_status(status),
            link,
            colour,
            new,
            created: times.map(|t| t.0),
            started: times.and_then(|t| t.1),
            since: times.and_then(|t| t.2),
            saved: times.map(|t| convert::task_status(t.3)),
        }
    });
    api::PageBody::Tasks(Box::new(api::Tasks {
        columns,
        draft: Z::from(draft),
        query: Z::from(query),
        chips,
        more,
        loading: page.is_none() && read.as_ref().is_some_and(|r| r.loading),
        error: read
            .as_ref()
            .and_then(|r| r.error)
            .map(|e| e.message().to_owned()),
        form,
    }))
}

/// The Notes space's cards (0016 §7.2).
fn notes(ctx: &mut Ctx<'_>) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let Some(query) = c.peek(epoch, |ws| {
        Zeroizing::new(String::from_utf8_lossy(ws.input(WsField::NoteQuery)).into_owned())
    }) else {
        return unreadable(None);
    };
    let (_, read) = ctx.hooks.page(
        c,
        epoch,
        "notes",
        Lane::Main,
        2,
        Spec::Notes {
            query: query.clone(),
        },
    );
    let page = read.as_ref().and_then(|r| r.page.clone());
    let (rows, more) = match page.as_deref().map(|p| &p.rows) {
        Some(Rows::Notes { rows, more }) => (rows.clone(), *more),
        _ => (Vec::new(), false),
    };
    let mut out = api::Notes {
        pinned: Vec::new(),
        others: Vec::new(),
        query: Z::from(query),
        more,
        loading: page.is_none() && read.as_ref().is_some_and(|r| r.loading),
        error: read
            .as_ref()
            .and_then(|r| r.error)
            .map(|e| e.message().to_owned()),
    };
    for r in &rows {
        let card = api::NoteCard {
            id: ctx.refs.issue(Target::Entry(r.handle)),
            title: Z::from(r.title.clone()),
            start: Z::from(r.start.clone()),
            colour: r.colour,
            pinned: r.pinned,
            modified: crate::tasks::due_date(r.modified),
            conflict: r.conflict,
        };
        if r.pinned {
            out.pinned.push(card);
        } else {
            out.others.push(card);
        }
    }
    api::PageBody::Notes(Box::new(out))
}

/// The open note (0016 §7.3): its inputs, or a read-only note's text.
fn note(ctx: &mut Ctx<'_>) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let text = |b: &[u8]| Zeroizing::new(String::from_utf8_lossy(b).into_owned());
    let read = c
        .peek(epoch, |ws| {
            ws.note.as_ref().map(|n| {
                let (title, body) = match &n.shown {
                    Some((t, b)) => (t.clone(), b.clone()),
                    None => (
                        text(ws.input(WsField::NoteTitle)),
                        text(ws.input(WsField::NoteText)),
                    ),
                };
                let state = if n.failed {
                    api::NoteState::Failed
                } else if n.dirty() || n.saving.is_some() {
                    api::NoteState::Saving
                } else if n.entry.is_none() {
                    api::NoteState::Empty
                } else {
                    api::NoteState::Saved
                };
                (
                    n.entry,
                    n.id,
                    title,
                    body,
                    n.colour,
                    n.pinned,
                    state,
                    n.read_only.map(|r| r.message().to_owned()),
                )
            })
        })
        .flatten();
    let Some((entry, opening, title, body, colour, pinned, state, read_only)) = read else {
        return unreadable(None);
    };
    api::PageBody::Note(Box::new(api::Note {
        id: entry.map(|e| ctx.refs.issue(Target::Entry(e))),
        opening,
        title: Z::from(title),
        text: Z::from(body),
        colour,
        pinned,
        state,
        read_only,
        max: crate::notes::TEXT_MAX,
    }))
}

/// The Canvas space's board list (0016 §4).
fn boards(ctx: &mut Ctx<'_>) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let text = |b: &[u8]| Zeroizing::new(String::from_utf8_lossy(b).into_owned());
    let Some((query, name)) = c.peek(epoch, |ws| {
        (
            text(ws.input(WsField::BoardQuery)),
            text(ws.input(WsField::BoardName)),
        )
    }) else {
        return unreadable(None);
    };
    let (_, read) = ctx.hooks.page(
        c,
        epoch,
        "boards",
        Lane::Main,
        2,
        Spec::Boards {
            query: query.clone(),
        },
    );
    let page = read.as_ref().and_then(|r| r.page.clone());
    let (rows, more) = match page.as_deref().map(|p| &p.rows) {
        Some(Rows::Boards { rows, more }) => (rows.clone(), *more),
        _ => (Vec::new(), false),
    };
    api::PageBody::Boards(api::Boards {
        rows: rows
            .iter()
            .map(|r| api::BoardRow {
                id: ctx.refs.issue(Target::Entry(r.handle)),
                title: Z::from(r.title.clone()),
                modified: crate::tasks::due_date(qv_core::Timestamp(r.modified)),
                hue: convert::item_hue(r.colour, &r.handle.id_hex()).to_owned(),
                conflict: r.conflict,
            })
            .collect(),
        query: Z::from(query),
        name: Z::from(name),
        more,
        loading: page.is_none() && read.as_ref().is_some_and(|r| r.loading),
        error: read
            .as_ref()
            .and_then(|r| r.error)
            .map(|e| e.message().to_owned()),
    })
}

/// The Files space (0016 §6): a folder's tiles or a search's matches, the
/// open dialog and the thumbnail the page is asked to make.
fn files(ctx: &mut Ctx<'_>, folder: Option<qv_core::EntryHandle>) -> api::PageBody {
    use crate::workspace::FileDialog;
    let c = ctx.c;
    let epoch = ctx.epoch;
    let text = |b: &[u8]| Zeroizing::new(String::from_utf8_lossy(b).into_owned());
    let Some((query, folder_name, file_name, file_text, dialog, job, making, owner)) =
        c.peek(epoch, |ws| {
            (
                text(ws.input(WsField::FileQuery)),
                text(ws.input(WsField::FolderName)),
                text(ws.input(WsField::FileName)),
                text(ws.input(WsField::FileText)),
                ws.file_dialog,
                ws.thumb_job
                    .as_ref()
                    .map(|j| (j.file, j.kind, j.mime, j.size, j.src.clone())),
                ws.thumb_job.is_some() || !ws.thumb_queue.is_empty(),
                (ws.thumb_owner, ws.file_drag),
            )
        })
    else {
        return unreadable(None);
    };
    let (_, read) = ctx.hooks.page(
        c,
        epoch,
        "files",
        Lane::Main,
        2,
        Spec::Files {
            folder,
            query: query.clone(),
        },
    );
    let page = read.as_ref().and_then(|r| r.page.clone());
    let listing = match page.as_deref().map(|p| &p.rows) {
        Some(Rows::Files(l)) => Some(l.clone()),
        _ => None,
    };
    let thumbnails = c.thumbnails();
    let weak = thumbnails.then(|| c.session_weak(epoch)).flatten();
    let refs = &mut *ctx.refs;
    let mut out = api::Files {
        folder: folder.map(|f| refs.issue(Target::Entry(f))),
        path: Vec::new(),
        folders: Vec::new(),
        files: Vec::new(),
        query: Z::from(query),
        more: false,
        loading: listing.is_none() && read.as_ref().is_some_and(|r| r.loading),
        error: read
            .as_ref()
            .and_then(|r| r.error)
            .map(|e| e.message().to_owned()),
        thumbnails,
        making,
        dialog: None,
        make: None,
        picker: items::picker(),
        dragging: owner.1,
    };
    let title_of = |listing: &Option<Box<crate::files::Listing>>, e: qv_core::EntryHandle| {
        listing.as_ref().and_then(|l| {
            l.folders
                .iter()
                .find(|f| f.handle == e)
                .map(|f| f.title.clone())
                .or_else(|| {
                    l.files
                        .iter()
                        .find(|f| f.handle == e)
                        .map(|f| f.title.clone())
                })
        })
    };
    if let Some(l) = &listing {
        out.more = l.more;
        out.path = l
            .path
            .iter()
            .map(|(h, t)| api::FileCrumb {
                id: refs.issue(Target::Entry(*h)),
                title: Z::from(t.clone()),
            })
            .collect();
        out.folders = l
            .folders
            .iter()
            .map(|f| api::SpaceFolder {
                id: refs.issue(Target::Entry(f.handle)),
                title: Z::from(f.title.clone()),
                items: f.items,
                place: f.place.clone().map(Z::from),
                conflict: f.conflict,
            })
            .collect();
        out.files = l
            .files
            .iter()
            .map(|f| api::SpaceFile {
                id: refs.issue(Target::Entry(f.handle)),
                title: Z::from(f.title.clone()),
                content: f.content.map(|a| refs.issue(Target::Attachment(a))),
                size: if f.content.is_some() {
                    views::human_size(f.size)
                } else {
                    "Empty".to_owned()
                },
                kind: match f.kind {
                    crate::files::FileKind::Image => api::FileKind::Image,
                    crate::files::FileKind::Video => api::FileKind::Video,
                    crate::files::FileKind::Audio => api::FileKind::Audio,
                    crate::files::FileKind::Text => api::FileKind::Text,
                    crate::files::FileKind::Other => api::FileKind::Other,
                },
                // Only one the checks could pass gets a route (0016 §6.4).
                thumb: weak
                    .as_ref()
                    .zip(f.thumb)
                    .filter(|_| (1..=crate::thumbs::THUMB_MAX as u64).contains(&f.thumb_size))
                    .and_then(|(w, t)| {
                        crate::thumbs::thumb_url(owner.0, w, t).map(|u| (Z::from(u), f.thumb_size))
                    }),
                editable: f.editable(),
                place: f.place.clone().map(Z::from),
                conflict: f.conflict,
            })
            .collect();
    }
    out.dialog = match dialog {
        None => None,
        Some(FileDialog::Text(e)) => Some(api::FilesDialog::Text {
            id: e.map(|e| refs.issue(Target::Entry(e))),
            name: Z::from(file_name),
            text: Z::from(file_text),
            max: crate::files::TEXT_MAX,
        }),
        Some(FileDialog::NewFolder) => Some(api::FilesDialog::NewFolder {
            name: Z::from(folder_name),
        }),
        Some(FileDialog::Rename(e)) => Some(api::FilesDialog::Rename {
            id: refs.issue(Target::Entry(e)),
            title: Z::from(title_of(&listing, e).unwrap_or_default()),
            name: Z::from(file_name),
        }),
        Some(FileDialog::Move(e)) => {
            let to = c
                .read(epoch, |s| {
                    crate::files::destinations(s, Some(e), &qv_core::CancelToken::new())
                })
                .and_then(Result::ok)
                .unwrap_or_default();
            Some(api::FilesDialog::Move {
                id: refs.issue(Target::Entry(e)),
                title: Z::from(title_of(&listing, e).unwrap_or_default()),
                to: to
                    .into_iter()
                    .map(|(h, t)| api::FileCrumb {
                        id: refs.issue(Target::Entry(h)),
                        title: Z::from(t),
                    })
                    .collect(),
            })
        }
    };
    out.make = job.map(|(file, kind, mime, size, src)| api::ThumbMake {
        file: refs.issue(Target::Entry(file)),
        video: kind == crate::preview::Kind::Video,
        src: Z::from(src),
        mime: mime.to_owned(),
        size,
        edge: crate::thumbs::MAKE_EDGE,
        max: crate::thumbs::THUMB_MAX,
    });
    api::PageBody::Files(Box::new(out))
}

/// The open board (0016 §4.4): its elements, with chips' titles resolved.
fn board(ctx: &mut Ctx<'_>, entry: qv_core::EntryHandle) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let shown = c
        .peek(epoch, |ws| {
            let name =
                Zeroizing::new(String::from_utf8_lossy(ws.input(WsField::BoardName)).into_owned());
            ws.board.as_ref().filter(|b| b.entry == entry).map(|b| {
                let (undo, redo) = b.editor.history();
                let elements: Vec<crate::board::Element> = b
                    .editor
                    .scene()
                    .lines()
                    .iter()
                    .filter_map(|l| match l {
                        crate::board::Line::Known(e) => Some(e.clone()),
                        crate::board::Line::Unknown { .. } => None,
                    })
                    .collect();
                (
                    b.title.clone(),
                    name,
                    elements,
                    b.ops,
                    b.read_only.map(|r| r.message().to_owned()),
                    undo,
                    redo,
                    b.dirty(),
                )
            })
        })
        .flatten();
    let Some((title, name, elements, ops, read_only, undo, redo, dirty)) = shown else {
        return unreadable(c.status(epoch).and_then(|s| s.1));
    };
    // Chips show their item's title and colour only (0016 §4.7).
    let links: Vec<qv_core::RecordId> = elements
        .iter()
        .filter_map(|e| e.link.map(qv_core::RecordId))
        .collect();
    let linked = if links.is_empty() {
        Vec::new()
    } else {
        let read = c.read(epoch, |s| {
            Ok(s.linked_entries(&links)?
                .into_iter()
                .map(|e| {
                    e.map(|e| {
                        (
                            e.handle,
                            Zeroizing::new(e.title.expose().to_owned()),
                            crate::editor::colour(e.icon.as_ref().map(qv_core::Text::expose)),
                        )
                    })
                })
                .collect::<Vec<_>>())
        });
        ctx.hooks
            .last("board.chips", read)
            .and_then(Result::ok)
            .unwrap_or_default()
    };
    let mut linked = linked.into_iter();
    let elements = elements
        .iter()
        .map(|e| {
            let chip = e
                .link
                .and_then(|_| linked.next().flatten())
                .map(|(h, t, colour)| api::BoardChip {
                    entry: Some(ctx.refs.issue(Target::Entry(h))),
                    title: Z::from(t),
                    hue: convert::item_hue(colour, &h.id_hex()).to_owned(),
                });
            convert::board_element(e, chip)
        })
        .collect();
    // The item picker: Vault search in the overlay lane (0016 §4.7).
    let (picker, query) = if ctx.ui.item_picker {
        let query = c
            .peek(epoch, |ws| {
                Zeroizing::new(String::from_utf8_lossy(ws.input(WsField::Command)).into_owned())
            })
            .unwrap_or_default();
        let (_, read) = ctx.hooks.page(
            c,
            epoch,
            "board.picker",
            Lane::Overlay,
            2,
            if query.is_empty() {
                Spec::Items {
                    group: None,
                    kind: None,
                    query: Zeroizing::new(String::new()),
                    recovered: false,
                    full_search: false,
                }
            } else {
                Spec::Search(query.clone())
            },
        );
        let page = read.as_ref().and_then(|r| r.page.clone());
        let rows: Vec<crate::views::EntryRow> = match page.as_deref().map(|p| &p.rows) {
            Some(Rows::Search { entries, .. }) => entries.clone(),
            Some(Rows::Items { items, .. }) => items.iter().map(|i| i.row.clone()).collect(),
            _ => Vec::new(),
        };
        let hits = rows
            .iter()
            .map(|e| api::Hit {
                id: ctx.refs.issue(Target::Entry(e.handle)),
                hue: convert::item_hue(e.colour, &e.handle.id_hex()).to_owned(),
                glyph: convert::entry_glyph(e.kind, &e.title),
                title: Z::from(e.title.clone()),
                sub: Z::from(e.subtitle.clone()),
            })
            .collect();
        (Some(hits), query)
    } else {
        (None, Zeroizing::new(String::new()))
    };
    let board = entry.id_hex();
    let view = c
        .peek(epoch, |ws| {
            ws.board_views
                .iter()
                .find(|(b, _)| *b == board)
                .map(|(_, v)| v.page())
        })
        .flatten();
    api::PageBody::Board(Box::new(api::Board {
        id: ctx.refs.issue(Target::Entry(entry)),
        title: Z::from(title),
        name: Z::from(name),
        elements,
        ops,
        read_only,
        undo,
        redo,
        dirty,
        picker,
        query: Z::from(query),
        view,
    }))
}

/// Settings' quick-unlock line for the open vault: each vault has its own
/// (plan 0074).
fn quick_line(policy: Option<qv_core::platform::QuickPolicy>) -> &'static str {
    match policy {
        Some(qv_core::platform::QuickPolicy::Class3) => "Fingerprint unlock is on",
        Some(qv_core::platform::QuickPolicy::DeviceCredential) => "Screen-lock unlock is on",
        None => "Fingerprint unlock; autofill on supported phones",
    }
}

fn unreadable(error: Option<crate::controller::AppError>) -> api::PageBody {
    api::PageBody::Unreadable(
        error
            .map_or("Loading…", crate::controller::AppError::message)
            .to_owned(),
    )
}

fn generated(c: &crate::controller::Controller, epoch: crate::controller::FormEpoch) -> Option<Z> {
    c.generated(epoch)
        .map(|(v, _)| Z::from(views::z(&String::from_utf8_lossy(v.expose_secret()))))
        .filter(|z| !z.is_empty())
}

fn generator(ctx: &mut Ctx<'_>) -> api::PageBody {
    let Some(form) = ctx.c.generator_form(ctx.epoch) else {
        return unreadable(None);
    };
    api::PageBody::Generator(api::Generator {
        value: generated(ctx.c, ctx.epoch),
        mode: convert::gen_mode(form.mode),
        length: form.length,
        words: form.words,
        pin: form.pin,
        flags: form.flags,
        separator: form.separator.clone(),
        exclude: Z::from(form.exclude.clone()),
        bits: form.bits,
    })
}

fn devices(ctx: &mut Ctx<'_>, view: &View) -> api::PageBody {
    let c = ctx.c;
    let vault = c
        .open_vault()
        .map(|v| convert::vault_choice(ctx.refs, &v, true, false));
    api::PageBody::Devices(api::Devices {
        scanned: c.lan_scanned(ctx.epoch),
        scan: cfg!(target_os = "android") && crate::qr::camera_available(),
        vault,
        busy: view.busy,
    })
}

fn trash(ctx: &mut Ctx<'_>) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let (_, read) = ctx
        .hooks
        .page(c, epoch, "trash", Lane::Main, 2, Spec::Trash);
    let page = read.as_ref().and_then(|r| r.page.clone());
    let rows = match page.as_deref().map(|p| &p.rows) {
        Some(Rows::Trash(rows)) => rows.clone(),
        _ => Vec::new(),
    };
    let expiry = match c.read(epoch, qv_core::Session::expiry_summary) {
        Some(Ok(v)) => v,
        other => return unreadable(other.and_then(Result::err)),
    };
    api::PageBody::Trash(api::Trash {
        clock_anomaly: expiry.clock_anomaly,
        items: rows
            .iter()
            .map(|t| api::TrashRow {
                item: convert::item(ctx.refs, t.item),
                name: Z::from(t.name.clone()),
                hue: convert::id_hue(&t.item.id_hex()).to_owned(),
                initial: convert::initial(&t.name),
                deleted: t
                    .deleted
                    .clone()
                    .unwrap_or_else(|| "Deleted by a concurrent version".into()),
                conflict: t.conflict,
            })
            .collect(),
        loaded: page.is_some(),
        expired: expiry.expired,
        page: Ctx::page_nav("trash", read.as_ref()),
    })
}

fn conflicts(ctx: &mut Ctx<'_>) -> api::PageBody {
    let c = ctx.c;
    let (_, read) = ctx
        .hooks
        .page(c, ctx.epoch, "conflicts", Lane::Main, 2, Spec::Conflicts);
    let page = read.as_ref().and_then(|r| r.page.clone());
    let rows = match page.as_deref().map(|p| &p.rows) {
        Some(Rows::Conflicts(rows)) => rows.clone(),
        _ => Vec::new(),
    };
    api::PageBody::Conflicts(api::Conflicts {
        rows: rows
            .iter()
            .map(|r| api::ConflictRow {
                record: r.record.clone(),
                name: r.name.clone().map_or_else(|| Z::new(r.kind), Z::from),
                kind: r.kind.to_owned(),
                versions: r.versions,
            })
            .collect(),
        loaded: page.is_some(),
        page: Ctx::page_nav("conflicts", read.as_ref()),
    })
}

fn compare(ctx: &mut Ctx<'_>, record: &str) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let v = match c.read(epoch, |s| views::conflict_compare(s, record)) {
        Some(Ok(v)) => v,
        other => return unreadable(other.and_then(Result::err)),
    };
    let identical = v.identical();
    let n = v.heads.len();
    let cols = match n {
        0..=2 => "cols-2",
        3 => "cols-3",
        _ => "cols-4",
    };
    let lead = if identical {
        format!(
            "“{}” has {n} versions with the same content. Keep either one.",
            v.name.as_str()
        )
    } else {
        format!(
            "“{}” was changed on more than one device. Only the differences are shown side by side; keep the version you want.",
            v.name.as_str()
        )
    };
    let cell = |refs: &mut super::super::refs::Refs, i: usize, cell: &views::Cell| match cell {
        views::Cell::Text(t) if t.is_empty() => api::Cell::Empty,
        views::Cell::Text(t) => api::Cell::Text(Z::from(t.clone())),
        views::Cell::Missing => api::Cell::Missing,
        views::Cell::Masked(field) => {
            let version = v
                .heads
                .get(i)
                .map(|h| h.version.clone())
                .unwrap_or_default();
            let key = RevealKey::Conflict(record.to_owned(), version, *field);
            let shown = c
                .revealed(epoch, &key)
                .map(|s| Z::from(views::z(&String::from_utf8_lossy(s.expose_secret()))));
            api::Cell::Masked(convert::reveal(refs, &key), shown)
        }
    };
    let diff = v
        .rows
        .iter()
        .filter(|r| !r.same)
        .map(|r| {
            (
                Z::from(r.label.clone()),
                r.cells
                    .iter()
                    .enumerate()
                    .map(|(i, x)| cell(ctx.refs, i, x))
                    .collect(),
            )
        })
        .collect();
    let same = v
        .rows
        .iter()
        .filter(|r| r.same)
        .map(|r| {
            let first = match r.cells.first() {
                Some(views::Cell::Text(t)) if t.is_empty() => api::Cell::Empty,
                Some(views::Cell::Text(t)) => api::Cell::Text(Z::from(t.clone())),
                Some(views::Cell::Masked(_)) => api::Cell::SameProtected,
                _ => api::Cell::Missing,
            };
            (Z::from(r.label.clone()), first)
        })
        .collect();
    api::PageBody::Compare(Box::new(api::Compare {
        record: record.to_owned(),
        lead,
        identical,
        needs_password: v.needs_password,
        kind: v.kind.to_owned(),
        cols: cols.to_owned(),
        heads: v
            .heads
            .iter()
            .map(|h| api::Head {
                label: h.label.to_string(),
                version: h.version.clone(),
                state: h.state.to_owned(),
                modified: h.modified.clone(),
            })
            .collect(),
        diff,
        same,
    }))
}

fn snapshots(ctx: &mut Ctx<'_>) -> api::PageBody {
    let ((rows, unreadable_count), kept) = match ctx.c.read(ctx.epoch, |s| {
        Ok((views::snapshots(s)?, s.storage()?.snapshot_bytes))
    }) {
        Some(Ok(v)) => v,
        other => return unreadable(other.and_then(Result::err)),
    };
    let typed = cfg!(target_os = "android") || crate::documents::picker_missing();
    api::PageBody::Snapshots(api::Snapshots {
        rows: rows
            .iter()
            .map(|r| api::Snapshot {
                id: r.id.clone(),
                created: r.created.clone(),
                kind: r.kind.to_owned(),
                size: views::human_size(r.size),
            })
            .collect(),
        unreadable: unreadable_count,
        kept: views::human_size(kept),
        typed: typed.then(|| {
            if cfg!(target_os = "android") {
                "Name for the restored vault".to_owned()
            } else {
                "New vault file for the restore (full path)".to_owned()
            }
        }),
        portal: cfg!(any(target_os = "linux", windows)) && !crate::documents::picker_missing(),
    })
}

/// The checks behind a protection level that are not in place.
fn protection_gaps(
    os: &qv_core::platform::ProtectionStatus,
    process_reduced: bool,
) -> Vec<&'static str> {
    use qv_core::platform::Evidence::Verified;
    [
        (os.storage == Verified, "disk encryption"),
        (os.swap == Verified, "swap"),
        (os.hibernation == Verified, "hibernation"),
        (os.lifecycle, "screen-lock detection"),
        (os.clipboard, "clipboard clearing"),
        (!process_reduced, "memory protection"),
    ]
    .into_iter()
    .filter(|(ok, _)| !ok)
    .map(|(_, name)| name)
    .collect()
}

fn guidance(ctx: &Ctx<'_>) -> api::Guidance {
    api::Guidance {
        fair: ctx.c.peek(ctx.epoch, |ws| ws.fair_warning).unwrap_or(false),
        // Cleared inputs show no stale rating.
        meter: ctx
            .c
            .peek(ctx.epoch, |ws| {
                ws.rating
                    .meter
                    .filter(|_| !ws.input(crate::workspace::WsField::NewPassword).is_empty())
            })
            .flatten()
            .map(convert::meter),
        suggestion: generated(ctx.c, ctx.epoch),
    }
}

fn settings(ctx: &mut Ctx<'_>, view: &View, pane: Pane) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let body = match pane {
        Pane::Overview => {
            let os = c.protection();
            let reduced = qv_core::harden().is_reduced();
            let level = crate::prefs::level(&os, reduced);
            let missing = protection_gaps(&os, reduced);
            let detail = if missing.is_empty() {
                "Encrypted storage, swap and hibernation, with screen-lock detection and clipboard clearing".to_owned()
            } else {
                format!("Not confirmed: {}", missing.join(", "))
            };
            api::SettingsBody::Overview(Box::new(api::Overview {
                theme: c.theme().name().to_owned(),
                idle_only: view.reduced_lifecycle,
                detail,
                level: level.label().to_owned(),
                tone: level.tone().to_owned(),
                quick: quick_line(c.quick_policy()).to_owned(),
                file: c
                    .open_vault()
                    .map(|v| (Z::from(views::z(&v.file)), Z::from(views::z(&v.place)))),
                folder: Z::from(views::z(&crate::vaults::shown_place(&c.default_folder()))),
                folder_change: cfg!(any(target_os = "linux", windows))
                    && !crate::documents::picker_missing(),
                thumbnails: c.thumbnails(),
                screenshots: c.screenshots(),
            }))
        }
        Pane::General => api::SettingsBody::General(c.settings_form(epoch).map(|f| api::General {
            name: Z::from(f.name.clone()),
            description: Z::from(f.description.clone()),
            history_depth: f.history_depth.clone(),
            trash_days: f.trash_days.clone(),
        })),
        Pane::Password => api::SettingsBody::Password(api::PasswordPane {
            quick_available: c.protection().quick_unlock,
            policy: c.quick_policy().map(convert::quick_policy),
            autofill: c.autofill_available(),
            guidance: guidance(ctx),
        }),
        Pane::Phrase => api::SettingsBody::Phrase(api::PhrasePane {
            shown: c.phrase_screen(epoch).map(|screen| {
                let words = c
                    .phrase_words(epoch)
                    .map(|v| {
                        String::from_utf8_lossy(v.expose_secret())
                            .split_whitespace()
                            .map(Z::new)
                            .collect()
                    })
                    .unwrap_or_default();
                (words, screen.confirmed, screen.positions)
            }),
        }),
        Pane::Rotation => api::SettingsBody::Rotation(guidance(ctx)),
        Pane::Verify => api::SettingsBody::Verify,
        Pane::Storage => api::SettingsBody::Storage(match c.read(epoch, |s| s.storage()) {
            Some(Ok(i)) => Ok(api::Storage {
                file: views::human_size(i.file_bytes),
                free: if i.free_bytes == 0 {
                    "None".to_owned()
                } else {
                    format!(
                        "{} can be returned to this device",
                        views::human_size(i.free_bytes)
                    )
                },
                snapshots: format!(
                    "{} kept only by snapshots",
                    views::human_size(i.snapshot_bytes)
                ),
                disk: i
                    .disk_free
                    .map_or_else(|| "Unknown".to_owned(), views::human_size),
                empty: i.free_bytes == 0,
            }),
            other => Err(other
                .and_then(Result::err)
                .map_or("Loading…", crate::controller::AppError::message)
                .to_owned()),
        }),
        Pane::About => {
            let about = c.about(epoch);
            let overview = c.read(epoch, views::overview).and_then(Result::ok);
            api::SettingsBody::About(api::About {
                overview: overview.map(|o| [o.entries, o.groups, o.trash, o.conflicts]),
                header: about.map(|a| {
                    (
                        a.vault_id.clone(),
                        a.key_generation,
                        a.format,
                        format!(
                            "Argon2id, {} MiB, {} iterations, {} lanes",
                            a.kdf.0, a.kdf.1, a.kdf.2
                        ),
                    )
                }),
                version: env!("CARGO_PKG_VERSION").to_owned(),
            })
        }
    };
    api::PageBody::Settings(Box::new(api::Settings {
        pane: convert::pane(pane),
        nested: pane != Pane::Overview,
        body,
    }))
}

fn autofill(ctx: &mut Ctx<'_>) -> api::PageBody {
    let c = ctx.c;
    let epoch = ctx.epoch;
    let Some(view) = c.autofill_view() else {
        return api::PageBody::Autofill(Box::new(api::Autofill {
            label: None,
            candidates: Vec::new(),
            loaded: true,
            page: None,
            app: None,
            query: Z::default(),
            results: Vec::new(),
            link_page: None,
        }));
    };
    let (_, read) = ctx.hooks.page(
        c,
        epoch,
        "autofill",
        Lane::Main,
        2,
        Spec::Autofill(view.requester.clone()),
    );
    let page = read.as_ref().and_then(|r| r.page.clone());
    let candidates = match page.as_deref().map(|p| &p.rows) {
        Some(Rows::Autofill(rows)) => rows
            .iter()
            .map(|cand| {
                let title = views::z(cand.title.expose());
                api::Candidate {
                    key: ctx.refs.issue(Target::Candidate(cand.key())),
                    hue: convert::id_hue(&cand.entry().id_hex()).to_owned(),
                    initial: convert::initial(&title),
                    title: Z::from(title),
                    username: Z::from(views::z(cand.username.as_ref().map_or("", |u| u.expose()))),
                    conflicted: cand.conflicted,
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    let query = c
        .peek(epoch, |ws| {
            String::from_utf8_lossy(ws.input(WsField::Query)).into_owned()
        })
        .map(Zeroizing::new)
        .unwrap_or_default();
    let (_, link_read) = ctx.hooks.page(
        c,
        epoch,
        "autofill.link",
        Lane::Overlay,
        2,
        Spec::Search(if view.app.is_some() {
            query.clone()
        } else {
            Zeroizing::new(String::new())
        }),
    );
    let results = match link_read
        .as_ref()
        .and_then(|r| r.page.as_deref())
        .map(|p| &p.rows)
    {
        Some(Rows::Search { entries, .. }) => entries
            .iter()
            .map(|e| {
                (
                    ctx.refs.issue(Target::Entry(e.handle)),
                    Z::from(e.title.clone()),
                )
            })
            .collect(),
        _ => Vec::new(),
    };
    api::PageBody::Autofill(Box::new(api::Autofill {
        label: Some(Z::from(views::z(&view.label))),
        candidates,
        loaded: page.is_some(),
        page: Ctx::page_nav("autofill", read.as_ref()),
        app: view.app.clone(),
        query: Z::from(query),
        results,
        link_page: Ctx::page_nav("autofill.link", link_read.as_ref()),
    }))
}

/// The LAN operation.
pub(super) fn lan(ctx: &mut Ctx<'_>) -> Option<api::Lan> {
    use crate::lan::{LanKind, Question};
    let c = ctx.c;
    let v = c.lan_view(ctx.epoch)?;
    let vault = c.open_vault().map(|o| {
        (
            Z::from(views::z(&o.name)),
            convert::vault_hue(&o.name).to_owned(),
        )
    });
    let title = match v.kind {
        LanKind::Window if v.code.is_some() => "Scan or type this code on the other device",
        LanKind::Window if v.admitted => "Connected to another device",
        LanKind::Window => "Connecting with another device",
        LanKind::Sync => "Syncing with another device",
        LanKind::Join => "Joining from another device",
    };
    let done = v
        .done
        .as_ref()
        .map(|d| receipt(ctx, v.kind, d, v.closes_in));
    Some(api::Lan {
        done,
        title: title.to_owned(),
        names_vault: matches!(v.kind, LanKind::Window | LanKind::Sync),
        vault,
        qr: v.qr.as_ref().map(items::qr),
        code: v
            .code
            .as_ref()
            .map(|c| Z::from(String::from_utf8_lossy(c.expose_secret()).into_owned())),
        endpoints: v.endpoints.clone(),
        seconds: v.seconds,
        admitted: v.admitted,
        sas: v.sas.clone(),
        info: v.info.clone(),
        question: v.question.clone().map(|q| match q {
            Question::Approve { sas, vault } => api::Question::Approve { sas, vault },
            Question::JoinVault { vault, sas } => api::Question::JoinVault { vault, sas },
            Question::ChooseCredential => api::Question::ChooseCredential,
            Question::RecoveryPhrase => api::Question::RecoveryPhrase,
            Question::JoinRecoveredVault { vault } => api::Question::JoinRecoveredVault { vault },
            Question::Password { offering, retry } => api::Question::Password { offering, retry },
        }),
        question_id: v.question_id,
    })
}

fn receipt(
    ctx: &mut Ctx<'_>,
    kind: crate::lan::LanKind,
    done: &crate::lan::LanDone,
    closes_in: Option<u64>,
) -> api::Receipt {
    use crate::lan::LanKind;
    let round = done.round.as_ref();
    let conflicts = round.map_or(0, |r| r.conflicts);
    let confirmed = round.is_none_or(|r| r.peer_confirmed);
    let tone = if done.error.is_some() {
        "bad"
    } else if conflicts > 0 || !confirmed {
        "warn"
    } else {
        "ok"
    };
    let plural = |n: usize, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    let title = match (round, done.error) {
        (None, Some(_)) if kind == LanKind::Join => "Joining didn't finish".to_owned(),
        (None, Some(_)) => "Sync didn't finish".to_owned(),
        (None, None) => done
            .lines
            .first()
            .cloned()
            .unwrap_or_else(|| "Done".to_owned()),
        (Some(_), Some(_)) => "Synced, with a problem".to_owned(),
        (Some(r), None) if r.conflicts > 0 => format!(
            "{} your choice",
            plural(r.conflicts, "item needs", "items need")
        ),
        (Some(r), None) if r.received && r.changes.total() > 0 => format!(
            "Received {}",
            plural(r.changes.total(), "change", "changes")
        ),
        (Some(r), None) if r.received => "Received changes".to_owned(),
        (Some(_), None) => "Up to date".to_owned(),
    };
    let sub = match (round, done.error) {
        (_, Some(e)) => e.message().to_owned(),
        (Some(r), None) if !r.peer_confirmed => {
            "The other device didn't confirm receipt. Sync again later to be sure.".to_owned()
        }
        (Some(r), None) if r.conflicts > 0 => {
            "Both devices changed the same items. Pick what to keep.".to_owned()
        }
        (Some(_), None) => "Both devices now hold the same vault.".to_owned(),
        (None, None) => done.lines.get(1).cloned().unwrap_or_default(),
    };
    let icon = match tone {
        "bad" => Icon::Warn,
        "warn" if conflicts > 0 => Icon::Conflicts,
        "warn" => Icon::Warn,
        _ => Icon::Check,
    };
    let changes = round.map(|r| r.changes.clone()).unwrap_or_default();
    let listed = changes
        .added
        .iter()
        .map(|c| ("new", c))
        .chain(changes.updated.iter().map(|c| ("changed", c)))
        .chain(changes.trashed.iter().map(|c| ("trash", c)))
        .map(|(mark, ch)| {
            (
                mark.to_owned(),
                ch.entry.map(|h| ctx.refs.issue(Target::Entry(h))),
                Z::from(ch.title.clone()),
            )
        })
        .collect();
    let ring = closes_in.map(|left| {
        let total = crate::lan::RECEIPT_SECONDS as f64;
        format!(
            "{:.1}",
            56.5 * (1.0 - (left as f64 / total).clamp(0.0, 1.0))
        )
    });
    api::Receipt {
        tone: tone.to_owned(),
        title,
        sub,
        icon,
        counts: changes.counts,
        total: changes.total(),
        listed,
        conflicts,
        ring,
    }
}
