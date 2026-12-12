// SPDX-License-Identifier: AGPL-3.0-or-later

//! Complete-result, hostile-cursor and bounded-memory paging regressions.
use super::*;
use crate::testutil::{Env, add_entry, add_group, err};

fn hit_id(hit: &SearchHit) -> String {
    match hit {
        SearchHit::Group(g) => g.handle.id_hex(),
        SearchHit::Entry(e) => e.handle.id_hex(),
    }
}
fn limit(rows: usize) -> PageLimit {
    PageLimit::new(rows, MAX_PAGE_TEXT_BYTES).unwrap()
}
fn tiny_cache(session: &Session) {
    session
        .read(|ctx| {
            ctx.open.index = crate::index::Index::build(&ctx.open.vault, &|| false, 1)?;
            Ok(())
        })
        .unwrap();
}

#[test]
fn child_groups_are_listed_by_name_not_creation_order() {
    // 0004 §7.3 (plan 0069): new groups are appended to the stored order,
    // but every group list shows them by lowercase name.
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    let parent = add_group(&session, root, "Parent");
    for name in ["work", "Banking", "zeta", "alpha"] {
        add_group(&session, parent, name);
    }
    let names = |groups: Vec<GroupSummary>| -> Vec<String> {
        groups.iter().map(|g| g.name.expose().to_owned()).collect()
    };
    let expected = ["alpha", "Banking", "work", "zeta"];
    let page = session
        .groups_page(Some(parent), "", None, limit(32), &CancelToken::new())
        .unwrap();
    assert_eq!(names(page.items), expected);
    let page = session
        .list_page(parent, None, limit(32), &CancelToken::new())
        .unwrap();
    let listed: Vec<String> = page
        .items
        .iter()
        .filter_map(|h| match h {
            SearchHit::Group(g) => Some(g.name.expose().to_owned()),
            SearchHit::Entry(_) => None,
        })
        .collect();
    assert_eq!(listed, expected);
    let page = session
        .browse_items_page(parent, "", None, limit(32), &CancelToken::new())
        .unwrap();
    let browsed: Vec<String> = page
        .items
        .iter()
        .filter_map(|h| match h {
            SearchHit::Group(g) => Some(g.name.expose().to_owned()),
            SearchHit::Entry(_) => None,
        })
        .collect();
    assert_eq!(browsed, expected);
    assert_eq!(names(session.list(parent).unwrap().groups), expected);
}

// 0012 §1: Budget inconsistency
#[test]
fn paging_complete_order_matches_eager_reference_with_an_uncacheable_row() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    for name in ["zeta", "ALPHA", "İstanbul"] {
        add_group(&session, root, name);
    }
    for i in 0..45 {
        add_entry(&session, root, &format!("item {}", i % 8));
    }
    tiny_cache(&session);
    let expected = session.list(root).unwrap();
    let expected: Vec<_> = expected
        .groups
        .iter()
        .map(|g| g.handle.id_hex())
        .chain(expected.entries.iter().map(|e| e.handle.id_hex()))
        .collect();
    let mut cursor = None;
    let mut actual = Vec::new();
    loop {
        let page = session
            .list_page(root, cursor, limit(7), &CancelToken::new())
            .unwrap();
        assert!(page.items.len() <= 7);
        actual.extend(page.items.iter().map(hit_id));
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(actual, expected);
    let expected: Vec<_> = session.search("i").unwrap().iter().map(hit_id).collect();
    let mut cursor = None;
    let mut actual = Vec::new();
    loop {
        let page = session
            .search_page("i", cursor, limit(3), &CancelToken::new())
            .unwrap();
        actual.extend(page.items.iter().map(hit_id));
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(actual, expected);
    session
        .read(|ctx| {
            assert!(ctx.open.index.bytes() <= 1);
            assert!(ctx.open.index.cache.total_bytes() <= crate::index::MAX_VIEW_BYTES);
            Ok(())
        })
        .unwrap();
}

// 0012 §1: Ambiguous trust boundary
#[test]
fn paging_rejects_query_scope_revision_and_session_substitution() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    for title in ["first", "second", "third"] {
        add_entry(&session, root, title);
    }
    let cancel = CancelToken::new();
    let page = session.search_page("i", None, limit(1), &cancel).unwrap();
    let cursor = page.next.unwrap();
    assert_eq!(format!("{cursor:?}"), "ViewCursor(<redacted>)");
    assert_eq!(
        err(session.search_page("e", Some(cursor), limit(1), &cancel)),
        CoreError::StaleHandle
    );
    let cursor = session
        .all_items_page(None, limit(1), &cancel)
        .unwrap()
        .next
        .unwrap();
    assert_eq!(
        err(session.list_page(root, Some(cursor), limit(1), &cancel)),
        CoreError::StaleHandle
    );
    let cursor = session
        .all_items_page(None, limit(1), &cancel)
        .unwrap()
        .next
        .unwrap();
    add_entry(&session, root, "new edit");
    assert_eq!(
        err(session.all_items_page(Some(cursor), limit(1), &cancel)),
        CoreError::StaleHandle
    );
    let cursor = session
        .all_items_page(None, limit(1), &cancel)
        .unwrap()
        .next
        .unwrap();
    drop(session);
    let other = env.unlock();
    assert_eq!(
        err(other.all_items_page(Some(cursor), limit(1), &cancel)),
        CoreError::StaleHandle
    );
}

