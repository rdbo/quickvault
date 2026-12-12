// SPDX-License-Identifier: AGPL-3.0-or-later

//! Canvas space flows through the real controller and core (0016 §4). One
//! vault per test: each costs a full key derivation.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use crate::board::{Element, Kind, Op, serialize};
use crate::spaces::Space;
use crate::workspace::{Screen, WsAction, WsField};
use crate::workspace_tests::Env;

fn rect(id: u32) -> Element {
    Element {
        id,
        kind: Kind::Rect,
        stroke: 1,
        fill: 0,
        width: 2,
        geom: [10, 20, 30, 40],
        points: Vec::new(),
        size: 0,
        text: Zeroizing::new(String::new()),
        link: None,
    }
}

/// The open board's (ops, dirty, scene text, read-only).
fn open_board(env: &Env) -> Option<(u64, bool, String, Option<ReadOnly>)> {
    env.c
        .peek(env.epoch(), |ws| {
            ws.board.as_ref().map(|b| {
                (
                    b.ops,
                    b.dirty(),
                    serialize(b.editor.scene()).to_string(),
                    b.read_only,
                )
            })
        })
        .flatten()
}

/// The stored scene text of a board.
fn stored(env: &Env, entry: EntryHandle) -> String {
    env.read(|s| {
        let d = s.entry(entry)?;
        Ok(drawing_of(&d.fields)
            .unwrap()
            .map(|t| t.to_string())
            .unwrap_or_default())
    })
}

fn op(env: &Env, op: Op) {
    env.c.act(env.epoch(), WsAction::Board(op));
}

/// Lets the debounced save run now, and waits for it.
fn save_now(env: &Env) {
    env.c.with_ws(env.epoch(), |ws, _| {
        if let Some(b) = ws.board.as_mut() {
            b.backdate();
        }
    });
    env.c.pump();
    env.wait();
}

fn write_scene(env: &Env, entry: EntryHandle, text: &str) {
    env.read(|s| {
        let mut d = s.edit_entry(entry)?;
        let value = FieldValue::text(text).unwrap();
        match d
            .entry_mut()
            .fields
            .iter_mut()
            .find(|f| f.name.expose() == DRAWING)
        {
            Some(f) => f.value = value,
            None => {
                d.add_field(DRAWING, FieldKind::Multiline, value)?;
            }
        }
        s.save_entry(d)
    });
}

fn board_screen(env: &Env) -> EntryHandle {
    match env.screen() {
        Screen::Board(h) => h,
        other => panic!("not on a board: {other:?}"),
    }
}

