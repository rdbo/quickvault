// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Tasks space (0016 §3): the task convention over ordinary entries and
//! the Kanban's rows. A task is an entry hinted `task`; its status is the
//! first field named `Status`, its link the first field named `Item`, its due
//! date `expires_at` at 12:00 UTC. Edits change only those parts.
use crate::controller::AppError;
use qv_core::{
    CancelToken, CoreError, EntryDraft, EntryHandle, EntrySummary, FieldKind, FieldValue,
    GroupHandle, ItemFilter, PageLimit, RecordId, Session, Text, Timestamp,
};
use zeroize::Zeroizing;

/// The type hint of a task (0016 §1.1).
pub const HINT: &str = "task";
/// The status field's name (0016 §3.1).
pub const STATUS: &str = "Status";
/// The linked item field's name (0016 §3.1).
pub const ITEM: &str = "Item";
/// The most tasks the Tasks space reads (0016 §3.2).
pub const MAX_TASKS: usize = 2000;
/// The longest title the quick-add line takes, in UTF-8 bytes.
pub const TITLE_MAX: usize = crate::workspace::LINE_MAX;

const DAY_MS: i64 = 86_400_000;
const NOON_MS: i64 = 12 * 3_600_000;

/// A task's column (0016 §3.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum TaskStatus {
    /// Not started; also any missing or unknown value.
    Todo,
    /// In progress.
    Doing,
    /// Finished.
    Done,
}

impl TaskStatus {
    /// The columns, in order.
    pub const ALL: [Self; 3] = [Self::Todo, Self::Doing, Self::Done];

    /// The status a stored value means: case and surrounding spaces are
    /// ignored; anything else is To do.
    pub fn parse(value: &str) -> Self {
        let v = Zeroizing::new(value.trim().to_lowercase());
        match v.as_str() {
            "doing" => Self::Doing,
            "done" => Self::Done,
            _ => Self::Todo,
        }
    }

    /// The exact spelling the app writes.
    pub fn label(self) -> &'static str {
        match self {
            Self::Todo => "To do",
            Self::Doing => "Doing",
            Self::Done => "Done",
        }
    }
}

/// A linked Vault item as a card shows it: its title and colour only.
#[derive(Clone, PartialEq)]
pub struct LinkRow {
    /// The entry.
    pub handle: EntryHandle,
    /// Its title.
    pub title: Zeroizing<String>,
    /// Its chosen colour.
    pub colour: Option<u8>,
}

/// One card.
#[derive(Clone, PartialEq)]
pub struct TaskRow {
    /// The task.
    pub handle: EntryHandle,
    /// Its title.
    pub title: Zeroizing<String>,
    /// Its column.
    pub status: TaskStatus,
    /// Its due date, `YYYY-MM-DD`.
    pub due: Option<String>,
    /// Its linked item, when that is a live entry.
    pub link: Option<LinkRow>,
    /// Its chosen colour.
    pub colour: Option<u8>,
    /// It has conflicting versions.
    pub conflict: bool,
}

/// A day number (days since 1970-01-01) as `(year, month, day)`.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `(year, month, day)` as a day number.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn month_days(y: i64, m: i64) -> i64 {
    match m {
        4 | 6 | 9 | 11 => 30,
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        _ => 31,
    }
}

/// A due date typed as `YYYY-MM-DD` (years 1970–9999) as 12:00 UTC of that
/// day; `None` for anything else (0016 §3.1).
pub fn due_at(date: &str) -> Option<Timestamp> {
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |s: &[u8]| -> Option<i64> {
        s.iter().try_fold(0i64, |n, c| {
            c.is_ascii_digit().then(|| n * 10 + i64::from(c - b'0'))
        })
    };
    let (y, m, d) = (num(&b[..4])?, num(&b[5..7])?, num(&b[8..])?);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || d < 1 || d > month_days(y, m) {
        return None;
    }
    Some(Timestamp(days_from_civil(y, m, d) * DAY_MS + NOON_MS))
}

