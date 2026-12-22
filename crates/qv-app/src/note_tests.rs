// SPDX-License-Identifier: AGPL-3.0-or-later

//! Notes space flows through the real controller and core (0016 §7). One
//! vault per test: each costs a full key derivation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use crate::controller::AppError;
use crate::notes::{self, NoteRow, ReadOnly};
use crate::workspace::{Screen, WsAction, WsField};
use crate::workspace_tests::{Env, PASSWORD};
use qv_core::{
    CancelToken, EntryHandle, FieldKind, FieldValue, ItemFilter, ItemHandle, PageLimit, Text,
};

fn rows(env: &Env, query: &str) -> Vec<NoteRow> {
    env.read(|s| notes::load(s, query, &CancelToken::new()).map(|(r, _, _)| r))
}

/// Each card's title, or its text's first line without one.
fn titles(env: &Env, query: &str) -> Vec<String> {
    rows(env, query)
        .iter()
        .map(|r| {
            if r.title.is_empty() {
                r.start.lines().next().unwrap_or_default().to_owned()
            } else {
                r.title.as_str().to_owned()
            }
        })
        .collect()
}

fn stored(env: &Env, note: EntryHandle) -> (String, String) {
    let e = env.read(|s| s.entry(note));
    (
        e.title.expose().to_owned(),
        e.notes.as_ref().map_or("", Text::expose).to_owned(),
    )
}

/// The open note's entry, change count and whether it is dirty.
fn open(env: &Env) -> Option<(Option<EntryHandle>, u64, bool)> {
    env.c
        .peek(env.epoch(), |ws| {
            ws.note.as_ref().map(|n| (n.entry, n.edits, n.dirty()))
        })
        .flatten()
}

/// Saves the open note as if typing had stopped a while ago.
fn save_now(env: &Env) {
    env.c.with_ws(env.epoch(), |ws, _| {
        if let Some(n) = ws.note.as_mut() {
            n.backdate();
        }
    });
    env.c.pump();
    env.wait();
}

fn input(env: &Env, field: WsField) -> String {
    env.c
        .peek(env.epoch(), |ws| ws.text(field).unwrap().to_owned())
        .unwrap()
}

