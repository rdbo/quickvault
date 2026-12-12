// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Files space (0016 §6): the folder and file convention over ordinary
//! entries, the repaired folder tree and a folder's listing. A folder is an
//! entry hinted `folder`, a file one hinted `file`; each sits in the folder
//! its first `Folder` field names (the top level without one). A file's
//! content is its attachment other than the one its first `Thumbnail` field
//! names. Edits change only those parts.
use std::collections::{BTreeMap, BTreeSet};

use qv_core::{
    AttachmentHandle, CancelToken, CoreError, EntryDraft, EntryHandle, EntrySummary, FieldKind,
    FieldValue, GroupHandle, ItemFilter, PageLimit, RecordId, Session, Text,
};
use zeroize::Zeroizing;

use crate::tasks::parse_id;

/// The type hint of a folder (0016 §6.1).
pub const FOLDER: &str = "folder";
/// The type hint of a file (0016 §6.1).
pub const FILE: &str = "file";
/// The field naming the folder an item is in.
pub const PARENT: &str = "Folder";
/// The field naming a file's thumbnail attachment.
pub const THUMB: &str = "Thumbnail";
/// The most folders a listing reads (0016 §6.2).
pub const MAX_FOLDERS: usize = 2000;
/// The most files a listing reads (0016 §6.2).
pub const MAX_FILES: usize = 5000;
/// The most files added at once (chosen together or dropped).
pub const MAX_ADD: usize = 100;
/// The largest text file the app writes or edits, in bytes: the page
/// protocol's input bound (0016 §6.3).
pub const TEXT_MAX: usize = 32 * 1024;
/// The type a text file written in the app is stored with.
pub const TEXT_MIME: &str = "text/plain; charset=utf-8";
/// The name a stored thumbnail gets (0016 §6.4).
pub const THUMB_NAME: &str = "thumbnail.jpg";

/// What a file's name says it holds: only the tile's icon (0016 §6.2). The
/// viewer decides from the content (0003 §6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// An image.
    Image,
    /// A video.
    Video,
    /// Audio.
    Audio,
    /// Text.
    Text,
    /// Anything else.
    Other,
}

impl FileKind {
    /// The kind a name's extension suggests.
    pub fn of(name: &str) -> Self {
        let Some((_, ext)) = name.rsplit_once('.') else {
            return Self::Other;
        };
        let ext = ext.to_ascii_lowercase();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "heif" | "bmp" | "avif" => {
                Self::Image
            }
            "mp4" | "m4v" | "webm" | "mov" | "mkv" | "avi" => Self::Video,
            "mp3" | "m4a" | "aac" | "ogg" | "oga" | "opus" | "wav" | "flac" => Self::Audio,
            "txt" | "md" | "csv" | "log" | "json" | "xml" | "yaml" | "yml" | "toml" | "ini" => {
                Self::Text
            }
            _ => Self::Other,
        }
    }
}

/// One folder tile.
#[derive(Clone, PartialEq)]
pub struct FolderRow {
    /// The folder.
    pub handle: EntryHandle,
    /// Its name.
    pub title: Zeroizing<String>,
    /// Folders and files directly inside it.
    pub items: usize,
    /// The folder it is shown in, by name (search results only).
    pub place: Option<Zeroizing<String>>,
    /// It has conflicting versions.
    pub conflict: bool,
}

/// One file tile.
#[derive(Clone, PartialEq)]
pub struct FileRow {
    /// The file.
    pub handle: EntryHandle,
    /// Its name.
    pub title: Zeroizing<String>,
    /// Its content, if it has any.
    pub content: Option<AttachmentHandle>,
    /// The content's size.
    pub size: u64,
    /// Its thumbnail, if it names one of its attachments.
    pub thumb: Option<AttachmentHandle>,
    /// The thumbnail's size.
    pub thumb_size: u64,
    /// Its icon kind.
    pub kind: FileKind,
    /// The folder it is shown in, by name (search results only).
    pub place: Option<Zeroizing<String>>,
    /// The entry or its content has conflicting versions.
    pub conflict: bool,
}

impl FileRow {
    /// Whether the app offers to edit it as text: named as text and small.
    pub fn editable(&self) -> bool {
        self.kind == FileKind::Text
            && self.content.is_some()
            && self.size <= TEXT_MAX as u64
            && !self.conflict
    }
}

