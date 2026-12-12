// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Canvas space (0016 §4): the board list and the open board. The
//! backend holds the open board's scene; page operations change it in
//! memory, and the controller's pump saves it as an ordinary entry version
//! 1.5 s after the last change, when the board is left and on lock. A board
//! changed elsewhere while it has unsaved changes keeps both: ours is saved
//! as a copy and the board reloads.
use crate::board::{self, Editor, Op, Parsed, SceneError};
use crate::controller::{AppError, Controller, FormEpoch, Phase};
use crate::workspace::{Screen, Workspace, WsField, on_ws};
use qv_core::{
    CancelToken, CoreError, EntryHandle, FieldKind, FieldValue, GroupHandle, ItemFilter, PageLimit,
    Session, Text,
};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// The type hint of a board (0016 §1.1).
pub const HINT: &str = "board";
/// The scene field's name (0016 §4.1).
pub const DRAWING: &str = "Drawing";
/// The most boards the board list reads.
pub const MAX_BOARDS: usize = 1000;
/// A change is saved this long after the last one (0016 §4.5).
pub const SAVE_AFTER: Duration = Duration::from_millis(1500);
/// The name of a board created without one.
pub const UNTITLED: &str = "Untitled board";

/// Why a board cannot be edited (0016 §4.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadOnly {
    /// Its scene does not follow the format.
    Malformed,
    /// A later QuickVault wrote it.
    Newer,
    /// It has conflicting versions.
    Conflict,
}

impl ReadOnly {
    /// The notice the board shows.
    pub fn message(self) -> &'static str {
        match self {
            Self::Malformed => {
                "This board's drawing could not be read completely, so it opens read-only and is never changed here."
            }
            Self::Newer => "This board was made by a newer QuickVault, so it opens read-only.",
            Self::Conflict => {
                "This board has conflicting versions from two devices. Keep one in Conflicts to edit it again."
            }
        }
    }
}

/// The open board.
pub struct BoardEdit {
    /// The board.
    pub entry: EntryHandle,
    /// Its name.
    pub title: Zeroizing<String>,
    /// Its scene and undo history.
    pub editor: Editor,
    /// Why it is read-only, if it is.
    pub read_only: Option<ReadOnly>,
    /// The `Drawing` text as last loaded or saved here: a save finding
    /// anything else knows the board changed elsewhere.
    saved: Zeroizing<String>,
    /// The first unsaved change's time, if any.
    pub(crate) dirty_since: Option<Instant>,
    /// The last change's time.
    last_change: Option<Instant>,
    /// Operations received since the board opened, refused ones included:
    /// the page shows its own change until the frame counts it.
    pub ops: u64,
    /// The operation count a running save covers.
    saving: Option<u64>,
    /// The last save failed: wait for the next change before retrying.
    failed: bool,
    /// The vault revision the scene reflects.
    revision: u64,
}

impl BoardEdit {
    /// Tests: as if the last change were long ago.
    #[cfg(test)]
    pub(crate) fn backdate(&mut self) {
        if let Some(t) = self.last_change.as_mut() {
            *t = t.checked_sub(SAVE_AFTER * 2).unwrap_or(*t);
        }
    }
    /// Whether it has unsaved changes.
    pub fn dirty(&self) -> bool {
        self.dirty_since.is_some()
    }
    /// Whether a save is running.
    pub fn saving(&self) -> bool {
        self.saving.is_some()
    }
}

/// One board in the list.
#[derive(Clone, PartialEq)]
pub struct BoardRow {
    /// The board.
    pub handle: EntryHandle,
    /// Its name.
    pub title: Zeroizing<String>,
    /// Last change (ms since the epoch).
    pub modified: i64,
    /// Its chosen colour.
    pub colour: Option<u8>,
    /// It has conflicting versions.
    pub conflict: bool,
}

fn is_board(type_hint: &str) -> bool {
    qv_core::space_of(&Zeroizing::new(type_hint.to_lowercase())) == qv_core::Space::Canvas
}

/// The board list: every board up to [`MAX_BOARDS`], names filtered by
/// `query`, by name. `true` when some were left out.
pub fn load_list(
    s: &Session,
    query: &str,
    cancel: &CancelToken,
) -> Result<(Vec<BoardRow>, bool, u64), CoreError> {
    let wanted = Zeroizing::new(query.trim().to_lowercase());
    let mut rows = Vec::new();
    let mut cursor = None;
    let mut more = false;
    let mut revision;
    loop {
        let page = s.items_page(
            ItemFilter {
                kind: Some(HINT),
                ..ItemFilter::default()
            },
            cursor,
            PageLimit::default(),
            cancel,
        )?;
        revision = page.revision;
        for e in &page.items {
            if !wanted.is_empty() && !e.title.expose().to_lowercase().contains(wanted.as_str()) {
                continue;
            }
            if rows.len() == MAX_BOARDS {
                more = true;
                break;
            }
            rows.push(BoardRow {
                handle: e.handle,
                title: Zeroizing::new(e.title.expose().to_owned()),
                modified: e.modified_at.0,
                colour: crate::editor::colour(e.icon.as_ref().map(Text::expose)),
                conflict: e.conflict,
            });
        }
        cursor = page.next;
        if more || cursor.is_none() {
            break;
        }
    }
    Ok((rows, more, revision))
}