#[test]
fn notes_are_written_saved_as_typed_pinned_coloured_searched_and_deleted() {
    let env = Env::unlocked();
    env.c.navigate(env.epoch(), Screen::Notes);
    assert_eq!(env.screen(), Screen::Notes);

    // A new note stores nothing until it has something in it.
    env.act(WsAction::NoteNew);
    assert_eq!(env.screen(), Screen::Note(None));
    env.put(WsField::NoteTitle, "   ");
    env.c.navigate(env.epoch(), Screen::Notes);
    env.c.pump();
    env.wait();
    assert!(rows(&env, "").is_empty());

    // Typing is saved about a second after it stops, not before.
    env.act(WsAction::NoteNew);
    env.put(WsField::NoteTitle, "Groceries");
    env.put(WsField::NoteText, "milk\neggs");
    env.c.pump();
    env.wait();
    assert!(rows(&env, "").is_empty(), "not before a second");
    save_now(&env);
    assert_eq!(env.error(), None);
    let (entry, _, dirty) = open(&env).unwrap();
    let groceries = entry.expect("stored");
    assert!(!dirty);
    assert_eq!(env.screen(), Screen::Note(Some(groceries)));
    let row = &rows(&env, "")[0];
    assert_eq!(row.title.as_str(), "Groceries");
    assert_eq!(row.start.as_str(), "milk\neggs");
    assert!(!row.pinned);

    // Typing goes on while a save runs, and what came after is saved next.
    env.put(WsField::NoteText, "milk\neggs\nbread");
    env.c
        .with_ws(env.epoch(), |ws, _| ws.note.as_mut().unwrap().backdate());
    env.c.pump();
    env.put(WsField::NoteText, "milk\neggs\nbread\nbutter");
    assert_eq!(input(&env, WsField::NoteText), "milk\neggs\nbread\nbutter");
    env.wait();
    assert!(open(&env).unwrap().2, "the last change is not saved yet");
    save_now(&env);
    assert!(!open(&env).unwrap().2);
    assert_eq!(stored(&env, groceries).1, "milk\neggs\nbread\nbutter");
    // An unchanged value is no change.
    let edits = open(&env).unwrap().1;
    env.put(WsField::NoteText, "milk\neggs\nbread\nbutter");
    assert_eq!(open(&env).unwrap().1, edits);

    // Pin and colour are saved at once; Ctrl+S saves typing at once.
    env.act(WsAction::NoteEditPin(true));
    env.act(WsAction::NoteEditColour(Some(2)));
    env.c.pump();
    env.wait();
    let row = &rows(&env, "")[0];
    assert!(row.pinned);
    assert_eq!(row.colour, Some(2));
    let pinned = env.read(|s| s.entry(groceries));
    let field = pinned
        .fields
        .iter()
        .find(|f| f.name.expose() == notes::PINNED)
        .unwrap();
    assert!(matches!(&field.value, Some(FieldValue::Text(t)) if t.expose_secret() == "Yes"));
    env.put(WsField::NoteTitle, "Groceries list");
    env.act(WsAction::NoteSaveNow);
    env.c.pump();
    env.wait();
    assert_eq!(stored(&env, groceries).0, "Groceries list");

    // Leaving a note saves it.
    env.put(WsField::NoteText, "milk\neggs\nbread\nbutter\njam");
    env.c.navigate(env.epoch(), Screen::Notes);
    assert!(open(&env).is_none());
    env.c.pump();
    env.wait();
    assert_eq!(stored(&env, groceries).1, "milk\neggs\nbread\nbutter\njam");

    // A new note left before its first save is stored once; without a
    // title, its card shows its text.
    env.act(WsAction::NoteNew);
    env.put(WsField::NoteText, "\nCall Sam\nabout the car");
    env.c.navigate(env.epoch(), Screen::Notes);
    env.c.pump();
    env.wait();
    env.c.pump();
    env.wait();
    assert_eq!(titles(&env, ""), ["Groceries list", "Call Sam"]);
    let sam = rows(&env, "")[1].handle;
    assert_eq!(stored(&env, sam).0, "");

    // Search covers titles and text, ignoring case.
    assert_eq!(titles(&env, "CAR"), ["Call Sam"]);
    assert_eq!(titles(&env, "eggs"), ["Groceries list"]);
    assert_eq!(titles(&env, "list"), ["Groceries list"]);
    assert!(titles(&env, "nothing like it").is_empty());

    // Cards: pin, colour and unpin; the newest change comes first.
    env.act(WsAction::NotePin(sam, true));
    env.act(WsAction::NoteColour(sam, Some(8)));
    assert_eq!(env.error(), None);
    let first = &rows(&env, "")[0];
    assert_eq!(
        (first.handle, first.pinned, first.colour),
        (sam, true, Some(8))
    );
    env.act(WsAction::NotePin(sam, false));
    let unpinned = env.read(|s| s.entry(sam));
    assert!(
        unpinned
            .fields
            .iter()
            .all(|f| f.name.expose() != notes::PINNED)
    );
    // Groceries is still pinned.
    assert_eq!(titles(&env, ""), ["Groceries list", "Call Sam"]);

    // Notes stay out of the Vault.
    let vault = env.read(|s| {
        s.items_page(
            ItemFilter::default(),
            None,
            PageLimit::default(),
            &CancelToken::new(),
        )
    });
    assert!(vault.items.is_empty());
    assert_eq!(env.read(|s| s.overview()).notes, 2);

    // A note opened from a note replaces it: Back leads to the list.
    env.c.navigate(env.epoch(), Screen::Note(Some(sam)));
    env.act(WsAction::NoteNew);
    assert_eq!(env.screen(), Screen::Note(None));
    env.c.back(env.epoch());
    assert_eq!(env.screen(), Screen::Notes);

    // Delete from a card, then from the note page; both offer Undo.
    env.act(WsAction::Delete(ItemHandle::Entry(sam)));
    assert_eq!(env.screen(), Screen::Notes);
    assert_eq!(env.notice(), Some("Moved to the trash."));
    assert_eq!(titles(&env, ""), ["Groceries list"]);
    // A note in the trash does not open here.
    env.c.navigate(env.epoch(), Screen::Note(Some(sam)));
    assert_eq!(env.screen(), Screen::Notes);
    assert!(open(&env).is_none());
    assert!(env.error().is_some());
    env.c.navigate(env.epoch(), Screen::Note(Some(groceries)));
    assert_eq!(input(&env, WsField::NoteTitle), "Groceries list");
    env.put(WsField::NoteText, "never saved");
    env.act(WsAction::NoteEditDelete);
    assert_eq!(env.screen(), Screen::Notes);
    env.c.pump();
    env.wait();
    assert!(rows(&env, "").is_empty());
    assert_eq!(env.notice(), Some("Moved to the trash."));
    // A new note's Delete just discards it.
    env.act(WsAction::NoteNew);
    env.put(WsField::NoteText, "scratch");
    env.act(WsAction::NoteEditDelete);
    assert_eq!(env.screen(), Screen::Notes);
    env.c.pump();
    env.wait();
    assert!(rows(&env, "").is_empty());
}