/// A folder's contents, or a search's matches.
#[derive(Clone, PartialEq, Default)]
pub struct Listing {
    /// The shown folder's path from the top level (not including "Files").
    pub path: Vec<(EntryHandle, Zeroizing<String>)>,
    /// Folders, by name.
    pub folders: Vec<FolderRow>,
    /// Files, by name.
    pub files: Vec<FileRow>,
    /// More folders or files exist than were read.
    pub more: bool,
    /// The asked folder no longer exists: the top level is shown.
    pub missing: bool,
}

struct Node {
    handle: EntryHandle,
    title: Zeroizing<String>,
    named: Option<RecordId>,
    conflict: bool,
}

/// The first text field named `name` of a listed entry.
fn field<'a>(e: &'a EntrySummary, name: &str) -> Option<&'a str> {
    e.fields
        .iter()
        .find(|f| f.name.expose() == name)
        .map(|f| f.value.expose())
}

fn record(h: EntryHandle) -> Option<RecordId> {
    parse_id(&h.id_hex())
}

/// The displayed parent of every folder (0016 §6.1): the named folder when
/// it is another listed folder, else the top level; in each remaining cycle
/// the folder with the smallest record ID goes to the top level. Writes
/// nothing; the result does not depend on input order.
pub fn repair(
    named: &BTreeMap<RecordId, Option<RecordId>>,
) -> BTreeMap<RecordId, Option<RecordId>> {
    let mut parent: BTreeMap<RecordId, Option<RecordId>> = named
        .iter()
        .map(|(id, p)| (*id, p.filter(|p| p != id && named.contains_key(p))))
        .collect();
    // Each folder has at most one parent, so every component holds at most
    // one cycle; breaking one leaves the others as they are.
    let ids: Vec<RecordId> = parent.keys().copied().collect();
    let mut done: BTreeSet<RecordId> = BTreeSet::new();
    for start in ids {
        let mut path: Vec<RecordId> = Vec::new();
        let mut on_path: BTreeSet<RecordId> = BTreeSet::new();
        let mut at = Some(start);
        while let Some(id) = at {
            if done.contains(&id) {
                break;
            }
            if !on_path.insert(id) {
                // A cycle: the part of the path from `id` on.
                let from = path.iter().position(|p| *p == id).unwrap_or(0);
                if let Some(smallest) = path[from..].iter().min().copied() {
                    parent.insert(smallest, None);
                }
                break;
            }
            path.push(id);
            at = parent.get(&id).copied().flatten();
        }
        done.extend(path);
    }
    parent
}

/// Every folder and file (bounded), with the repaired tree.
struct Tree {
    folders: BTreeMap<RecordId, Node>,
    parent: BTreeMap<RecordId, Option<RecordId>>,
    /// Each file and the thumbnail it names.
    files: Vec<(Node, Option<RecordId>)>,
    more: bool,
    revision: u64,
}

impl Tree {
    fn read(s: &Session, cancel: &CancelToken) -> Result<Self, CoreError> {
        let mut folders = BTreeMap::new();
        let mut named = BTreeMap::new();
        let mut files = Vec::new();
        let mut more = false;
        let mut revision = 0;
        for (hint, max) in [(FOLDER, MAX_FOLDERS), (FILE, MAX_FILES)] {
            let mut cursor = None;
            let mut count = 0usize;
            loop {
                let page = s.items_page(
                    ItemFilter {
                        kind: Some(hint),
                        ..ItemFilter::default()
                    },
                    cursor,
                    PageLimit::default(),
                    cancel,
                )?;
                revision = page.revision;
                for e in &page.items {
                    if count == max {
                        more = true;
                        break;
                    }
                    count += 1;
                    let Some(id) = record(e.handle) else {
                        continue;
                    };
                    let node = Node {
                        handle: e.handle,
                        title: Zeroizing::new(e.title.expose().to_owned()),
                        named: field(e, PARENT).and_then(parse_id),
                        conflict: e.conflict,
                    };
                    if hint == FOLDER {
                        named.insert(id, node.named);
                        folders.insert(id, node);
                    } else {
                        files.push((node, field(e, THUMB).and_then(parse_id)));
                    }
                }
                cursor = page.next;
                if count == max && cursor.is_some() {
                    more = true;
                }
                if count == max || cursor.is_none() {
                    break;
                }
            }
        }
        let parent = repair(&named);
        Ok(Self {
            folders,
            parent,
            files,
            more,
            revision,
        })
    }

    /// Where a file is shown: its named folder when that is listed.
    fn file_parent(&self, named: Option<RecordId>) -> Option<RecordId> {
        named.filter(|p| self.folders.contains_key(p))
    }

