// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Notes space (0016 §7): the note convention over ordinary entries, the
//! card list and the open note, saved as the user types. A note is an entry
//! hinted `memo`: its title, its text in `notes`, its colour token, a `Pinned`
//! field and, when the text is marked (0016 §7.6), a `Format` field. Edits
//! change only those parts. The page always works on marked text; it is
//! converted here, so a note without formatting is stored as plain text.
use crate::controller::AppError;
use crate::workspace::{Screen, Workspace, WsField};
use qv_core::{
    CancelToken, CoreError, EntryDraft, EntryHandle, FieldKind, FieldValue, ItemFilter, PageLimit,
    Session, Text, Timestamp,
};
use qv_ui_api::richtext::Doc;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// The type hint of a note (0016 §1.1).
pub const HINT: &str = "memo";
/// The pin field's name (0016 §7.1).
pub const PINNED: &str = "Pinned";
/// The pin field's value, as the app writes it.
const YES: &str = "Yes";
/// The field that says the text is marked (0016 §7.1).
pub const FORMAT: &str = "Format";
/// Its value, as the app writes it.
pub const MARKED: &str = "Markdown";
/// The most notes the Notes space reads (0016 §7.2).
pub const MAX_NOTES: usize = 2000;
/// The longest marked text the note page edits, in UTF-8 bytes (0016 §7.5).
pub const TEXT_MAX: usize = 32 * 1024;
/// The longest title the note page edits, in UTF-8 bytes.
pub const TITLE_MAX: usize = crate::workspace::LINE_MAX;
/// The most text a card shows, in UTF-8 bytes (0016 §7.2).
pub const START_MAX: usize = 300;
/// A change is saved this long after the last one (0016 §7.3).
pub const SAVE_AFTER: Duration = Duration::from_secs(1);

/// Why a note opens read-only (0016 §7.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadOnly {
    /// It has conflicting versions.
    Conflict,
    /// Its title or text is over the page's limits.
    TooLong,
}

impl ReadOnly {
    /// The notice the note page shows.
    pub fn message(self) -> &'static str {
        match self {
            Self::Conflict => {
                "This note has conflicting versions from two devices. Keep one in Conflicts to edit it again."
            }
            Self::TooLong => {
                "This note is longer than 32 KB, too long to edit here, so it opens read-only."
            }
        }
    }
}

/// One card.
#[derive(Clone, PartialEq)]
pub struct NoteRow {
    /// The note.
    pub handle: EntryHandle,
    /// Its title, trimmed; may be empty.
    pub title: Zeroizing<String>,
    /// The start of its text, at most [`START_MAX`] bytes.
    pub start: Zeroizing<String>,
    /// Its chosen colour.
    pub colour: Option<u8>,
    /// Pinned.
    pub pinned: bool,
    /// Last change.
    pub modified: Timestamp,
    /// It has conflicting versions.
    pub conflict: bool,
}

/// Whether a stored `Pinned` value pins: `yes`, ignoring case and spaces.
pub fn pins(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case(YES)
}

/// Whether a stored `Format` value says the text is marked.
fn marks(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case(MARKED)
}

/// Whether the first field named `name` has a text value `is` accepts.
fn flag(draft: &EntryDraft, name: &str, is: fn(&str) -> bool) -> bool {
    draft
        .entry()
        .fields
        .iter()
        .find(|f| f.name.expose() == name)
        .is_some_and(|f| match &f.value {
            FieldValue::Text(t) => is(t.expose_secret()),
            FieldValue::Bytes(_) => false,
        })
}

/// Whether a draft is pinned.
pub fn pinned_of(draft: &EntryDraft) -> bool {
    flag(draft, PINNED, pins)
}

/// Pins (the first `Pinned` field says `Yes`, or a new one does) or unpins
/// (the first `Pinned` field goes). Nothing changes when the draft already
/// shows the wanted state.
pub fn set_pinned(draft: &mut EntryDraft, on: bool) -> Result<(), CoreError> {
    if pinned_of(draft) == on {
        return Ok(());
    }
    set_flag(draft, PINNED, YES, on)
}