// 0012 §1: Ambiguous trust boundary
#[test]
fn paging_cancellation_and_search_exclusions_preserve_secret_boundary() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    add_entry(&session, root, "İstanbul");
    let cancel = CancelToken::new();
    for query in ["hunter2", "xyzzy", "memo text"] {
        assert!(
            session
                .search_page(query, None, limit(1), &cancel)
                .unwrap()
                .items
                .is_empty()
        );
    }
    assert_eq!(
        session
            .search_page("i\u{307}", None, limit(1), &cancel)
            .unwrap()
            .items
            .len(),
        1
    );
    cancel.cancel();
    assert_eq!(
        err(session.all_items_page(None, limit(1), &cancel)),
        CoreError::Cancelled
    );
    session.lock();
    assert_eq!(
        err(session.all_items_page(None, limit(1), &CancelToken::new())),
        CoreError::SessionLocked
    );
}

// 0012 §1: Budget inconsistency
#[test]
fn paging_text_bound_never_truncates_a_valid_row_or_loses_continuation() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    let title = "x".repeat(240 * 1024);
    let field = "v".repeat(240 * 1024);
    for i in 0..4 {
        let mut draft = session
            .new_entry(root, "login", &format!("{i}{title}"))
            .unwrap();
        for name in ["a", "b"] {
            draft
                .add_field(
                    name,
                    qv_model::FieldKind::Text,
                    qv_model::FieldValue::text(&field).unwrap(),
                )
                .unwrap();
        }
        session.save_entry(draft).unwrap();
    }
    tiny_cache(&session);
    let mut cursor = None;
    let mut count = 0;
    loop {
        let page = session
            .all_items_page(cursor, PageLimit::default(), &CancelToken::new())
            .unwrap();
        let mut bytes = 0;
        for row in &page.items {
            assert_eq!(row.title.expose().len(), title.len() + 1);
            assert_eq!(row.fields.len(), 2);
            for value in &row.fields {
                assert_eq!(value.value.expose(), field);
            }
            bytes += row.title.allocated_bytes()
                + row.type_hint.allocated_bytes()
                + row.type_key.capacity()
                + row
                    .fields
                    .iter()
                    .map(|f| f.name.allocated_bytes() + f.value.allocated_bytes())
                    .sum::<usize>();
        }
        assert!(bytes <= MAX_PAGE_TEXT_BYTES);
        assert!(page.items.len() <= 2);
        count += page.items.len();
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(count, 4);
}