    /// A folder's path from the top level, the folder itself last.
    fn path(&self, folder: RecordId) -> Vec<(EntryHandle, Zeroizing<String>)> {
        let mut out = Vec::new();
        let mut at = Some(folder);
        while let Some(id) = at {
            let Some(node) = self.folders.get(&id) else {
                break;
            };
            out.push((node.handle, node.title.clone()));
            if out.len() > self.folders.len() {
                break;
            }
            at = self.parent.get(&id).copied().flatten();
        }
        out.reverse();
        out
    }

    /// The folders (itself included) and files below `folder`.
    fn below(&self, folder: RecordId) -> (Vec<EntryHandle>, Vec<EntryHandle>) {
        let mut folders = vec![folder];
        let mut i = 0;
        while let Some(&f) = folders.get(i) {
            for (id, p) in &self.parent {
                if *p == Some(f) {
                    folders.push(*id);
                }
            }
            i += 1;
        }
        let set: BTreeSet<RecordId> = folders.iter().copied().collect();
        let files = self
            .files
            .iter()
            .filter(|(n, _)| self.file_parent(n.named).is_some_and(|p| set.contains(&p)))
            .map(|(n, _)| n.handle)
            .collect();
        let folders = folders
            .iter()
            .filter_map(|id| self.folders.get(id).map(|n| n.handle))
            .collect();
        (folders, files)
    }
}

fn by_name(
    a: &Zeroizing<String>,
    ah: EntryHandle,
    b: &Zeroizing<String>,
    bh: EntryHandle,
) -> std::cmp::Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| ah.id_hex().cmp(&bh.id_hex()))
}

/// A folder's contents (`None`: the top level), or with a query the
/// folders and files whose names contain it in every folder (0016 §6.2).
/// Returns the listing and the vault revision it was read at.
pub fn load(
    s: &Session,
    folder: Option<EntryHandle>,
    query: &str,
    cancel: &CancelToken,
) -> Result<(Listing, u64), CoreError> {
    let tree = Tree::read(s, cancel)?;
    let wanted = Zeroizing::new(query.trim().to_lowercase());
    let mut listing = Listing {
        more: tree.more,
        ..Listing::default()
    };
    let mut shown = folder.and_then(record);
    if shown.is_some_and(|f| !tree.folders.contains_key(&f)) {
        listing.missing = true;
        shown = None;
    }
    if let Some(f) = shown {
        listing.path = tree.path(f);
    }
    let place = |p: Option<RecordId>| -> Option<Zeroizing<String>> {
        if wanted.is_empty() {
            return None;
        }
        Some(
            p.and_then(|p| tree.folders.get(&p))
                .map_or_else(|| Zeroizing::new("Files".to_owned()), |n| n.title.clone()),
        )
    };
    let matches = |title: &str, p: Option<RecordId>| {
        if wanted.is_empty() {
            p == shown
        } else {
            title.to_lowercase().contains(wanted.as_str())
        }
    };
    let mut counts: BTreeMap<RecordId, usize> = BTreeMap::new();
    for p in tree.parent.values().flatten() {
        *counts.entry(*p).or_default() += 1;
    }
    for (n, _) in &tree.files {
        if let Some(p) = tree.file_parent(n.named) {
            *counts.entry(p).or_default() += 1;
        }
    }
    for (id, n) in &tree.folders {
        let p = tree.parent.get(id).copied().flatten();
        if matches(&n.title, p) {
            listing.folders.push(FolderRow {
                handle: n.handle,
                title: n.title.clone(),
                items: counts.get(id).copied().unwrap_or(0),
                place: place(p),
                conflict: n.conflict,
            });
        }
    }
    let mut picked = Vec::new();
    for (n, thumb) in &tree.files {
        let p = tree.file_parent(n.named);
        if matches(&n.title, p) {
            picked.push((n, *thumb, place(p)));
        }
    }
    let handles: Vec<EntryHandle> = picked.iter().map(|(n, ..)| n.handle).collect();
    let attachments = if handles.is_empty() {
        Vec::new()
    } else {
        s.attachments_of(&handles)?
    };
    let mut by_entry: BTreeMap<String, Vec<&qv_core::AttachmentSummary>> = BTreeMap::new();
    for (e, a) in &attachments {
        by_entry.entry(e.id_hex()).or_default().push(a);
    }
    for (n, thumb, place) in picked {
        let own = by_entry.get(&n.handle.id_hex());
        let thumb_id = thumb.map(|t| crate::setup_hex(&t));
        let thumb = own.and_then(|own| {
            own.iter()
                .find(|a| Some(a.handle.id_hex()) == thumb_id && !a.conflicted)
                .copied()
        });
        // Attachments come ordered by record ID: the first other one counts.
        let content = own.and_then(|own| {
            own.iter()
                .find(|a| Some(a.handle.id_hex()) != thumb_id)
                .copied()
        });
        listing.files.push(FileRow {
            handle: n.handle,
            title: n.title.clone(),
            content: content.map(|a| a.handle),
            size: content.map_or(0, |a| a.size),
            thumb: thumb.map(|a| a.handle),
            thumb_size: thumb.map_or(0, |a| a.size),
            kind: FileKind::of(&n.title),
            place,
            conflict: n.conflict || content.is_some_and(|a| a.conflicted),
        });
    }
    listing
        .folders
        .sort_by(|a, b| by_name(&a.title, a.handle, &b.title, b.handle));
    listing
        .files
        .sort_by(|a, b| by_name(&a.title, a.handle, &b.title, b.handle));
    Ok((listing, tree.revision))
}