/// Writes `value` to the first field named `name`, or a new one; off, that
/// field goes.
fn set_flag(draft: &mut EntryDraft, name: &str, value: &str, on: bool) -> Result<(), CoreError> {
    let fields = &mut draft.entry_mut().fields;
    let at = fields.iter().position(|f| f.name.expose() == name);
    match (on, at) {
        (true, Some(i)) => {
            fields[i].value = FieldValue::text(value).map_err(|_| CoreError::InvalidInput)?;
        }
        (true, None) => {
            let text = FieldValue::text(value).map_err(|_| CoreError::InvalidInput)?;
            draft.add_field(name, FieldKind::Text, text)?;
        }
        (false, Some(i)) => {
            fields.remove(i);
        }
        (false, None) => {}
    }
    Ok(())
}

/// `text` cut to at most `max` bytes at a character boundary.
fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A stored text as the page edits it: marked.
fn as_marked(stored: &str, marked: bool) -> Zeroizing<String> {
    if marked {
        Zeroizing::new(stored.to_owned())
    } else {
        Doc::from_plain(stored).source()
    }
}

/// The page's text as it is stored: marked only when it has formatting.
fn as_stored(text: &str) -> (Zeroizing<String>, bool) {
    let doc = Doc::parse(text);
    if doc.is_plain() {
        (doc.plain(), false)
    } else {
        (doc.source(), true)
    }
}

/// The start of a text as a card shows it (0016 §7.2).
pub fn start_of(text: &str) -> Zeroizing<String> {
    Zeroizing::new(cut(text.trim(), START_MAX).trim_end().to_owned())
}

/// What a card shows: the title (trimmed; a card without one shows its
/// text alone) and the start of the text.
pub fn shown(title: &str, text: &str) -> (Zeroizing<String>, Zeroizing<String>) {
    (Zeroizing::new(title.trim().to_owned()), start_of(text))
}

/// The list order: pinned first, then last change (newest first), then
/// title ignoring case, then record ID (0016 §7.2).
pub fn order(rows: &mut [NoteRow]) {
    rows.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.modified.0.cmp(&a.modified.0))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.handle.id_hex().cmp(&b.handle.id_hex()))
    });
}

/// The Notes space's cards: every note, in any group, up to [`MAX_NOTES`]
/// (by title order), matched by `query` in the title or text ignoring case,
/// in list order. `true` when notes were left out.
pub fn load(
    s: &Session,
    query: &str,
    cancel: &CancelToken,
) -> Result<(Vec<NoteRow>, bool, u64), CoreError> {
    let mut rows: Vec<NoteRow> = Vec::new();
    let mut titles: Vec<Zeroizing<String>> = Vec::new();
    let mut marked: Vec<bool> = Vec::new();
    let mut cursor = None;
    let mut revision;
    let mut more = false;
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
            if rows.len() == MAX_NOTES {
                more = true;
                break;
            }
            let pinned = e
                .fields
                .iter()
                .find(|f| f.name.expose() == PINNED)
                .is_some_and(|f| pins(f.value.expose()));
            marked.push(
                e.fields
                    .iter()
                    .find(|f| f.name.expose() == FORMAT)
                    .is_some_and(|f| marks(f.value.expose())),
            );
            titles.push(Zeroizing::new(e.title.expose().to_owned()));
            rows.push(NoteRow {
                handle: e.handle,
                title: Zeroizing::new(String::new()),
                start: Zeroizing::new(String::new()),
                colour: crate::editor::colour(e.icon.as_ref().map(Text::expose)),
                pinned,
                modified: e.modified_at,
                conflict: e.conflict,
            });
        }
        cursor = page.next;
        if more || cursor.is_none() {
            break;
        }
    }
    let wanted = Zeroizing::new(query.trim().to_lowercase());
    let mut keep = vec![wanted.is_empty(); rows.len()];
    let handles: Vec<EntryHandle> = rows.iter().map(|r| r.handle).collect();
    s.visit_notes(&handles, |i, text| {
        let (Some(row), Some(title)) = (rows.get_mut(i), titles.get(i)) else {
            return;
        };
        // Cards and search see the text without its marks (0016 §7.2).
        let plain = marked
            .get(i)
            .is_some_and(|m| *m)
            .then(|| Doc::parse(text).plain());
        let text = plain.as_ref().map_or(text, |p| p.as_str());
        (row.title, row.start) = shown(title, text);
        if !wanted.is_empty() {
            keep[i] = title.to_lowercase().contains(wanted.as_str())
                || Zeroizing::new(text.to_lowercase()).contains(wanted.as_str());
        }
    })?;
    let mut keep = keep.into_iter();
    rows.retain(|_| keep.next().unwrap_or(false));
    order(&mut rows);
    Ok((rows, more, revision))
}

