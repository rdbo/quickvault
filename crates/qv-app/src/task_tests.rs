// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tasks space flows through the real controller and core (0016 §3). One
//! vault per test: each costs a full key derivation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use crate::controller::AppError;
use crate::tasks::{self, TaskRow, TaskStatus};
use crate::workspace::{Screen, WsAction, WsField};
use crate::workspace_tests::Env;
use qv_core::{CancelToken, FieldKind, FieldValue, ItemFilter, ItemHandle, PageLimit};

fn rows(env: &Env) -> Vec<TaskRow> {
    env.read(|s| tasks::load(s, "", &CancelToken::new()).map(|(r, _, _)| r))
}

fn row(env: &Env, title: &str) -> TaskRow {
    rows(env)
        .into_iter()
        .find(|r| r.title.as_str() == title)
        .unwrap_or_else(|| panic!("task {title}"))
}

#[test]
fn tasks_are_added_moved_edited_linked_filtered_and_deleted() {
    let env = Env::unlocked();
    env.c.navigate(env.epoch(), Screen::Tasks);
    assert_eq!(env.screen(), Screen::Tasks);

    // Add: an empty line adds nothing; a title adds a To do task.
    env.put(WsField::TaskNew, "   ");
    env.act(WsAction::TaskAdd);
    assert!(rows(&env).is_empty());
    env.put(WsField::TaskNew, "  Buy ink ");
    env.act(WsAction::TaskAdd);
    assert_eq!(env.error(), None);
    let ink = row(&env, "Buy ink");
    assert_eq!(ink.status, TaskStatus::Todo);
    assert_eq!(ink.due, None);

    // Move and toggle.
    env.act(WsAction::TaskMove(ink.handle, TaskStatus::Doing));
    assert_eq!(row(&env, "Buy ink").status, TaskStatus::Doing);
    env.act(WsAction::TaskToggle(ink.handle));
    assert_eq!(row(&env, "Buy ink").status, TaskStatus::Done);
    env.act(WsAction::TaskToggle(ink.handle));
    assert_eq!(row(&env, "Buy ink").status, TaskStatus::Todo);

    // Details: title, notes, due date and status, saved together.
    env.act(WsAction::TaskOpen(ink.handle));
    assert_eq!(env.screen(), Screen::TaskEdit);
    env.put(WsField::TaskTitle, "Buy printer ink");
    env.put(WsField::TaskNotes, "black and colour");
    env.put(WsField::TaskDue, "2026-12-20");
    env.act(WsAction::TaskSetStatus(TaskStatus::Doing));
    // A malformed date is refused and changes nothing.
    env.put(WsField::TaskDue, "2026-02-30");
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    env.act(WsAction::TaskSave);
    assert_eq!(env.error(), None);
    assert_eq!(env.screen(), Screen::Tasks);
    assert_eq!(env.notice(), Some("Saved."));
    let ink = row(&env, "Buy printer ink");
    assert_eq!(ink.status, TaskStatus::Doing);
    assert_eq!(ink.due.as_deref(), Some("2026-12-20"));
    let detail = env.read(|s| s.entry(ink.handle));
    assert_eq!(detail.notes.unwrap().expose(), "black and colour");

    // Tasks never show in the Vault's lists.
    let vault = env.read(|s| {
        s.items_page(
            ItemFilter::default(),
            None,
            PageLimit::default(),
            &CancelToken::new(),
        )
    });
    assert!(vault.items.is_empty());

    // A task written elsewhere keeps what the app does not show.
    let odd = env.read(|s| {
        let root = s.root()?;
        let mut d = s.new_entry(root, "TASK", "Odd one")?;
        d.add_field(
            "Extra",
            FieldKind::Url,
            FieldValue::text("example.org").unwrap(),
        )?;
        d.add_field(
            "Status",
            FieldKind::Text,
            FieldValue::text(" weird ").unwrap(),
        )?;
        d.add_field(
            "Item",
            FieldKind::Text,
            FieldValue::text("not-an-id").unwrap(),
        )?;
        d.add_field("Status", FieldKind::Text, FieldValue::text("Done").unwrap())?;
        d.entry_mut().icon = Some(qv_core::Text::new("hue:3").unwrap());
        s.save_entry(d)
    });
    let shown = row(&env, "Odd one");
    assert_eq!(
        shown.status,
        TaskStatus::Todo,
        "unknown status shows as To do"
    );
    assert!(shown.link.is_none(), "a malformed link links nothing");
    assert_eq!(shown.colour, Some(3));
    env.act(WsAction::TaskMove(odd, TaskStatus::Done));
    let after = env.read(|s| s.entry(odd));
    let fields: Vec<(String, String)> = after
        .fields
        .iter()
        .map(|f| {
            let v = match f.value.as_ref() {
                Some(FieldValue::Text(t)) => t.expose_secret().to_owned(),
                _ => String::new(),
            };
            (f.name.expose().to_owned(), v)
        })
        .collect();
    assert_eq!(
        fields,
        [
            ("Extra".to_owned(), "example.org".to_owned()),
            ("Status".to_owned(), "Done".to_owned()),
            ("Item".to_owned(), "not-an-id".to_owned()),
            ("Status".to_owned(), "Done".to_owned()),
        ]
    );
    assert_eq!(after.type_hint.expose(), "TASK");
    assert_eq!(after.icon.unwrap().expose(), "hue:3");

    // From an item: a linked task, which needs a title.
    let mail = env.add_entry("Mail", "s3cret-canary-value");
    assert_eq!(env.screen(), Screen::Entry(mail));
    env.act(WsAction::TaskForEntry(mail));
    assert_eq!(env.screen(), Screen::TaskEdit);
    env.act(WsAction::TaskSave);
    assert_eq!(env.error(), Some(AppError::NameRequired));
    env.put(WsField::TaskTitle, "Change the mail password");
    env.act(WsAction::TaskSave);
    assert_eq!(env.error(), None);
    assert_eq!(env.screen(), Screen::Entry(mail));
    assert_eq!(env.notice(), Some("Task added."));
    let linked = row(&env, "Change the mail password");
    let link = linked.link.clone().expect("linked item");
    assert_eq!((link.handle, link.title.as_str()), (mail, "Mail"));
    // The linked task never leaks the item's protected value.
    assert!(
        !format!("{:?}", linked.title.as_str()).contains("s3cret"),
        "only titles"
    );

    // The item's page lists its open tasks.
    let listed = env.read(|s| tasks::linked_to(s, mail, 20, &CancelToken::new()));
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].handle, linked.handle);

    // Unlink in the form.
    env.c.navigate(env.epoch(), Screen::Tasks);
    env.act(WsAction::TaskOpen(linked.handle));
    env.act(WsAction::TaskUnlink);
    env.act(WsAction::TaskSave);
    assert!(row(&env, "Change the mail password").link.is_none());
    assert!(
        env.read(|s| tasks::linked_to(s, mail, 20, &CancelToken::new()))
            .is_empty()
    );

    // Colour labels (0016 §3.5): a colour filter gives new tasks its
    // colour; tasks are never filed in a group.
    let root = env.read(|s| s.root());
    env.act(WsAction::TaskFilter(Some(4)));
    env.put(WsField::TaskNew, "Water the plants");
    env.act(WsAction::TaskAdd);
    let water = row(&env, "Water the plants");
    assert_eq!(water.colour, Some(4));
    assert_eq!(env.read(|s| s.entry(water.handle)).group, Some(root));
    env.act(WsAction::TaskFilter(None));
    env.act(WsAction::TaskColour(water.handle, Some(2)));
    assert_eq!(row(&env, "Water the plants").colour, Some(2));
    env.act(WsAction::TaskColour(water.handle, None));
    assert_eq!(row(&env, "Water the plants").colour, None);
    env.act(WsAction::TaskOpen(water.handle));
    env.act(WsAction::TaskSetColour(Some(7)));
    env.act(WsAction::TaskSave);
    assert_eq!(row(&env, "Water the plants").colour, Some(7));
    // A colour on a non-task is refused.
    env.act(WsAction::TaskColour(mail, Some(1)));
    assert_eq!(env.error(), Some(AppError::InvalidInput));

    // A task filed in a group (by an older version) still shows, and the
    // group, empty in the Vault, asks before its deletion trashes the task.
    let home = env.read(|s| {
        let d = s.new_group(root, "Home")?;
        s.save_group(d)
    });
    let filed = env.read(|s| {
        let d = tasks::new_task(s, home, "Fix the gate", None)?;
        s.save_entry(d)
    });
    assert!(rows(&env).iter().any(|r| r.handle == filed));
    env.c.navigate(env.epoch(), Screen::Browse(Some(home)));
    env.act(WsAction::Delete(ItemHandle::Group(home)));
    assert_eq!(
        env.c.pending(env.epoch()),
        Some(crate::workspace::ConfirmKind::DeleteRecursive)
    );
    env.act(WsAction::Answer(false));
    env.act(WsAction::Delete(ItemHandle::Entry(filed)));
    env.c.navigate(env.epoch(), Screen::Tasks);

    // Ordering: due date first, undated last, then title.
    let titles: Vec<String> = rows(&env).iter().map(|r| r.title.to_string()).collect();
    assert_eq!(
        titles,
        [
            "Buy printer ink",
            "Change the mail password",
            "Odd one",
            "Water the plants"
        ]
    );

    // Delete from the form: back to the board, with Undo.
    env.act(WsAction::TaskOpen(ink.handle));
    env.act(WsAction::TaskDelete);
    assert_eq!(env.screen(), Screen::Tasks);
    assert_eq!(env.notice(), Some("Moved to the trash."));
    assert!(rows(&env).iter().all(|r| r.handle != ink.handle));
    env.act(WsAction::Restore(ItemHandle::Entry(ink.handle)));
    // Delete from a card's menu stays on the board.
    env.c.navigate(env.epoch(), Screen::Tasks);
    env.act(WsAction::Delete(ItemHandle::Entry(odd)));
    assert_eq!(env.screen(), Screen::Tasks);

    // Forms are not reachable by navigation alone.
    env.c.navigate(env.epoch(), Screen::TaskEdit);
    assert_eq!(env.screen(), Screen::Tasks);
    // Task actions refuse entries that are not tasks.
    env.act(WsAction::TaskOpen(mail));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    assert_eq!(env.screen(), Screen::Tasks);
    env.act(WsAction::TaskToggle(mail));
    assert_eq!(env.error(), Some(AppError::InvalidInput));
    assert_eq!(env.read(|s| s.entry(mail)).type_hint.expose(), "login");

    // Spaces (0016 §2.3): the Vault's home is the list shown last; a form
    // holding input is never left by a switch.
    use crate::spaces::{self, Space};
    env.c.switch_space(env.epoch(), Space::Vault);
    assert!(env.screen().is_list(), "{:?}", env.screen());
    assert_eq!(spaces::of(&env.screen()), Some(Space::Vault));
    assert_eq!(spaces::of(&Screen::Generator), None);
    env.c.switch_space(env.epoch(), Space::Tasks);
    assert_eq!(env.screen(), Screen::Tasks);
    env.act(WsAction::TaskOpen(linked.handle));
    env.c.switch_space(env.epoch(), Space::Vault);
    assert_eq!(env.screen(), Screen::TaskEdit);
    assert!(
        env.c
            .shortcut(env.epoch(), crate::workspace::Shortcut::Escape)
    );
    assert_eq!(env.screen(), Screen::Tasks);
    // Vault shortcuts do nothing here; the page handles them.
    assert!(
        !env.c
            .shortcut(env.epoch(), crate::workspace::Shortcut::NewEntry)
    );
    assert_eq!(env.screen(), Screen::Tasks);

    // Clear done (0016 §3.3): the Done tasks shown go to the trash
    // together; the colour filter applies; one Undo brings them back.
    let done = |env: &Env| -> Vec<_> {
        rows(env)
            .into_iter()
            .filter(|r| r.status == TaskStatus::Done)
            .map(|r| r.handle)
            .collect()
    };
    for t in ["Pay rent", "Water plants", "Call plumber"] {
        env.put(WsField::TaskNew, t);
        env.act(WsAction::TaskAdd);
    }
    let rent = row(&env, "Pay rent").handle;
    let plants = row(&env, "Water plants").handle;
    let plumber = row(&env, "Call plumber").handle;
    env.act(WsAction::TaskToggle(rent));
    env.act(WsAction::TaskToggle(plants));
    env.act(WsAction::TaskColour(rent, Some(0)));
    let before = done(&env);
    assert!(before.contains(&rent) && before.contains(&plants));
    env.act(WsAction::TaskFilter(Some(0)));
    env.act(WsAction::TaskClearDone);
    assert_eq!(env.error(), None);
    let after = done(&env);
    assert!(!after.contains(&rent) && after.contains(&plants));
    env.act(WsAction::TaskFilter(None));
    env.act(WsAction::TaskClearDone);
    assert!(done(&env).is_empty());
    // Only "Water plants" was left in Done.
    assert_eq!(env.notice(), Some("Moved the done task to the trash."));
    assert_eq!(row(&env, "Call plumber").handle, plumber, "To do stays");
    let undo = env.c.peek(env.epoch(), |ws| ws.undo.clone()).flatten();
    let Some(undo @ crate::workspace::Undo::Entries(_)) = undo else {
        panic!("a batch undo");
    };
    env.act(undo.action());
    assert_eq!(done(&env).len(), after.len());
    // Nothing done: nothing happens.
    env.act(WsAction::TaskClearDone);
    env.act(WsAction::TaskClearDone);
    assert!(done(&env).is_empty());
    assert_eq!(env.error(), None);
}