// 0012 §1: Ambiguous trust boundary
#[test]
fn paging_releases_session_between_batches_and_rejects_a_concurrent_edit() {
    use std::sync::{Arc, mpsc};
    use std::time::Duration;
    let env = Env::new();
    let session = Arc::new(env.unlock());
    let root = session.root().unwrap();
    for i in 0..30 {
        add_entry(&session, root, &format!("entry {i}"));
    }
    let (arrived_tx, arrived_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel();
    let worker = {
        let session = Arc::clone(&session);
        std::thread::spawn(move || {
            crate::session::hooks::arm(crate::session::hooks::Point::PageBatch, arrived_tx, go_rx);
            session.all_items_page(None, limit(5), &CancelToken::new())
        })
    };
    arrived_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let (done_tx, done_rx) = mpsc::channel();
    let editor = {
        let session = Arc::clone(&session);
        std::thread::spawn(move || {
            add_group(&session, root, "concurrent edit");
            done_tx.send(()).unwrap();
        })
    };
    let free = done_rx.recv_timeout(Duration::from_secs(10)).is_ok();
    go_tx.send(()).unwrap();
    editor.join().unwrap();
    assert!(free, "page held the session mutex between batches");
    assert_eq!(err(worker.join().unwrap()), CoreError::StaleHandle);
}

// 0012 §1: Budget inconsistency
#[test]
fn paging_type_counts_are_complete_and_group_counts_use_structural_descendants() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    let parent = add_group(&session, root, "parent");
    let child = add_group(&session, parent, "child");
    let types: Vec<_> = ["wifi", "login", "note", "card"]
        .into_iter()
        .map(str::to_owned)
        .chain((0..11).map(|i| format!("custom{i:02}")))
        .chain([String::new()])
        .collect();
    for kind in &types {
        for group in [root, child] {
            let draft = session.new_entry(group, kind, "same title").unwrap();
            session.save_entry(draft).unwrap();
        }
    }
    tiny_cache(&session);
    let mut kinds = Vec::new();
    let mut cursor = None;
    loop {
        let page = session
            .kinds_page(cursor, limit(3), &CancelToken::new())
            .unwrap();
        assert!(page.items.len() <= 3);
        for kind in page.items {
            kinds.push((kind.kind.to_string(), kind.count));
        }
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    // Unknown and empty hints share the Other bucket (0003 §5.1).
    let expected: Vec<_> = [
        ("login", 2),
        ("note", 2),
        ("card", 2),
        ("wifi", 2),
        ("other", 24),
    ]
    .into_iter()
    .map(|(k, n)| (k.to_owned(), n))
    .collect();
    assert_eq!(kinds, expected);
    for (kind, count) in &expected {
        let page = session
            .items_page(
                ItemFilter {
                    kind: Some(kind),
                    ..ItemFilter::default()
                },
                None,
                PageLimit::default(),
                &CancelToken::new(),
            )
            .unwrap();
        assert_eq!(page.items.len(), *count, "{kind}");
        assert!(
            page.items
                .iter()
                .all(|e| type_bucket(&e.type_hint.expose().to_lowercase()) == kind)
        );
    }
    let groups = session
        .groups_page(Some(root), "", None, limit(3), &CancelToken::new())
        .unwrap();
    assert_eq!(groups.items.len(), 1);
    assert_eq!(groups.items[0].entries, types.len());
    let children = session
        .groups_page(Some(parent), "", None, limit(3), &CancelToken::new())
        .unwrap();
    assert_eq!(children.items[0].entries, types.len());
    let entries = session
        .items_page(
            ItemFilter {
                group: Some(parent),
                ..ItemFilter::default()
            },
            None,
            PageLimit::default(),
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(entries.items.len(), types.len());
    assert_eq!(session.overview().unwrap().entries, 2 * types.len());
}

#[test]
fn other_spaces_stay_out_of_vault_scopes_and_counts() {
    // 0016 §1.2: Vault lists, type and group counts and Vault search show
    // Vault-space entries only; a kind filter lists its own space; Recovered
    // and the overview cover every space.
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    let group = add_group(&session, root, "Home");
    for (hint, title) in [
        ("login", "shared word login"),
        ("Task", "shared word task"),
        ("TASK", "another task"),
        ("board", "shared word board"),
        ("folder", "shared word folder"),
        ("File", "shared word file"),
        ("Memo", "shared word memo"),
        ("custom", "shared word other"),
    ] {
        for g in [root, group] {
            let mut draft = session.new_entry(g, hint, title).unwrap();
            if hint == "Memo" {
                draft.entry_mut().notes = Some(Text::new("shared word in the text").unwrap());
            }
            session.save_entry(draft).unwrap();
        }
    }
    let cancel = CancelToken::new();
    let titles = |items: &[EntrySummary]| -> Vec<String> {
        let mut t: Vec<String> = items.iter().map(|e| e.title.expose().to_owned()).collect();
        t.sort();
        t
    };
    let items = |filter: ItemFilter<'_>| {
        session
            .items_page(filter, None, PageLimit::default(), &cancel)
            .unwrap()
            .items
    };
    let vault = ["shared word login", "shared word other"];
    let all = items(ItemFilter::default());
    assert_eq!(titles(&all), [vault[0], vault[0], vault[1], vault[1]]);
    let in_group = items(ItemFilter {
        group: Some(group),
        ..ItemFilter::default()
    });
    assert_eq!(titles(&in_group), vault);
    let other = items(ItemFilter {
        kind: Some("other"),
        ..ItemFilter::default()
    });
    assert_eq!(other.len(), 2);
    let tasks = items(ItemFilter {
        kind: Some("task"),
        ..ItemFilter::default()
    });
    assert_eq!(tasks.len(), 4);
    assert!(
        tasks
            .iter()
            .all(|e| space_of(e.type_key.as_str()) == Space::Tasks)
    );
    let boards = items(ItemFilter {
        kind: Some("board"),
        group: Some(group),
        ..ItemFilter::default()
    });
    assert_eq!(titles(&boards), ["shared word board"]);
    let files = items(ItemFilter {
        kind: Some("file"),
        ..ItemFilter::default()
    });
    assert_eq!(titles(&files), ["shared word file", "shared word file"]);
    assert!(
        files
            .iter()
            .all(|e| space_of(e.type_key.as_str()) == Space::Files)
    );
    let memos = items(ItemFilter {
        kind: Some("memo"),
        ..ItemFilter::default()
    });
    assert_eq!(memos.len(), 2);
    assert!(
        memos
            .iter()
            .all(|e| space_of(e.type_key.as_str()) == Space::Notes)
    );
    // 0016 §7.2: the notes' text is read in order, nothing else.
    let handles: Vec<crate::EntryHandle> = memos.iter().map(|e| e.handle).collect();
    let mut seen = Vec::new();
    session
        .visit_notes(&handles, |i, text| seen.push((i, text.to_owned())))
        .unwrap();
    assert_eq!(
        seen,
        [
            (0, "shared word in the text".to_owned()),
            (1, "shared word in the text".to_owned())
        ]
    );
    let mut empty = Vec::new();
    session
        .visit_notes(&[all[0].handle], |_, text| empty.push(text.to_owned()))
        .unwrap();
    assert_eq!(empty, [""]);
    assert_eq!(
        err(session.visit_notes(&vec![handles[0]; crate::MAX_NOTE_READS + 1], |_, _| {})),
        CoreError::LimitExceeded
    );
    let kinds: Vec<String> = session
        .kinds_page(None, PageLimit::default(), &cancel)
        .unwrap()
        .items
        .into_iter()
        .map(|k| format!("{}={}", k.kind.as_str(), k.count))
        .collect();
    assert_eq!(kinds, ["login=2", "other=2"]);
    let children = session
        .list_page(group, None, PageLimit::default(), &cancel)
        .unwrap();
    assert_eq!(children.items.len(), 2);
    let browse = session
        .browse_items_page(root, "", None, PageLimit::default(), &cancel)
        .unwrap();
    // The group, then the four Vault entries (both levels).
    assert_eq!(browse.items.len(), 5);
    let search = session
        .search_page("shared word", None, PageLimit::default(), &cancel)
        .unwrap();
    assert_eq!(search.items.len(), 4);
    let groups = session
        .groups_page(Some(root), "", None, PageLimit::default(), &cancel)
        .unwrap();
    assert_eq!(groups.items[0].entries, 2);
    let o = session.overview().unwrap();
    assert_eq!(
        (o.entries, o.tasks, o.boards, o.files, o.notes),
        (16, 4, 2, 4, 2)
    );
    // Links resolve by ID without a scan; unknown IDs are `None`.
    let some = all[0].handle.id_hex();
    let mut id = [0u8; 16];
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(&some[2 * i..2 * i + 2], 16).unwrap();
    }
    let linked = session
        .linked_entries(&[RecordId(id), RecordId([0xee; 16])])
        .unwrap();
    assert_eq!(linked[0].as_ref().map(|e| e.handle), Some(all[0].handle));
    assert!(linked[1].is_none());
    assert_eq!(
        err(session.linked_entries(&vec![RecordId([1; 16]); crate::MAX_LINKS + 1])),
        CoreError::InvalidInput
    );
    assert_eq!(type_bucket("task"), "task");
    assert_eq!(type_bucket("board"), "board");
    assert_eq!(type_bucket("other"), "other");
    assert_eq!(type_bucket("tasks"), "other");
    assert_eq!(space_of("task"), Space::Tasks);
    assert_eq!(space_of("board"), Space::Canvas);
    assert_eq!(space_of("folder"), Space::Files);
    assert_eq!(space_of("file"), Space::Files);
    assert_eq!(type_bucket("file"), "file");
    assert_eq!(space_of("files"), Space::Vault);
    assert_eq!(space_of("memo"), Space::Notes);
    assert_eq!(type_bucket("memo"), "memo");
    assert_eq!(space_of("note"), Space::Vault);
    assert_eq!(space_of(""), Space::Vault);
}