/// The first `Drawing` field's text: `Ok(None)` without one, `Err` when it
/// is not readable text (bytes, or protected elsewhere).
fn drawing_of(fields: &[qv_core::FieldDetail]) -> Result<Option<Zeroizing<String>>, ()> {
    match fields.iter().find(|f| f.name.expose() == DRAWING) {
        None => Ok(None),
        Some(f) => match &f.value {
            Some(FieldValue::Text(t)) => Ok(Some(Zeroizing::new(t.expose_secret().to_owned()))),
            _ => Err(()),
        },
    }
}

/// Opens a board: its scene, or read-only (0016 §4.3).
pub fn open(s: &Session, entry: EntryHandle) -> Result<BoardEdit, AppError> {
    let detail = s.entry(entry)?;
    if !is_board(detail.type_hint.expose()) {
        return Err(AppError::InvalidInput);
    }
    let conflict = s.entry_version_count(entry)? > 1;
    let (scene, read_only, saved) = match drawing_of(&detail.fields) {
        Err(()) => (
            board::Scene::default(),
            Some(ReadOnly::Malformed),
            Zeroizing::new(String::new()),
        ),
        Ok(text) => {
            let text = text.unwrap_or_default();
            match board::parse(&text) {
                Parsed::Ok(scene) => (scene, None, text),
                Parsed::ReadOnly { partial, newer } => (
                    partial,
                    Some(if newer {
                        ReadOnly::Newer
                    } else {
                        ReadOnly::Malformed
                    }),
                    text,
                ),
            }
        }
    };
    Ok(BoardEdit {
        entry,
        title: Zeroizing::new(detail.title.expose().to_owned()),
        editor: Editor::new(scene),
        read_only: if conflict {
            Some(ReadOnly::Conflict)
        } else {
            read_only
        },
        saved,
        dirty_since: None,
        last_change: None,
        ops: 0,
        saving: None,
        failed: false,
        revision: s.view_revision()?,
    })
}

/// A new board in `group`, with an empty scene.
pub fn create(s: &Session, group: GroupHandle, name: &str) -> Result<EntryHandle, AppError> {
    let mut draft = s.new_entry(group, HINT, name)?;
    draft.add_field(
        DRAWING,
        FieldKind::Multiline,
        FieldValue::text(&board::serialize(&board::Scene::default()))
            .map_err(|_| AppError::InvalidInput)?,
    )?;
    Ok(s.save_entry(draft)?)
}

/// What a save found.
enum Saved {
    /// Written; the vault revision after it.
    Written(u64),
    /// The board changed elsewhere (or is conflicted): ours went into a
    /// copy and the board was reopened.
    Copied(Box<BoardEdit>),
}

/// Saves `text` over the board when its stored scene is still `expected`;
/// otherwise saves it as a copy beside it and reopens the board.
fn save(
    s: &Session,
    entry: EntryHandle,
    title: &str,
    text: &str,
    expected: &str,
) -> Result<Saved, AppError> {
    let conflicted = s.entry_version_count(entry)? > 1;
    let current = drawing_of(&s.entry(entry)?.fields)
        .map(Option::unwrap_or_default)
        .ok();
    if conflicted || current.as_deref().map(String::as_str) != Some(expected) {
        let group = match s.entry(entry)?.group {
            Some(g) => g,
            None => s.root()?,
        };
        let name = Zeroizing::new(format!("{title} (this device)"));
        let mut draft = s.new_entry(group, HINT, &name)?;
        draft.add_field(
            DRAWING,
            FieldKind::Multiline,
            FieldValue::text(text).map_err(|_| AppError::InvalidInput)?,
        )?;
        s.save_entry(draft)?;
        return Ok(Saved::Copied(Box::new(open(s, entry)?)));
    }
    let mut draft = s.edit_entry(entry)?;
    let value = FieldValue::text(text).map_err(|_| AppError::InvalidInput)?;
    match draft
        .entry_mut()
        .fields
        .iter_mut()
        .find(|f| f.name.expose() == DRAWING)
    {
        Some(f) => f.value = value,
        None => {
            draft.add_field(DRAWING, FieldKind::Multiline, value)?;
        }
    }
    s.save_entry(draft)?;
    Ok(Saved::Written(s.view_revision()?))
}