#[test]
fn notes_from_elsewhere_keep_their_fields_follow_sync_open_read_only_and_save_on_lock() {
    let env = Env::unlocked();
    // A note written elsewhere: a protected field and an odd pin value.
    let odd = env.read(|s| {
        let mut d = s.new_entry(s.root()?, "Memo", "Odd")?;
        d.entry_mut().notes = Some(Text::new("first").unwrap());
        d.add_field("PIN", FieldKind::Secret, FieldValue::text("4321").unwrap())?;
        d.add_field(
            notes::PINNED,
            FieldKind::Text,
            FieldValue::text("maybe").unwrap(),
        )?;
        let at = d.entry().fields.len() - 2;
        d.entry_mut().fields[at].protected = true;
        s.save_entry(d)
    });
    env.c.navigate(env.epoch(), Screen::Notes);
    assert!(!rows(&env, "")[0].pinned);
    env.c.navigate(env.epoch(), Screen::Note(Some(odd)));
    assert_eq!(input(&env, WsField::NoteText), "first");
    env.put(WsField::NoteText, "second");
    save_now(&env);
    assert_eq!(env.error(), None);
    let draft = env.read(|s| s.edit_entry(odd));
    let names: Vec<&str> = draft
        .entry()
        .fields
        .iter()
        .map(|f| f.name.expose())
        .collect();
    assert_eq!(names, ["PIN", notes::PINNED]);
    assert!(draft.entry().fields[0].protected);
    assert_eq!(draft.entry().notes.as_ref().unwrap().expose(), "second");
    drop(draft);

    // A clean shown note follows a change from elsewhere.
    env.read(|s| {
        let mut d = s.edit_entry(odd)?;
        d.entry_mut().notes = Some(Text::new("from another device").unwrap());
        s.save_entry(d)
    });
    env.c.pump();
    env.wait();
    assert_eq!(input(&env, WsField::NoteText), "from another device");
    assert!(!open(&env).unwrap().2);

    // Over 32 KiB of text: read-only, never changed or saved here.
    let long = "x".repeat(notes::TEXT_MAX + 1);
    let big = env.read(|s| {
        let mut d = s.new_entry(s.root()?, notes::HINT, "Big")?;
        d.entry_mut().notes = Some(Text::new(&long).unwrap());
        s.save_entry(d)
    });
    env.c.navigate(env.epoch(), Screen::Note(Some(big)));
    let read_only = env
        .c
        .peek(env.epoch(), |ws| ws.note.as_ref().unwrap().read_only)
        .unwrap();
    assert_eq!(read_only, Some(ReadOnly::TooLong));
    env.put(WsField::NoteText, "short");
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    env.act(WsAction::NoteEditPin(true));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    env.c.navigate(env.epoch(), Screen::Notes);
    env.c.pump();
    env.wait();
    assert_eq!(stored(&env, big).1, long);

    // A refused value keeps the last good one: the note is never emptied.
    env.c.navigate(env.epoch(), Screen::Note(Some(odd)));
    env.put(WsField::NoteText, "kept");
    env.put(WsField::NoteText, &long);
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    assert_eq!(input(&env, WsField::NoteText), "kept");

    // Typing not saved yet is saved on lock.
    env.put(WsField::NoteText, "typed before the lock");
    env.c.lock();
    env.unlock(PASSWORD);
    // Handles do not outlive the lock: find the note again.
    let odd = rows(&env, "")
        .into_iter()
        .find(|r| r.title.as_str() == "Odd")
        .unwrap()
        .handle;
    assert_eq!(stored(&env, odd).1, "typed before the lock");
}

#[test]
fn formatting_is_marked_and_plain_notes_keep_their_exact_text() {
    let env = Env::unlocked();
    let format = |note: EntryHandle| {
        env.read(|s| s.edit_entry(note))
            .entry()
            .fields
            .iter()
            .filter(|f| f.name.expose() == notes::FORMAT)
            .count()
    };
    // A note from before formatting whose text looks like marks.
    let plain = "- 2 * 3\n# rm *.log\n1. C:\\dir";
    let old = env.read(|s| {
        let mut d = s.new_entry(s.root()?, notes::HINT, "Old")?;
        d.entry_mut().notes = Some(Text::new(plain).unwrap());
        s.save_entry(d)
    });
    env.c.navigate(env.epoch(), Screen::Notes);
    assert_eq!(rows(&env, "")[0].start.as_str(), plain);
    env.c.navigate(env.epoch(), Screen::Note(Some(old)));
    let shown = input(&env, WsField::NoteText);
    assert_eq!(shown, "\\- 2 \\* 3\n\\# rm \\*.log\n1\\. C:\\\\dir");
    // Saving other parts, or more plain text, leaves it plain.
    env.act(WsAction::NoteEditPin(true));
    save_now(&env);
    assert_eq!(stored(&env, old).1, plain);
    env.put(WsField::NoteText, &format!("{shown}\nmore"));
    save_now(&env);
    assert_eq!(stored(&env, old).1, format!("{plain}\nmore"));
    assert_eq!(format(old), 0);

    // Formatting marks the note; cards and search see no marks.
    let marked = "# Trip\n- [ ] pass**port**\n- [x] tickets";
    env.put(WsField::NoteText, marked);
    save_now(&env);
    assert_eq!(env.error(), None);
    assert_eq!(stored(&env, old).1, marked);
    assert_eq!(format(old), 1);
    assert_eq!(
        rows(&env, "passport")[0].start.as_str(),
        "Trip\n☐ passport\n☑ tickets"
    );
    assert!(rows(&env, "**").is_empty());
    env.c.navigate(env.epoch(), Screen::Notes);
    env.c.navigate(env.epoch(), Screen::Note(Some(old)));
    assert_eq!(input(&env, WsField::NoteText), marked);

    // Without formatting it is a plain note again.
    env.put(WsField::NoteText, "a \\* b");
    save_now(&env);
    assert_eq!(stored(&env, old).1, "a * b");
    assert_eq!(format(old), 0);
    assert!(rows(&env, "")[0].pinned);
}