// 0012 §1: Budget inconsistency
#[test]
fn paging_backward_cursor_returns_adjacent_rows_without_a_history_cache() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    for i in 0..25 {
        add_entry(&session, root, &format!("row {i:02}"));
    }
    tiny_cache(&session);
    let cancel = CancelToken::new();
    let first = session.all_items_page(None, limit(7), &cancel).unwrap();
    assert!(first.previous.is_none());
    let expected: Vec<_> = first.items.iter().map(|v| v.handle.id_hex()).collect();
    let second = session
        .all_items_page(first.next.clone(), limit(7), &cancel)
        .unwrap();
    let third = session
        .all_items_page(second.next.clone(), limit(7), &cancel)
        .unwrap();
    let back_to_second = session
        .all_items_page(third.previous, limit(7), &cancel)
        .unwrap();
    assert_eq!(
        back_to_second
            .items
            .iter()
            .map(|v| v.handle.id_hex())
            .collect::<Vec<_>>(),
        second
            .items
            .iter()
            .map(|v| v.handle.id_hex())
            .collect::<Vec<_>>()
    );
    let back_to_first = session
        .all_items_page(back_to_second.previous, limit(7), &cancel)
        .unwrap();
    assert_eq!(
        back_to_first
            .items
            .iter()
            .map(|v| v.handle.id_hex())
            .collect::<Vec<_>>(),
        expected
    );
    assert!(back_to_first.previous.is_none());
    assert!(back_to_first.next.is_some());
}

