// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Tasks space (0016 §3): the task convention over ordinary entries and
//! the Kanban's rows. A task is an entry hinted `task`; its status is the
//! first field named `Status`, its link the first field named `Item`, its due
//! date `expires_at` at 12:00 UTC, its times the first fields named `Since`
//! and `Started` (§3.4). Edits change only those parts.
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
/// When the task entered its column (0016 §3.1, §3.4).
pub const SINCE: &str = "Since";
/// When the task first entered Doing (0016 §3.1, §3.4).
pub const STARTED: &str = "Started";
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
    /// When it entered its column, when known (0016 §3.4).
    pub since: Option<Timestamp>,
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

/// A time as a task stores it (0016 §3.1): `YYYY-MM-DDTHH:MM:SSZ`, UTC,
/// whole seconds (milliseconds are dropped).
pub fn stamp_text(t: Timestamp) -> String {
    let (y, m, d) = civil(t.0.div_euclid(DAY_MS));
    let secs = t.0.rem_euclid(DAY_MS) / 1000;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// A stored task time in exactly [`stamp_text`]'s form (years 1970–9999);
/// `None` for anything else.
pub fn parse_stamp(text: &str) -> Option<Timestamp> {
    let b = text.as_bytes();
    if b.len() != 20 || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' {
        return None;
    }
    let day = due_at(text.get(..10)?)?.0 - NOON_MS;
    let num = |s: &[u8]| -> Option<i64> {
        s.iter().try_fold(0i64, |n, c| {
            c.is_ascii_digit().then(|| n * 10 + i64::from(c - b'0'))
        })
    };
    let (h, m, sec) = (num(&b[11..13])?, num(&b[14..16])?, num(&b[17..19])?);
    if h > 23 || m > 59 || sec > 59 {
        return None;
    }
    Some(Timestamp(day + ((h * 60 + m) * 60 + sec) * 1000))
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

/// The first field named `name`'s text, if it is text.
fn field_text<'a>(draft: &'a EntryDraft, name: &str) -> Option<&'a str> {
    draft
        .entry()
        .fields
        .iter()
        .find(|f| f.name.expose() == name)
        .and_then(|f| match &f.value {
            FieldValue::Text(t) => Some(t.expose_secret()),
            FieldValue::Bytes(_) => None,
        })
}

/// A task time a draft holds (`SINCE` or `STARTED`), when well formed.
pub fn time_of(draft: &EntryDraft, name: &str) -> Option<Timestamp> {
    field_text(draft, name).and_then(parse_stamp)
}