/// The fixed text of a refused operation.
fn refusal(e: SceneError) -> Option<&'static str> {
    match e {
        SceneError::TooLarge => Some("That change would make the board too large to save."),
        // A stale page (the element went meanwhile) or an empty history:
        // nothing to say; the next frame shows the board as it is.
        SceneError::Invalid | SceneError::Missing | SceneError::Duplicate | SceneError::Nothing => {
            None
        }
    }
}

impl Workspace {
    /// Keeps a dirty board for the pump to save when it leaves the screen.
    pub(crate) fn close_board(&mut self) {
        let here = matches!(
            (&self.screen, &self.board),
            (Screen::Board(h), Some(b)) if *h == b.entry
        );
        if !here
            && let Some(b) = self.board.take()
            && b.dirty()
            && b.read_only.is_none()
        {
            self.board_closing = Some(b);
        }
    }
}

/// Opens the board a screen shows, when it is not open yet.
pub(crate) fn on_enter(ws: &mut Workspace, s: &Session) {
    if let Screen::Board(h) = ws.screen
        && ws.board.as_ref().is_none_or(|b| b.entry != h)
    {
        match open(s, h) {
            Ok(b) => ws.board = Some(b),
            Err(e) => ws.error = Some(e),
        }
    }
}

impl Controller {
    /// Applies a page operation to the open board, without the worker:
    /// drawing goes on while a save runs (0016 §4.4).
    pub(crate) fn board_op(&self, epoch: FormEpoch, op: Op) -> Result<(), AppError> {
        self.with_ws(epoch, |ws, _| -> Result<(), AppError> {
            let b = ws.board.as_mut().ok_or(AppError::InvalidInput)?;
            if !matches!(ws.screen, Screen::Board(h) if h == b.entry) {
                return Err(AppError::InvalidInput);
            }
            b.ops = b.ops.wrapping_add(1);
            if b.read_only.is_some() {
                return Ok(());
            }
            match b.editor.apply(op) {
                Ok(()) => {
                    let now = Instant::now();
                    b.dirty_since.get_or_insert(now);
                    b.last_change = Some(now);
                    b.failed = false;
                }
                Err(e) => {
                    if let Some(text) = refusal(e) {
                        ws.notice = Some(text);
                    }
                }
            }
            Ok(())
        })
        .ok_or(AppError::InvalidInput)?
    }

    /// Remembers the open board's view (0016 §4.8), without the worker; the
    /// pump writes the file. A view arriving after its board was left is
    /// ignored (the page reports a view once it stays still).
    pub(crate) fn board_view(
        &self,
        epoch: FormEpoch,
        view: crate::board_views::View,
    ) -> Result<(), AppError> {
        self.with_ws(epoch, |ws, _| {
            let Some(b) = ws.board.as_ref() else {
                return;
            };
            if !matches!(ws.screen, Screen::Board(h) if h == b.entry) {
                return;
            }
            let id = b.entry.id_hex();
            if ws.board_views.first() == Some(&(id.clone(), view)) {
                return;
            }
            ws.board_views.retain(|(b, _)| *b != id);
            ws.board_views.insert(0, (id, view));
            ws.board_views.truncate(crate::board_views::MAX_PER_VAULT);
            ws.board_views_dirty = true;
        })
        .ok_or(AppError::InvalidInput)
    }