/// What a save writes: the page's title and text, the colour and the pin.
#[derive(Clone)]
pub(crate) struct Content {
    pub(crate) title: Zeroizing<String>,
    pub(crate) text: Zeroizing<String>,
    pub(crate) colour: Option<u8>,
    pub(crate) pinned: bool,
}

impl Content {
    /// Nothing to store for a new note (0016 §7.3).
    fn is_empty(&self) -> bool {
        self.title.trim().is_empty() && self.text.trim().is_empty()
    }
}

/// The open note (0016 §7.3). Its title and text are the workspace inputs
/// [`WsField::NoteTitle`] and [`WsField::NoteText`] while it is shown.
pub(crate) struct NoteEdit {
    /// This opening, to match a save's result.
    pub(crate) id: u64,
    /// The note; `None` until a new one is first stored.
    pub(crate) entry: Option<EntryHandle>,
    /// Its colour.
    pub(crate) colour: Option<u8>,
    /// Pinned.
    pub(crate) pinned: bool,
    /// Changes since it opened.
    pub(crate) edits: u64,
    /// The change count the stored note reflects.
    pub(crate) saved: u64,
    /// The change count a running save covers.
    pub(crate) saving: Option<u64>,
    /// The last save failed: wait for the next change before retrying.
    pub(crate) failed: bool,
    /// The last change's time.
    pub(crate) last_change: Option<Instant>,
    /// Why it is read-only, if it is.
    pub(crate) read_only: Option<ReadOnly>,
    /// A read-only note's title and text, shown as they are.
    pub(crate) shown: Option<(Zeroizing<String>, Zeroizing<String>)>,
    /// The vault revision the shown text reflects.
    pub(crate) revision: u64,
}

impl NoteEdit {
    /// Whether it has unsaved changes.
    pub(crate) fn dirty(&self) -> bool {
        self.edits != self.saved
    }
    /// Counts a change made now; a save follows after [`SAVE_AFTER`].
    pub(crate) fn changed(&mut self) {
        self.edits = self.edits.wrapping_add(1);
        self.last_change = Some(Instant::now());
        self.failed = false;
    }
    /// Counts a change to save at once (a pin, a colour, Ctrl+S).
    pub(crate) fn changed_now(&mut self) {
        self.changed();
        self.backdate();
    }
    /// As if the last change were long ago: the pump saves it next.
    pub(crate) fn backdate(&mut self) {
        if let Some(t) = self.last_change.as_mut() {
            *t = t.checked_sub(SAVE_AFTER * 2).unwrap_or(*t);
        }
    }
    /// Whether the pump should save it now.
    pub(crate) fn due(&self) -> bool {
        self.dirty()
            && self.saving.is_none()
            && !self.failed
            && self.read_only.is_none()
            && self.last_change.is_some_and(|t| t.elapsed() >= SAVE_AFTER)
    }
}

/// A left note with unsaved changes, for the pump to save (0016 §7.3).
pub(crate) struct NoteClosing {
    /// The opening it came from.
    pub(crate) id: u64,
    /// The note; `None` while its first save has not landed.
    pub(crate) entry: Option<EntryHandle>,
    /// What to store.
    pub(crate) content: Content,
    /// Its save failed: tried again on lock only.
    pub(crate) failed: bool,
}

/// The most left notes waiting for their save; older ones are saved first.
pub(crate) const MAX_CLOSING: usize = 8;

/// An editable note: one version, hinted `memo`.
pub(crate) fn edit(s: &Session, note: EntryHandle) -> Result<EntryDraft, AppError> {
    if s.entry_version_count(note)? > 1 {
        return Err(AppError::Conflict);
    }
    let draft = s.edit_entry(note)?;
    if draft.entry().deleted_at.is_some() {
        return Err(AppError::Core(CoreError::NotFound));
    }
    let hint = Zeroizing::new(draft.entry().type_hint.expose().to_lowercase());
    if qv_core::space_of(&hint) != qv_core::Space::Notes {
        return Err(AppError::InvalidInput);
    }
    Ok(draft)
}