#[test]
fn boards_are_drawn_saved_kept_safe_and_read_only_when_unreadable() {
    let env = Env::unlocked();
    env.c.switch_space(env.epoch(), Space::Canvas);
    assert_eq!(env.screen(), Screen::Boards);
    assert_eq!(crate::spaces::of(&env.screen()), Some(Space::Canvas));

    // New board: named, opened, empty.
    env.put(WsField::BoardName, "  Home network ");
    env.act(WsAction::BoardNew);
    assert_eq!(env.error(), None);
    let home = board_screen(&env);
    assert_eq!(
        open_board(&env).unwrap(),
        (0, false, "qvboard 1\n".to_owned(), None)
    );
    let detail = env.read(|s| s.entry(home));
    assert_eq!(detail.title.expose(), "Home network");
    assert_eq!(detail.type_hint.expose(), "board");
    // Boards stay out of the Vault.
    let vault = env.read(|s| {
        s.items_page(
            ItemFilter::default(),
            None,
            PageLimit::default(),
            &CancelToken::new(),
        )
    });
    assert!(vault.items.is_empty());

    // A change is kept in memory, then saved once 1.5 s have passed.
    op(&env, Op::Add(rect(1)));
    let (ops, dirty, scene, _) = open_board(&env).unwrap();
    assert_eq!((ops, dirty), (1, true));
    env.c.pump();
    env.wait();
    assert_eq!(stored(&env, home), "qvboard 1\n", "not before 1.5 s");
    save_now(&env);
    assert_eq!(stored(&env, home), scene);
    assert!(!open_board(&env).unwrap().1, "clean after the save");

    // Refused operations count, change nothing and are not saved.
    op(&env, Op::Add(rect(1)));
    op(&env, Op::Remove(vec![99]));
    let (ops, dirty, same, _) = open_board(&env).unwrap();
    assert_eq!((ops, dirty, same.as_str()), (3, false, scene.as_str()));

    // A change made while a save runs stays dirty and is saved next.
    op(&env, Op::Add(rect(2)));
    env.c
        .with_ws(env.epoch(), |ws, _| ws.board.as_mut().unwrap().backdate());
    env.c.pump();
    op(&env, Op::Add(rect(3)));
    env.wait();
    let (_, dirty, latest, _) = open_board(&env).unwrap();
    assert!(dirty, "the third rectangle is not saved yet");
    save_now(&env);
    assert_eq!(stored(&env, home), latest);

    // Undo goes back; leaving the board saves it.
    op(&env, Op::Undo);
    let (_, _, undone, _) = open_board(&env).unwrap();
    assert!(!undone.contains("r 3 "));
    env.c.navigate(env.epoch(), Screen::Boards);
    assert!(open_board(&env).is_none());
    env.c.pump();
    env.wait();
    assert_eq!(stored(&env, home), undone);

    // Reopening shows the saved scene.
    env.c.navigate(env.epoch(), Screen::Board(home));
    assert_eq!(open_board(&env).unwrap().2, undone);

    // Locking saves a dirty board first.
    op(&env, Op::Add(rect(4)));
    let (_, _, before_lock, _) = open_board(&env).unwrap();
    env.c.lock();
    env.unlock(crate::workspace_tests::PASSWORD);
    let home = env.read(|s| {
        let page = s.items_page(
            ItemFilter {
                kind: Some(HINT),
                ..ItemFilter::default()
            },
            None,
            PageLimit::default(),
            &CancelToken::new(),
        )?;
        Ok(page.items[0].handle)
    });
    assert_eq!(stored(&env, home), before_lock);

    // Changed elsewhere while dirty: ours is kept as a copy, the board reloads.
    env.c.switch_space(env.epoch(), Space::Canvas);
    env.c.navigate(env.epoch(), Screen::Board(home));
    op(&env, Op::Add(rect(5)));
    let (_, _, ours, _) = open_board(&env).unwrap();
    let theirs = "qvboard 1\ne 77 2 0 1 0 0 5 5\n";
    write_scene(&env, home, theirs);
    save_now(&env);
    assert_eq!(env.notice(), Some(COPIED));
    assert_eq!(stored(&env, home), theirs);
    let shown = open_board(&env).unwrap();
    assert_eq!((shown.1, shown.2.as_str()), (false, theirs));
    let list = env.read(|s| load_list(s, "", &CancelToken::new()));
    let copy = list
        .0
        .iter()
        .find(|r| r.title.as_str() == "Home network (this device)")
        .unwrap();
    assert_eq!(stored(&env, copy.handle), ours);

    // A clean board follows a change made elsewhere.
    let again = "qvboard 1\nd 78 3 0 1 1 1 2 2\n";
    write_scene(&env, home, again);
    env.c.pump();
    assert_eq!(open_board(&env).unwrap().2, again);

    // Unreadable scenes open read-only and are never written.
    for (text, why) in [
        ("qvboard 1\nr 1 0 0 1 0 0 1\n", ReadOnly::Malformed),
        ("qvboard 2\nanything new\n", ReadOnly::Newer),
    ] {
        let odd = env.read(|s| {
            let root = s.root()?;
            let mut d = s.new_entry(root, "Board", "Odd")?;
            d.add_field(
                DRAWING,
                FieldKind::Multiline,
                FieldValue::text(text).unwrap(),
            )?;
            s.save_entry(d)
        });
        env.c.navigate(env.epoch(), Screen::Board(odd));
        assert_eq!(open_board(&env).unwrap().3, Some(why));
        assert!(why.message().contains("read-only"));
        op(&env, Op::Clear);
        op(&env, Op::Add(rect(9)));
        assert!(
            !open_board(&env).unwrap().1,
            "read-only boards never get dirty"
        );
        env.c.navigate(env.epoch(), Screen::Boards);
        env.c.pump();
        env.wait();
        assert_eq!(stored(&env, odd), text);
    }

    // Board operations need an open board; not-board entries do not open.
    env.c.act(env.epoch(), WsAction::Board(Op::Clear));
    let mail = env.add_entry("Mail", "s3cret-canary-value");
    env.c.navigate(env.epoch(), Screen::Board(mail));
    assert!(open_board(&env).is_none());
    assert_eq!(env.error(), Some(AppError::InvalidInput));

    // Deleting the open board goes back to the list.
    env.c.navigate(env.epoch(), Screen::Board(home));
    env.act(WsAction::Delete(qv_core::ItemHandle::Entry(home)));
    assert_eq!(env.screen(), Screen::Boards);
    assert!(open_board(&env).is_none());

    // Renaming needs a name.
    let copy = copy.handle;
    env.c.navigate(env.epoch(), Screen::Board(copy));
    env.act(WsAction::BoardRename);
    assert_eq!(env.error(), Some(AppError::NameRequired));
    env.put(WsField::BoardName, "Network, mine");
    env.act(WsAction::BoardRename);
    assert_eq!(env.read(|s| s.entry(copy)).title.expose(), "Network, mine");

    // The view a board was left at opens again after a lock and an app
    // restart (0016 §4.8); the file names no board in clear.
    use crate::board_views::View;
    let views = |env: &Env| {
        env.c
            .peek(env.epoch(), |ws| ws.board_views.clone())
            .unwrap()
    };
    let v = View::new(-120, 64, 2_500).unwrap();
    env.c.act(env.epoch(), WsAction::BoardView(v));
    assert_eq!(views(&env), [(copy.id_hex(), v)]);
    env.c.pump();
    let file = std::fs::read_to_string(env.dir.join("board-views")).unwrap();
    assert_eq!(file.lines().count(), 1);
    assert!(
        !file.contains(&copy.id_hex()),
        "sealed, not stored in clear"
    );
    // A view arriving after its board was left is ignored.
    env.c.navigate(env.epoch(), Screen::Boards);
    env.c.act(
        env.epoch(),
        WsAction::BoardView(View::new(0, 0, 1_000).unwrap()),
    );
    assert_eq!(env.error(), None);
    assert_eq!(views(&env), [(copy.id_hex(), v)]);
    env.c.lock();
    env.unlock(crate::workspace_tests::PASSWORD);
    assert_eq!(views(&env), [(copy.id_hex(), v)]);
    let restarted = Env::reopen(&env);
    assert_eq!(views(&restarted), [(copy.id_hex(), v)]);
}