/// Every folder as a move destination: (folder, path text), by path, with
/// `moving` and everything below it left out (0016 §6.3).
pub fn destinations(
    s: &Session,
    moving: Option<EntryHandle>,
    cancel: &CancelToken,
) -> Result<Vec<(EntryHandle, Zeroizing<String>)>, CoreError> {
    let tree = Tree::read(s, cancel)?;
    let excluded: BTreeSet<String> = match moving.and_then(record) {
        Some(m) if tree.folders.contains_key(&m) => {
            tree.below(m).0.iter().map(EntryHandle::id_hex).collect()
        }
        _ => BTreeSet::new(),
    };
    let mut out: Vec<(EntryHandle, Zeroizing<String>)> = Vec::new();
    for (id, n) in &tree.folders {
        if excluded.contains(&n.handle.id_hex()) {
            continue;
        }
        let path = tree.path(*id);
        let mut text = Zeroizing::new(String::new());
        for (i, (_, t)) in path.iter().enumerate() {
            if i > 0 {
                text.push_str(" › ");
            }
            text.push_str(t);
        }
        out.push((n.handle, text));
    }
    out.sort_by(|a, b| {
        a.1.to_lowercase()
            .cmp(&b.1.to_lowercase())
            .then_with(|| a.0.id_hex().cmp(&b.0.id_hex()))
    });
    Ok(out)
}

/// Whether `to` is a live folder outside `moving`'s subtree (a folder
/// cannot move into itself or below itself); `None` is the top level.
pub fn can_move(
    s: &Session,
    moving: EntryHandle,
    to: Option<EntryHandle>,
    cancel: &CancelToken,
) -> Result<bool, CoreError> {
    let Some(to) = to else {
        return Ok(true);
    };
    let tree = Tree::read(s, cancel)?;
    let Some(target) = record(to).filter(|t| tree.folders.contains_key(t)) else {
        return Ok(false);
    };
    Ok(
        match record(moving).filter(|m| tree.folders.contains_key(m)) {
            Some(m) => !tree.below(m).0.contains(&to) && target != m,
            None => true,
        },
    )
}

/// A folder and everything below it, for one trash batch: (folders, files).
pub fn below(
    s: &Session,
    folder: EntryHandle,
    cancel: &CancelToken,
) -> Result<(Vec<EntryHandle>, Vec<EntryHandle>), CoreError> {
    let tree = Tree::read(s, cancel)?;
    Ok(
        match record(folder).filter(|f| tree.folders.contains_key(f)) {
            Some(f) => tree.below(f),
            None => (Vec::new(), Vec::new()),
        },
    )
}

fn text(s: &str) -> Result<FieldValue, CoreError> {
    FieldValue::text(s).map_err(|_| CoreError::InvalidInput)
}

/// Sets the first text field `name` to `value`, adds it, or with `None`
/// removes the first one.
fn set_field(draft: &mut EntryDraft, name: &str, value: Option<&str>) -> Result<(), CoreError> {
    let fields = &mut draft.entry_mut().fields;
    let at = fields.iter().position(|f| f.name.expose() == name);
    match (value, at) {
        (Some(v), Some(i)) => fields[i].value = text(v)?,
        (Some(v), None) => {
            draft.add_field(name, FieldKind::Text, text(v)?)?;
        }
        (None, Some(i)) => {
            fields.remove(i);
        }
        (None, None) => {}
    }
    Ok(())
}