// 0012 §1: Ambiguous trust boundary
#[test]
fn paging_autofill_preserves_exact_identity_order_and_rejects_requester_substitution() {
    use crate::platform::autofill::{AppIdentity, PackageName, Requester, SignerSet};
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    let app = AppIdentity {
        package: PackageName::parse("com.example.bank").unwrap(),
        signers: SignerSet::new(&[[7; 32]]).unwrap(),
    };
    for title in ["z", "A", "a", "A", "İstanbul"] {
        let e = add_entry(&session, root, title);
        session.link_app(e, &app).unwrap();
    }
    // A look-alike title carries no matching URL identity.
    add_entry(&session, root, "com.example.bank");
    let requester = Requester::App(app.clone());
    let expected = session.autofill_candidates(&requester).unwrap();
    tiny_cache(&session);
    let cancel = CancelToken::new();
    let mut cursor = None;
    let mut actual = Vec::new();
    loop {
        let page = session
            .autofill_candidates_page(&requester, cursor, limit(2), &cancel)
            .unwrap();
        assert!(page.items.len() <= 2);
        actual.extend(page.items.into_iter().map(|c| (c.key(), c.title)));
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(actual.len(), 5);
    for ((key, title), reference) in actual.iter().zip(&expected) {
        assert_eq!(*key, reference.key());
        assert_eq!(title.expose(), reference.title.expose());
    }
    let cursor = session
        .autofill_candidates_page(&requester, None, limit(1), &cancel)
        .unwrap()
        .next
        .unwrap();
    let other = Requester::App(AppIdentity {
        signers: SignerSet::new(&[[8; 32]]).unwrap(),
        ..app
    });
    assert_eq!(
        err(session.autofill_candidates_page(&other, Some(cursor), limit(1), &cancel)),
        CoreError::StaleHandle
    );
    assert!(
        session
            .autofill_candidates_page(&other, None, limit(1), &cancel)
            .unwrap()
            .items
            .is_empty()
    );
    cancel.cancel();
    assert_eq!(
        err(session.autofill_candidates_page(&requester, None, limit(1), &cancel)),
        CoreError::Cancelled
    );
}

// 0012 §1: Ambiguous trust boundary
#[test]
fn paging_paths_stream_names_and_fail_if_the_snapshot_changes() {
    let env = Env::new();
    let s = env.unlock();
    let root = s.root().unwrap();
    let a = add_group(&s, root, "A/B");
    let b = add_group(&s, a, "C\\D");
    let e = add_entry(&s, b, "Entry");
    let revision = s.view_revision().unwrap();
    let mut path = s
        .item_path(crate::ItemHandle::Entry(e), revision)
        .unwrap()
        .unwrap();
    assert_eq!(s.path_next(&mut path).unwrap().unwrap().expose(), "A/B");
    assert_eq!(s.path_next(&mut path).unwrap().unwrap().expose(), "C\\D");
    assert_eq!(s.path_next(&mut path).unwrap().unwrap().expose(), "Entry");
    assert!(s.path_next(&mut path).unwrap().is_none());
    let mut root_path = s
        .item_path(crate::ItemHandle::Group(root), revision)
        .unwrap()
        .unwrap();
    assert!(s.path_next(&mut root_path).unwrap().is_none());
    add_entry(&s, root, "later");
    assert_eq!(err(s.path_next(&mut path)), CoreError::StaleHandle);
    assert_eq!(
        err(s.item_path(crate::ItemHandle::Entry(e), revision)),
        CoreError::StaleHandle
    );
    let foreign = Env::new().unlock();
    assert_eq!(err(foreign.path_next(&mut path)), CoreError::StaleHandle);
}

fn reference(value: &str, query: &str) -> bool {
    value.to_lowercase().contains(query)
}

fn fold(value: &str, query: &str) -> bool {
    if value.is_ascii() {
        let mut buf = Vec::with_capacity(value.len());
        ascii_contains(&mut buf, value, query)
    } else {
        reference(value, query)
    }
}

#[test]
fn ascii_folding_matches_unicode_lowercase() {
    for (value, query) in [
        ("Bulk Entry", "bulk"),
        ("BULK", "ulk"),
        ("abc", ""),
        ("", "a"),
        ("\u{212A}elvin", "k"),
        ("\u{0130}stanbul", "i\u{307}"),
        ("Stra\u{1E9E}e", "stra\u{df}e"),
        ("e\u{301}t\u{c9}", "\u{e9}"),
        ("MiXeD-123_[x]", "-123_[x]"),
    ] {
        assert_eq!(
            fold(value, &query.to_lowercase()),
            reference(value, &query.to_lowercase()),
            "{value:?} / {query:?}"
        );
    }
}

proptest::proptest! {
    #[test]
    fn ascii_folding_matches_unicode_lowercase_for_any_text(
        value in "(?s).{0,40}",
        ascii in "[ -~]{0,40}",
        query in "(?s).{0,6}",
    ) {
        for value in [value.as_str(), ascii.as_str()] {
            let query = query.to_lowercase();
            proptest::prop_assert_eq!(fold(value, &query), reference(value, &query));
            // Queries taken from the value itself must also agree.
            let sub: String = value.chars().skip(1).take(3).collect::<String>().to_lowercase();
            proptest::prop_assert_eq!(fold(value, &sub), reference(value, &sub));
        }
    }
}

/// An entry whose only searchable text besides its title is `field`.
fn add_with_field(s: &Session, group: crate::GroupHandle, title: &str, field: &str) {
    let mut d = s.new_entry(group, "login", title).unwrap();
    d.add_field(
        "Username",
        qv_model::FieldKind::Text,
        qv_model::FieldValue::text(field).unwrap(),
    )
    .unwrap();
    s.save_entry(d).unwrap();
}

/// A cache where every label fits but no full view does.
fn label_only_cache(session: &Session) {
    session
        .read(|ctx| {
            ctx.open.index = crate::index::Index::build(&ctx.open.vault, &|| false, 4096)?;
            Ok(())
        })
        .unwrap();
}

fn reads() -> usize {
    crate::index::READS.with(std::cell::Cell::get)
}

fn reset_reads() {
    crate::index::READS.with(|n| n.set(0));
}

fn all_search(session: &Session, query: &str, rows: usize) -> Vec<String> {
    let mut cursor = None;
    let mut out = Vec::new();
    loop {
        let page = session
            .search_page(query, cursor, limit(rows), &CancelToken::new())
            .unwrap();
        out.extend(page.items.iter().map(hit_id));
        cursor = page.next;
        if cursor.is_none() {
            return out;
        }
    }
}

fn eager(session: &Session, query: &str) -> Vec<String> {
    session.search(query).unwrap().iter().map(hit_id).collect()
}

fn match_sets(session: &Session) -> usize {
    session
        .read(|ctx| Ok(ctx.open.index.matches.len()))
        .unwrap()
}

// 0012 §1: Budget inconsistency
#[test]
fn paging_traversal_and_search_read_each_record_once_when_fields_exceed_the_cache() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    let filler = "f".repeat(2048);
    for i in 0..40 {
        let field = if i % 3 == 0 {
            format!("{filler} needle {i}")
        } else {
            filler.clone()
        };
        add_with_field(&session, root, &format!("item {i:02}"), &field);
    }
    label_only_cache(&session);
    let entries = 40;
    // A complete traversal sorts by resident labels; only rows are read.
    reset_reads();
    let mut cursor = None;
    let mut seen = 0;
    loop {
        let page = session
            .all_items_page(cursor, limit(7), &CancelToken::new())
            .unwrap();
        seen += page.items.len();
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(seen, entries);
    assert!(reads() <= entries, "traversal read {} records", reads());
    // A field-only search matches once, then pages through its match set.
    reset_reads();
    let paged = all_search(&session, "needle", 3);
    let hits = paged.len();
    assert_eq!(hits, 14);
    assert!(
        reads() <= entries + hits,
        "search read {} records for {hits} hits",
        reads()
    );
    assert_eq!(paged, eager(&session, "needle"));
    // Refining the query scans only the previous matches.
    reset_reads();
    let first = session
        .search_page("needle 1", None, limit(3), &CancelToken::new())
        .unwrap();
    assert!(!first.items.is_empty());
    assert!(reads() <= hits + 3, "refinement read {} records", reads());
    assert_eq!(
        all_search(&session, "needle 1", 3),
        eager(&session, "needle 1")
    );
}

#[test]
fn paging_match_sets_return_the_same_pages_as_the_eager_reference() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    let words = ["abc", "abd", "bca", "cab", "ABx", "zz", "\u{212A}ab"];
    for (i, w) in words.iter().cycle().take(35).enumerate() {
        add_with_field(
            &session,
            root,
            &format!("t{} {w}", i % 5),
            words[(i * 3) % 7],
        );
    }
    for name in ["Abc group", "other"] {
        add_group(&session, root, name);
    }
    label_only_cache(&session);
    for query in ["a", "ab", "abc", "b", "ab", "kab", "z", "abc"] {
        for rows in [1, 4, 32] {
            assert_eq!(
                all_search(&session, query, rows),
                eager(&session, query),
                "{query:?} in pages of {rows}"
            );
        }
    }
    assert!(match_sets(&session) <= MAX_MATCH_SETS);
    // A cursor from before an edit is stale, and stale sets are discarded.
    let page = session
        .search_page("ab", None, limit(2), &CancelToken::new())
        .unwrap();
    add_with_field(&session, root, "t9 abz", "abz");
    assert_eq!(
        err(session.search_page("ab", page.next, limit(2), &CancelToken::new())),
        CoreError::StaleHandle
    );
    assert_eq!(all_search(&session, "abz", 2), eager(&session, "abz"));
    assert_eq!(all_search(&session, "ab", 3), eager(&session, "ab"));
    assert_eq!(match_sets(&session), 2);
    // Groups and filtered item lists share the mechanism.
    let groups = |q: &str| {
        session
            .groups_page(None, q, None, limit(32), &CancelToken::new())
            .unwrap()
            .items
            .len()
    };
    assert_eq!(groups("ab"), groups("abc"));
}

#[test]
fn paging_without_budget_for_a_match_set_still_pages_correctly() {
    let env = Env::new();
    let session = env.unlock();
    let root = session.root().unwrap();
    for i in 0..30 {
        add_with_field(&session, root, &format!("n{i:02}"), &format!("v{}", i % 4));
    }
    // Hold nearly the whole view budget: queries and sort keys still fit, a
    // 30-record match set does not.
    let held = session
        .read(|ctx| {
            ctx.open
                .index
                .cache
                .reserve(crate::index::MAX_VIEW_BYTES - 400)
                .ok_or(CoreError::LimitExceeded)
        })
        .unwrap();
    assert_eq!(all_search(&session, "v1", 2), eager(&session, "v1"));
    assert_eq!(match_sets(&session), 0);
    drop(held);
    assert_eq!(all_search(&session, "v1", 2), eager(&session, "v1"));
    assert_eq!(match_sets(&session), 1);
}