/// The calendar date (UTC) a due time names, `YYYY-MM-DD`.
pub fn due_date(t: Timestamp) -> String {
    let (y, m, d) = civil(t.0.div_euclid(DAY_MS));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Exactly 32 lowercase hex digits as a record ID.
pub fn parse_id(text: &str) -> Option<RecordId> {
    let b = text.as_bytes();
    if b.len() != 32 {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut out = [0u8; 16];
    for (i, [hi, lo]) in b.as_chunks::<2>().0.iter().enumerate() {
        out[i] = (digit(*hi)? << 4) | digit(*lo)?;
    }
    Some(RecordId(out))
}

fn text(s: &str) -> Result<FieldValue, CoreError> {
    FieldValue::text(s).map_err(|_| CoreError::InvalidInput)
}

/// The status a draft shows.
pub fn status_of(draft: &EntryDraft) -> TaskStatus {
    draft
        .entry()
        .fields
        .iter()
        .find(|f| f.name.expose() == STATUS)
        .map_or(TaskStatus::Todo, |f| match &f.value {
            FieldValue::Text(t) => TaskStatus::parse(t.expose_secret()),
            FieldValue::Bytes(_) => TaskStatus::Todo,
        })
}

/// The linked record a draft names, if well formed.
pub fn link_of(draft: &EntryDraft) -> Option<RecordId> {
    draft
        .entry()
        .fields
        .iter()
        .find(|f| f.name.expose() == ITEM)
        .and_then(|f| match &f.value {
            FieldValue::Text(t) => parse_id(t.expose_secret()),
            FieldValue::Bytes(_) => None,
        })
}

/// Sets the status: the first `Status` field's value, or a new text field.
pub fn set_status(draft: &mut EntryDraft, status: TaskStatus) -> Result<(), CoreError> {
    let value = text(status.label())?;
    match draft
        .entry_mut()
        .fields
        .iter_mut()
        .find(|f| f.name.expose() == STATUS)
    {
        Some(f) => f.value = value,
        None => {
            draft.add_field(STATUS, FieldKind::Text, value)?;
        }
    }
    Ok(())
}

/// Links an item (its record ID) or, with `None`, removes the first `Item`
/// field.
pub fn set_link(draft: &mut EntryDraft, id: Option<&str>) -> Result<(), CoreError> {
    let fields = &mut draft.entry_mut().fields;
    let at = fields.iter().position(|f| f.name.expose() == ITEM);
    match (id, at) {
        (Some(id), Some(i)) => fields[i].value = text(id)?,
        (Some(id), None) => {
            draft.add_field(ITEM, FieldKind::Text, text(id)?)?;
        }
        (None, Some(i)) => {
            fields.remove(i);
        }
        (None, None) => {}
    }
    Ok(())
}

/// A new task draft in `group`: To do, optionally linked.
pub fn new_task(
    s: &Session,
    group: GroupHandle,
    title: &str,
    link: Option<&str>,
) -> Result<EntryDraft, CoreError> {
    let mut draft = s.new_entry(group, HINT, title)?;
    set_status(&mut draft, TaskStatus::Todo)?;
    set_link(&mut draft, link)?;
    Ok(draft)
}

/// A task's colour label (0016 §3.5): the entry's colour token.
pub fn colour_of(draft: &EntryDraft) -> Option<u8> {
    crate::editor::colour(draft.entry().icon.as_ref().map(Text::expose))
}

/// Sets or clears the colour label; any other icon value is kept on clear.
pub fn set_colour(draft: &mut EntryDraft, colour: Option<u8>) -> Result<(), AppError> {
    let icon = crate::editor::pick_colour(draft.entry().icon.as_ref().map(Text::expose), colour)?
        .map(|t| Text::new(&t).map_err(|_| AppError::InvalidInput))
        .transpose()?;
    draft.entry_mut().icon = icon;
    Ok(())
}

/// Sets the title (trimmed; empty is refused by the caller).
pub fn set_title(draft: &mut EntryDraft, title: &str) -> Result<(), CoreError> {
    draft.entry_mut().title = Text::new(title).map_err(|_| CoreError::InvalidInput)?;
    Ok(())
}

/// A card from a list summary (no decryption beyond the view cache).
fn row(e: &EntrySummary) -> (TaskRow, Option<RecordId>) {
    let field = |name: &str| e.fields.iter().find(|f| f.name.expose() == name);
    let status = field(STATUS).map_or(TaskStatus::Todo, |f| TaskStatus::parse(f.value.expose()));
    let link = field(ITEM).and_then(|f| parse_id(f.value.expose()));
    (
        TaskRow {
            handle: e.handle,
            title: Zeroizing::new(e.title.expose().to_owned()),
            status,
            due: e.expires_at.map(due_date),
            link: None,
            colour: crate::editor::colour(e.icon.as_ref().map(Text::expose)),
            conflict: e.conflict,
        },
        link,
    )
}

/// The column order: due date (none last), then title, then ID (0016 §3.2).
pub fn order(rows: &mut [TaskRow]) {
    rows.sort_by(|a, b| {
        let key = |r: &TaskRow| (r.due.is_none(), r.due.clone());
        key(a)
            .cmp(&key(b))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.handle.id_hex().cmp(&b.handle.id_hex()))
    });
}

/// The Tasks space's cards: every task, in any group, up to
/// [`MAX_TASKS`], titles filtered by `query` (case-insensitive), linked
/// titles resolved, in column order. `true` when tasks were left out.
pub fn load(
    s: &Session,
    query: &str,
    cancel: &CancelToken,
) -> Result<(Vec<TaskRow>, bool, u64), CoreError> {
    let mut rows: Vec<(TaskRow, Option<RecordId>)> = Vec::new();
    let mut cursor = None;
    let mut revision;
    let mut more = false;
    let wanted = Zeroizing::new(query.trim().to_lowercase());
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
            if rows.len() == MAX_TASKS {
                more = true;
                break;
            }
            rows.push(row(e));
        }
        cursor = page.next;
        if more || cursor.is_none() {
            break;
        }
    }
    let ids: Vec<RecordId> = rows.iter().filter_map(|(_, l)| *l).collect();
    let linked = if ids.is_empty() {
        Vec::new()
    } else {
        s.linked_entries(&ids)?
    };
    let mut linked = linked.into_iter();
    let mut out = Vec::with_capacity(rows.len());
    for (mut r, l) in rows {
        if l.is_some()
            && let Some(Some(e)) = linked.next()
        {
            r.link = Some(LinkRow {
                handle: e.handle,
                title: Zeroizing::new(e.title.expose().to_owned()),
                colour: crate::editor::colour(e.icon.as_ref().map(Text::expose)),
            });
        }
        out.push(r);
    }
    order(&mut out);
    Ok((out, more, revision))
}