/// Puts a draft in `folder` (`None`: the top level).
pub fn set_parent(draft: &mut EntryDraft, folder: Option<EntryHandle>) -> Result<(), CoreError> {
    set_field(draft, PARENT, folder.map(|f| f.id_hex()).as_deref())
}

/// The folder a draft names, if well formed.
pub fn parent_of(draft: &EntryDraft) -> Option<RecordId> {
    first_id(draft, PARENT)
}

/// The thumbnail a draft names, if well formed.
pub fn thumb_of(draft: &EntryDraft) -> Option<RecordId> {
    first_id(draft, THUMB)
}

fn first_id(draft: &EntryDraft, name: &str) -> Option<RecordId> {
    draft
        .entry()
        .fields
        .iter()
        .find(|f| f.name.expose() == name)
        .and_then(|f| match &f.value {
            FieldValue::Text(t) => parse_id(t.expose_secret()),
            FieldValue::Bytes(_) => None,
        })
}

/// Names the thumbnail attachment (32 hex digits).
pub fn set_thumb(draft: &mut EntryDraft, id: &str) -> Result<(), CoreError> {
    set_field(draft, THUMB, Some(id))
}

/// A new folder or file draft in `folder`, in the root group (0016 §1.4).
pub fn new_item(
    s: &Session,
    root: GroupHandle,
    hint: &str,
    title: &str,
    folder: Option<EntryHandle>,
) -> Result<EntryDraft, CoreError> {
    let mut draft = s.new_entry(root, hint, title)?;
    set_parent(&mut draft, folder)?;
    Ok(draft)
}

/// Whether a draft is a Files-space entry of this hint.
pub fn is(draft: &EntryDraft, hint: &str) -> bool {
    Zeroizing::new(draft.entry().type_hint.expose().to_lowercase()).as_str() == hint
}

/// Sets the title (trimmed by the caller; empty is refused there).
pub fn set_title(draft: &mut EntryDraft, title: &str) -> Result<(), CoreError> {
    draft.entry_mut().title = Text::new(title).map_err(|_| CoreError::InvalidInput)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> RecordId {
        RecordId([n; 16])
    }

    #[test]
    fn repair_puts_missing_self_and_cycles_at_the_top_level() {
        let mut named = BTreeMap::new();
        named.insert(id(1), None); // top
        named.insert(id(2), Some(id(1))); // in 1
        named.insert(id(3), Some(id(9))); // names a missing folder
        named.insert(id(4), Some(id(4))); // names itself
        // A three-folder cycle 5 → 6 → 7 → 5, with 8 hanging below 6.
        named.insert(id(5), Some(id(6)));
        named.insert(id(6), Some(id(7)));
        named.insert(id(7), Some(id(5)));
        named.insert(id(8), Some(id(6)));
        // A two-folder cycle 11 ↔ 10.
        named.insert(id(11), Some(id(10)));
        named.insert(id(10), Some(id(11)));
        let p = repair(&named);
        assert_eq!(p[&id(1)], None);
        assert_eq!(p[&id(2)], Some(id(1)));
        assert_eq!(p[&id(3)], None);
        assert_eq!(p[&id(4)], None);
        assert_eq!(p[&id(5)], None, "smallest in the cycle");
        assert_eq!(p[&id(6)], Some(id(7)));
        assert_eq!(p[&id(7)], Some(id(5)));
        assert_eq!(p[&id(8)], Some(id(6)));
        assert_eq!(p[&id(10)], None);
        assert_eq!(p[&id(11)], Some(id(10)));
        // No cycle is left: every folder reaches the top level.
        for start in p.keys() {
            let mut at = Some(*start);
            let mut steps = 0;
            while let Some(i) = at {
                at = p[&i];
                steps += 1;
                assert!(steps <= p.len());
            }
        }
    }

    #[test]
    fn kinds_follow_the_extension_only() {
        for (name, kind) in [
            ("Photo.JPG", FileKind::Image),
            ("a.b.png", FileKind::Image),
            ("clip.mp4", FileKind::Video),
            ("song.flac", FileKind::Audio),
            ("notes.txt", FileKind::Text),
            ("report.pdf", FileKind::Other),
            ("README", FileKind::Other),
            ("archive.", FileKind::Other),
        ] {
            assert_eq!(FileKind::of(name), kind, "{name}");
        }
    }
}