/// Writes a note's shown parts into a draft; `true` when anything changed.
fn apply(draft: &mut EntryDraft, c: &Content) -> Result<bool, AppError> {
    let title = c.title.trim();
    let (stored, marked) = as_stored(&c.text);
    let text = (!stored.is_empty()).then_some(stored.as_str());
    let same = draft.entry().title.expose() == title
        && draft.entry().notes.as_ref().map(Text::expose) == text
        && crate::tasks::colour_of(draft) == c.colour
        && pinned_of(draft) == c.pinned
        && flag(draft, FORMAT, marks) == marked;
    if same {
        return Ok(false);
    }
    draft.entry_mut().title = Text::new(title).map_err(|_| AppError::InvalidInput)?;
    draft.entry_mut().notes = text
        .map(|t| Text::new(t).map_err(|_| AppError::InvalidInput))
        .transpose()?;
    if crate::tasks::colour_of(draft) != c.colour {
        crate::tasks::set_colour(draft, c.colour)?;
    }
    set_pinned(draft, c.pinned)?;
    if flag(draft, FORMAT, marks) != marked {
        set_flag(draft, FORMAT, MARKED, marked)?;
    }
    Ok(true)
}

/// Stores a note: a new one in the root group (0016 §1.4), or the changed
/// parts of an existing one. `None` for a new note with nothing in it.
pub(crate) fn save(
    s: &Session,
    entry: Option<EntryHandle>,
    c: &Content,
) -> Result<Option<EntryHandle>, AppError> {
    match entry {
        None if c.is_empty() => Ok(None),
        None => {
            let mut draft = s.new_entry(s.root()?, HINT, "")?;
            apply(&mut draft, c)?;
            Ok(Some(s.save_entry(draft)?))
        }
        Some(h) => {
            let mut draft = edit(s, h)?;
            if apply(&mut draft, c)? {
                s.save_entry(draft)?;
            }
            Ok(Some(h))
        }
    }
}

/// A note as the page edits it: title, text, colour, pin, why it is
/// read-only, and its last change.
pub(crate) struct Loaded {
    pub(crate) title: Zeroizing<String>,
    pub(crate) text: Zeroizing<String>,
    pub(crate) colour: Option<u8>,
    pub(crate) pinned: bool,
    pub(crate) read_only: Option<ReadOnly>,
    pub(crate) revision: u64,
}

/// Reads a note for the note page.
pub(crate) fn read(s: &Session, note: EntryHandle) -> Result<Loaded, AppError> {
    let revision = s.view_revision()?;
    let conflict = s.entry_version_count(note)? > 1;
    // The shown version without protected values (0016 §7.1 keeps them).
    let e = s.entry(note)?;
    // A note in the trash is restored from the Trash, never edited here.
    if e.deleted_at.is_some() {
        return Err(AppError::Core(CoreError::NotFound));
    }
    let hint = Zeroizing::new(e.type_hint.expose().to_lowercase());
    if qv_core::space_of(&hint) != qv_core::Space::Notes {
        return Err(AppError::InvalidInput);
    }
    let title = Zeroizing::new(e.title.expose().to_owned());
    let field = |name: &str, is: fn(&str) -> bool| {
        e.fields
            .iter()
            .find(|f| f.name.expose() == name)
            .is_some_and(|f| match &f.value {
                Some(FieldValue::Text(t)) => is(t.expose_secret()),
                _ => false,
            })
    };
    let text = as_marked(
        e.notes.as_ref().map_or("", Text::expose),
        field(FORMAT, marks),
    );
    let read_only = if conflict {
        Some(ReadOnly::Conflict)
    } else if title.len() > TITLE_MAX || text.len() > TEXT_MAX || text.contains('\0') {
        Some(ReadOnly::TooLong)
    } else {
        None
    };
    let pinned = field(PINNED, pins);
    Ok(Loaded {
        title,
        text,
        colour: crate::editor::colour(e.icon.as_ref().map(Text::expose)),
        pinned,
        read_only,
        revision,
    })
}

impl Workspace {
    /// Puts a loaded note on the note page: its inputs, or, read-only, its
    /// shown text.
    pub(crate) fn show_note(&mut self, id: u64, entry: Option<EntryHandle>, loaded: Loaded) {
        let mut note = NoteEdit {
            id,
            entry,
            colour: loaded.colour,
            pinned: loaded.pinned,
            edits: 0,
            saved: 0,
            saving: None,
            failed: false,
            last_change: None,
            read_only: loaded.read_only,
            shown: None,
            revision: loaded.revision,
        };
        if note.read_only.is_some() {
            self.inputs.remove(&WsField::NoteTitle);
            self.inputs.remove(&WsField::NoteText);
            note.shown = Some((loaded.title, loaded.text));
        } else {
            for (field, value) in [
                (WsField::NoteTitle, loaded.title),
                (WsField::NoteText, loaded.text),
            ] {
                match crate::workspace::protect(value.as_bytes()) {
                    Ok(v) => {
                        self.inputs.insert(field, v);
                    }
                    Err(_) => {
                        self.inputs.remove(&field);
                    }
                }
            }
        }
        self.note = Some(note);
    }