    /// The pump's board work (every 200 ms, never while an operation runs):
    /// save a left board, save the open one 1.5 s after its last change, or
    /// reload a clean open board the vault changed under.
    pub(crate) fn pump_board(&self) {
        enum Job {
            Save {
                entry: EntryHandle,
                title: Zeroizing<String>,
                text: Zeroizing<String>,
                expected: Zeroizing<String>,
                ops: Option<u64>,
                /// A left board, handed back should its save fail.
                closing: Option<Box<BoardEdit>>,
            },
            Reload(EntryHandle, u64, u64),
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
            let job = if let Some(b) = ws.board_closing.take_if(|b| !b.failed) {
                Some(Job::Save {
                    entry: b.entry,
                    title: b.title.clone(),
                    text: board::serialize(b.editor.scene()),
                    expected: b.saved.clone(),
                    ops: None,
                    closing: Some(Box::new(b)),
                })
            } else if let Some(b) = ws.board.as_mut() {
                let due = b.last_change.is_some_and(|t| t.elapsed() >= SAVE_AFTER);
                if b.dirty() && due && !b.saving() && !b.failed && b.read_only.is_none() {
                    b.saving = Some(b.ops);
                    Some(Job::Save {
                        entry: b.entry,
                        title: b.title.clone(),
                        text: board::serialize(b.editor.scene()),
                        expected: b.saved.clone(),
                        ops: Some(b.ops),
                        closing: None,
                    })
                } else if !b.dirty() && !b.saving() {
                    Some(Job::Reload(b.entry, b.revision, b.ops))
                } else {
                    None
                }
            } else {
                None
            };
            (epoch, job)
        };
        match job {
            None => {}
            Some(Job::Reload(entry, revision, ops)) => {
                let Some(Ok(now)) = self.read(epoch, Session::view_revision) else {
                    return;
                };
                if now == revision {
                    return;
                }
                let reopened = self.read(epoch, |s| {
                    open(s, entry).map_err(|e| match e {
                        AppError::Core(c) => c,
                        _ => CoreError::InvalidInput,
                    })
                });
                self.with_ws(epoch, move |ws, _| {
                    let still = ws
                        .board
                        .as_ref()
                        .is_some_and(|b| b.entry == entry && !b.dirty() && b.ops == ops);
                    match reopened {
                        Some(Ok(mut fresh)) if still => {
                            // The page keeps counting from where it was.
                            fresh.ops = ops;
                            ws.board = Some(fresh);
                        }
                        Some(Err(_)) if still => {
                            // Gone (trashed or purged elsewhere): back to the list.
                            ws.board = None;
                            if ws.screen == Screen::Board(entry) {
                                ws.screen = Screen::Boards;
                            }
                        }
                        _ => {
                            if let Some(b) = ws.board.as_mut().filter(|b| b.entry == entry) {
                                b.revision = now;
                            }
                        }
                    }
                });
            }
            Some(Job::Save {
                entry,
                title,
                text,
                expected,
                ops,
                closing,
            }) => {
                let back = std::sync::Arc::new(std::sync::Mutex::new(closing));
                let mine = back.clone();
                let started = self.run_op(epoch, None, move |s, _, _| {
                    let result = save(s, entry, &title, &text, &expected);
                    let closing = mine.lock().ok().and_then(|mut c| c.take());
                    Ok(on_ws(move |ws| {
                        apply_save(ws, entry, ops, text, result, closing)
                    }))
                });
                if started.is_err() {
                    // Not started (an operation won the race): try again later.
                    let closing = back.lock().ok().and_then(|mut c| c.take());
                    self.with_ws(epoch, |ws, _| {
                        if let Some(b) = closing {
                            ws.board_closing = Some(*b);
                        }
                        if let Some(b) = ws.board.as_mut().filter(|b| b.entry == entry) {
                            b.saving = None;
                        }
                    });
                }
            }
        }
    }

    /// On lock: a board with unsaved changes is saved first when no other
    /// operation runs (0016 §4.5). Errors are dropped: the vault is locking.
    pub(crate) fn flush_board(&self) {
        let (session, b) = {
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
            let b = ws.board_closing.take().or_else(|| {
                ws.board
                    .take_if(|b| b.dirty() && b.read_only.is_none() && !b.saving())
            });
            match b {
                Some(b) => (session, b),
                None => return,
            }
        };
        let text = board::serialize(b.editor.scene());
        let _ = save(&session, b.entry, &b.title, &text, &b.saved);
    }
}

/// A finished save's effect on the open board.
fn apply_save(
    ws: &mut Workspace,
    entry: EntryHandle,
    ops: Option<u64>,
    text: Zeroizing<String>,
    result: Result<Saved, AppError>,
    closing: Option<Box<BoardEdit>>,
) {
    let open = ws.board.as_mut().filter(|b| b.entry == entry);
    match result {
        Ok(Saved::Written(revision)) => {
            if let Some(b) = open {
                b.saving = None;
                b.revision = revision;
                if ops.is_some() {
                    b.saved = text;
                    if ops == Some(b.ops) {
                        b.dirty_since = None;
                    }
                }
            }
        }
        Ok(Saved::Copied(fresh)) => {
            if let Some(b) = open {
                let ops = b.ops;
                *b = *fresh;
                b.ops = ops;
            }
            ws.notice = Some(COPIED);
        }
        Err(e) => {
            if let Some(b) = open {
                b.saving = None;
                b.failed = true;
            }
            // A left board is kept, to be saved again on lock.
            if let Some(mut b) = closing
                && ws.board_closing.is_none()
            {
                b.failed = true;
                ws.board_closing = Some(*b);
            }
            ws.error = Some(e);
        }
    }
}

/// The notice after keeping both versions of a board changed elsewhere.
pub(crate) const COPIED: &str = "This board changed on another device, so your changes were saved as a copy named “(this device)” beside it.";

/// The name a new board gets: the typed one, trimmed, else [`UNTITLED`].
pub(crate) fn new_name(ws: &Workspace) -> Result<Zeroizing<String>, AppError> {
    let typed = ws.text(WsField::BoardName)?.trim();
    Ok(Zeroizing::new(if typed.is_empty() {
        UNTITLED.to_owned()
    } else {
        typed.to_owned()
    }))
}

#[cfg(test)]
#[path = "boards_tests.rs"]
mod boards_tests;