/// Sets the first field named `name` to `value`, or adds a text field.
fn set_text_field(draft: &mut EntryDraft, name: &str, value: &str) -> Result<(), CoreError> {
    let value = text(value)?;
    match draft
        .entry_mut()
        .fields
        .iter_mut()
        .find(|f| f.name.expose() == name)
    {
        Some(f) => f.value = value,
        None => {
            draft.add_field(name, FieldKind::Text, value)?;
        }
    }
    Ok(())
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
/// Times are [`moved`]'s.
pub fn set_status(draft: &mut EntryDraft, status: TaskStatus) -> Result<(), CoreError> {
    set_text_field(draft, STATUS, status.label())
}

/// The task entered column `to` at `now` (0016 §3.4): its status, `Since`,
/// and `Started` when it enters Doing without a well-formed one.
pub fn moved(draft: &mut EntryDraft, to: TaskStatus, now: Timestamp) -> Result<(), CoreError> {
    set_status(draft, to)?;
    let stamp = stamp_text(now);
    set_text_field(draft, SINCE, &stamp)?;
    if to == TaskStatus::Doing && time_of(draft, STARTED).is_none() {
        set_text_field(draft, STARTED, &stamp)?;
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

/// A new task draft in `group`: To do since `now`, optionally linked.
pub fn new_task(
    s: &Session,
    group: GroupHandle,
    title: &str,
    link: Option<&str>,
    now: Timestamp,
) -> Result<EntryDraft, CoreError> {
    let mut draft = s.new_entry(group, HINT, title)?;
    moved(&mut draft, TaskStatus::Todo, now)?;
    set_link(&mut draft, link)?;
    Ok(draft)
}

/// A copy of `source` as a new task at the root in column `to` (0016
/// §3.3): title, details, due date, icon and every field (values copied
/// between protected containers, the `protected` flag kept) except its
/// times, which start anew at `now`. No attachments or unknown keys.
pub fn duplicate(
    s: &Session,
    source: &EntryDraft,
    to: TaskStatus,
    now: Timestamp,
) -> Result<EntryDraft, AppError> {
    let e = source.entry();
    let bad = |_| AppError::InvalidInput;
    let mut draft = s.new_entry(s.root()?, e.type_hint.expose(), e.title.expose())?;
    for f in &e.fields {
        let name = f.name.expose();
        if name == SINCE || name == STARTED {
            continue;
        }
        let value = match &f.value {
            FieldValue::Text(t) => FieldValue::text(t.expose_secret()).map_err(bad)?,
            FieldValue::Bytes(b) => FieldValue::bytes(b.expose_secret()).map_err(bad)?,
        };
        draft.add_field(name, f.kind, value)?;
        if let Some(copy) = draft.entry_mut().fields.last_mut() {
            copy.protected = f.protected;
        }
    }
    let copy = draft.entry_mut();
    copy.notes = e
        .notes
        .as_ref()
        .map(|n| Text::new(n.expose()))
        .transpose()
        .map_err(bad)?;
    copy.icon = e
        .icon
        .as_ref()
        .map(|i| Text::new(i.expose()))
        .transpose()
        .map_err(bad)?;
    copy.expires_at = e.expires_at;
    moved(&mut draft, to, now)?;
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
    let since = field(SINCE).and_then(|f| parse_stamp(f.value.expose()));
    (
        TaskRow {
            handle: e.handle,
            title: Zeroizing::new(e.title.expose().to_owned()),
            status,
            due: e.expires_at.map(due_date),
            link: None,
            colour: crate::editor::colour(e.icon.as_ref().map(Text::expose)),
            conflict: e.conflict,
            since,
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
    fn task_times_are_exact_utc_seconds_and_round_trip() {
        let t = parse_stamp("2026-12-13T09:05:07Z").unwrap();
        assert_eq!(t.0 % 1000, 0);
        assert_eq!(due_date(t), "2026-12-13");
        assert_eq!(stamp_text(t), "2026-12-13T09:05:07Z");
        // Milliseconds are dropped; the day's last second and 1970 work.
        assert_eq!(stamp_text(Timestamp(t.0 + 999)), "2026-12-13T09:05:07Z");
        for v in [
            "1970-01-01T00:00:00Z",
            "2024-02-29T23:59:59Z",
            "9999-12-31T23:59:59Z",
        ] {
            assert_eq!(stamp_text(parse_stamp(v).unwrap()), v);
        }
        assert_eq!(parse_stamp("1970-01-01T00:00:00Z"), Some(Timestamp(0)));
        for bad in [
            "",
            "2026-12-13",
            "2026-12-13T09:05:07",
            "2026-12-13T09:05:07.000Z",
            "2026-12-13t09:05:07Z",
            "2026-12-13 09:05:07Z",
            "2026-12-13T24:00:00Z",
            "2026-12-13T23:60:00Z",
            "2026-12-13T23:59:60Z",
            "2026-02-30T10:00:00Z",
            "1969-12-31T23:59:59Z",
            "2026-12-13T9:05:07Z ",
            "2026-12-13T+9:05:07Z",
            "2026-12-13T09:05:07+00:00",
        ] {
            assert_eq!(parse_stamp(bad), None, "{bad:?}");
        }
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