    /// What the open note would store now.
    pub(crate) fn note_content(&self) -> Result<Content, AppError> {
        let note = self.note.as_ref().ok_or(AppError::InvalidInput)?;
        Ok(Content {
            title: Zeroizing::new(self.text(WsField::NoteTitle)?.to_owned()),
            text: Zeroizing::new(self.text(WsField::NoteText)?.to_owned()),
            colour: note.colour,
            pinned: note.pinned,
        })
    }

    /// Keeps a left note with unsaved changes for the pump to save; runs
    /// before the screen's inputs are cleared.
    pub(crate) fn close_note(&mut self) {
        let here = matches!(
            (&self.screen, &self.note),
            (Screen::Note(h), Some(n)) if *h == n.entry
        );
        if here {
            return;
        }
        let Some(note) = self.note.take() else {
            return;
        };
        if !note.dirty() || note.read_only.is_some() {
            return;
        }
        let content = Content {
            title: Zeroizing::new(
                String::from_utf8_lossy(self.input(WsField::NoteTitle)).into_owned(),
            ),
            text: Zeroizing::new(
                String::from_utf8_lossy(self.input(WsField::NoteText)).into_owned(),
            ),
            colour: note.colour,
            pinned: note.pinned,
        };
        if self.note_closing.len() == MAX_CLOSING {
            // Never reached by hand; the oldest unsaved one gives way.
            self.note_closing.remove(0);
        }
        self.note_closing.push(NoteClosing {
            id: note.id,
            entry: note.entry,
            content,
            failed: false,
        });
    }

    /// Forgets every unsaved change of a note that was moved to the trash.
    pub(crate) fn drop_note(&mut self, entry: EntryHandle) {
        if self.note.as_ref().is_some_and(|n| n.entry == Some(entry)) {
            self.note = None;
            self.inputs.remove(&WsField::NoteTitle);
            self.inputs.remove(&WsField::NoteText);
        }
        self.note_closing.retain(|n| n.entry != Some(entry));
    }
}

/// Opens the note a screen shows, when it is not open yet: a stored note
/// is read, a new one starts empty.
pub(crate) fn on_enter(ws: &mut Workspace, s: &Session) {
    let Screen::Note(entry) = ws.screen else {
        return;
    };
    if ws
        .note
        .as_ref()
        .is_some_and(|n| n.entry == entry && entry.is_some())
    {
        return;
    }
    ws.note_ids = ws.note_ids.wrapping_add(1);
    let id = ws.note_ids;
    match entry {
        Some(h) => match read(s, h) {
            Ok(loaded) => ws.show_note(id, Some(h), loaded),
            Err(e) => {
                ws.note = None;
                ws.error = Some(e);
                ws.land(Screen::Notes);
            }
        },
        None => {
            let revision = s.view_revision().unwrap_or(0);
            ws.show_note(
                id,
                None,
                Loaded {
                    title: Zeroizing::new(String::new()),
                    text: Zeroizing::new(String::new()),
                    colour: None,
                    pinned: false,
                    read_only: None,
                    revision,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_values_are_read_leniently() {
        for (v, on) in [
            ("Yes", true),
            (" yes ", true),
            ("YES\n", true),
            ("no", false),
            ("", false),
            ("y", false),
            ("true", false),
        ] {
            assert_eq!(pins(v), on, "{v:?}");
        }
    }

    #[test]
    fn cards_show_the_title_and_a_bounded_start() {
        let pair = |t: &str, x: &str| {
            let (a, b) = shown(t, x);
            (a.as_str().to_owned(), b.as_str().to_owned())
        };
        assert_eq!(
            pair("  Groceries ", "milk"),
            ("Groceries".into(), "milk".into())
        );
        assert_eq!(
            pair("", "\n\n  first line \nsecond\n"),
            (String::new(), "first line \nsecond".into())
        );
        assert_eq!(pair(" ", " \n "), (String::new(), String::new()));
        let long = "é".repeat(200);
        let start = start_of(&long);
        assert!(start.len() <= START_MAX);
        assert_eq!(start.chars().count(), START_MAX / 2);
        assert_eq!(start_of("\n  hello\nworld  \n").as_str(), "hello\nworld");
    }
}