/// The open tasks linked to an entry (0016 §3.3), in column order, at most
/// `limit`; a bounded scan of at most [`MAX_TASKS`] tasks.
pub fn linked_to(
    s: &Session,
    entry: EntryHandle,
    limit: usize,
    cancel: &CancelToken,
) -> Result<Vec<TaskRow>, CoreError> {
    let id = entry.id_hex();
    let mut out = Vec::new();
    let mut cursor = None;
    let mut seen = 0usize;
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
        for e in &page.items {
            seen += 1;
            let (r, link) = row(e);
            if r.status != TaskStatus::Done
                && link.is_some_and(|l| crate::setup_hex(&l) == id)
                && out.len() < limit
            {
                out.push(r);
            }
        }
        cursor = page.next;
        if cursor.is_none() || seen >= MAX_TASKS || out.len() >= limit {
            break;
        }
    }
    order(&mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_values_are_read_leniently_and_written_exactly() {
        for (v, s) in [
            ("To do", TaskStatus::Todo),
            ("  DOING ", TaskStatus::Doing),
            ("done", TaskStatus::Done),
            ("Done\n", TaskStatus::Done),
            ("finished", TaskStatus::Todo),
            ("", TaskStatus::Todo),
            ("to-do", TaskStatus::Todo),
        ] {
            assert_eq!(TaskStatus::parse(v), s, "{v:?}");
        }
        let labels: Vec<_> = TaskStatus::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(labels, ["To do", "Doing", "Done"]);
        for s in TaskStatus::ALL {
            assert_eq!(TaskStatus::parse(s.label()), s);
        }
    }

    #[test]
    fn due_dates_are_noon_utc_and_round_trip() {
        let t = due_at("2026-12-12").unwrap();
        assert_eq!(t.0 % DAY_MS, NOON_MS);
        assert_eq!(due_date(t), "2026-12-12");
        for d in [
            "1970-01-01",
            "2000-02-29",
            "2024-02-29",
            "1999-12-31",
            "9999-12-31",
        ] {
            assert_eq!(due_date(due_at(d).unwrap()), d);
        }
        for bad in [
            "",
            "2026-1-01",
            "2026-13-01",
            "2026-00-10",
            "2026-02-30",
            "1900-02-29",
            "2023-02-29",
            "1969-12-31",
            "10000-01-01",
            "2026/12/12",
            "2026-12-1a",
            "+026-12-12",
            "２０２６-12-12",
        ] {
            assert_eq!(due_at(bad), None, "{bad:?}");
        }
        // Any time on a day shows that day; times before 1970 still format.
        assert_eq!(due_date(Timestamp(0)), "1970-01-01");
        assert_eq!(due_date(Timestamp(-1)), "1969-12-31");
    }

    #[test]
    fn ids_are_exactly_32_lowercase_hex_digits() {
        let id = "00112233445566778899aabbccddeeff";
        assert_eq!(parse_id(id).unwrap().0[15], 0xff);
        for bad in [
            "",
            "00112233445566778899AABBCCDDEEFF",
            "00112233445566778899aabbccddeef",
            "00112233445566778899aabbccddeeff0",
            "00112233445566778899aabbccddeefg",
            "0011223344556677 899aabbccddeeff",
        ] {
            assert!(parse_id(bad).is_none(), "{bad:?}");
        }
    }
}
