// SPDX-License-Identifier: AGPL-3.0-or-later

//! Conversions between the controller's types and the bridge's (handles to
//! references and back) and the display helpers the screens use.
use super::refs::{Refs, Target};
use crate::editor::ItemType;
use crate::workspace::{CopyKey, GenFlag, GenMode, Pane, RevealKey, Screen};
use qv_core::{FieldKind, ItemHandle};
use qv_ui_api as api;
use qv_ui_api::{Glyph, Icon, Z};
use zeroize::Zeroizing;

/// The tile classes of the twelve colours.
const HUES: [&str; 12] = [
    "h0", "h1", "h2", "h3", "h4", "h5", "h6", "h7", "h8", "h9", "h10", "h11",
];
/// The tile class of a colour token's number.
pub(crate) fn hue_class(n: u8) -> &'static str {
    HUES[usize::from(n) % HUES.len()]
}
/// An automatic colour from a record ID (hex).
pub(crate) fn id_hue(id_hex: &str) -> &'static str {
    let byte = id_hex
        .get(..4)
        .and_then(|h| u16::from_str_radix(h, 16).ok())
        .unwrap_or(0);
    HUES[usize::from(byte) % 12]
}
/// The chosen colour, else the automatic one.
pub(crate) fn item_hue(colour: Option<u8>, id_hex: &str) -> &'static str {
    colour.map_or_else(|| id_hue(id_hex), hue_class)
}
/// A type's start-tile colour.
/// The live password rating for the page (plan 0072).
pub(crate) fn meter(m: crate::meter::Meter) -> api::StrengthMeter {
    use qv_core::Strength;
    let (label, level) = match m.strength {
        Strength::Weak => ("Weak", 0),
        Strength::Fair => ("Fair", 1),
        Strength::Strong => ("Strong", 2),
        _ => ("Very strong", 3),
    };
    api::StrengthMeter {
        label: label.to_owned(),
        bits: m.bits,
        partial: m.partial,
        level,
    }
}

pub(crate) fn type_hue(kind: ItemType) -> &'static str {
    match kind {
        ItemType::Login => "h6",
        ItemType::Card => "h7",
        ItemType::Wifi => "h5",
        ItemType::Note => "h2",
        ItemType::Other => "h11",
    }
}
/// A vault's colour from its name (names are not secret).
pub(crate) fn vault_hue(name: &str) -> &'static str {
    let n = name
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    hue_class((n % 12) as u8)
}
/// A title's monogram.
pub(crate) fn initial(title: &str) -> String {
    title
        .chars()
        .find(|c| !c.is_whitespace())
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
}
/// A type hint's icon.
pub(crate) fn kind_icon(kind: &str) -> Icon {
    match kind {
        "login" | "password" | "account" => Icon::Key,
        "note" | "notes" | "secure note" => Icon::Note,
        "card" | "credit card" | "payment" => Icon::Card,
        "wifi" | "wi-fi" | "network" => Icon::Wifi,
        _ => Icon::File,
    }
}
/// An entry tile: its bucket's icon, or the title's monogram for Other.
pub(crate) fn entry_glyph(kind: &str, title: &str) -> Glyph {
    if qv_core::type_bucket(kind) == "other" {
        Glyph::Letter(initial(title))
    } else {
        Glyph::Icon(kind_icon(kind))
    }
}
/// A sidebar label for a type hint.
pub(crate) fn kind_label(kind: &str) -> String {
    match qv_core::type_bucket(&kind.to_lowercase()) {
        "login" => "Logins",
        "note" => "Notes",
        "card" => "Cards",
        "wifi" => "Wi-Fi",
        _ => "Other",
    }
    .to_owned()
}
/// A bucket's singular name, for a row without a visible field.
pub(crate) fn type_name(bucket: &str) -> &'static str {
    match bucket {
        "login" => "Login",
        "card" => "Card",
        "wifi" => "Wi-Fi",
        "note" => "Note",
        _ => "Other",
    }
}

enum Family {
    Image,
    Audio,
    Video,
    Text,
    Other,
}
fn file_family(name: &str, mime: &str) -> Family {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let m = mime.to_ascii_lowercase();
    if m.starts_with("image/") || matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") {
        Family::Image
    } else if m.starts_with("audio/")
        || matches!(ext.as_str(), "mp3" | "ogg" | "wav" | "flac" | "m4a")
    {
        Family::Audio
    } else if m.starts_with("video/") || matches!(ext.as_str(), "mp4" | "webm") {
        Family::Video
    } else if m.starts_with("text/")
        || matches!(ext.as_str(), "txt" | "md" | "csv" | "json" | "log")
    {
        Family::Text
    } else {
        Family::Other
    }
}
/// A file's shelf tone (decoration only).
pub(crate) fn file_tone(name: &str, mime: &str) -> &'static str {
    match file_family(name, mime) {
        Family::Image => "img",
        Family::Audio => "aud",
        Family::Video => "vid",
        Family::Text => "txt",
        Family::Other => "oth",
    }
}
/// A file's icon.
pub(crate) fn file_icon(name: &str, mime: &str) -> Icon {
    match file_family(name, mime) {
        Family::Image => Icon::Image,
        Family::Audio => Icon::Music,
        Family::Video => Icon::Video,
        Family::Text => Icon::Note,
        Family::Other => Icon::File,
    }
}

pub(crate) fn pane(p: Pane) -> api::Pane {
    match p {
        Pane::Overview => api::Pane::Overview,
        Pane::General => api::Pane::General,
        Pane::Password => api::Pane::Password,
        Pane::Phrase => api::Pane::Phrase,
        Pane::Rotation => api::Pane::Rotation,
        Pane::Verify => api::Pane::Verify,
        Pane::Storage => api::Pane::Storage,
        Pane::About => api::Pane::About,
    }
}
pub(crate) fn pane_back(p: api::Pane) -> Pane {
    match p {
        api::Pane::Overview => Pane::Overview,
        api::Pane::General => Pane::General,
        api::Pane::Password => Pane::Password,
        api::Pane::Phrase => Pane::Phrase,
        api::Pane::Rotation => Pane::Rotation,
        api::Pane::Verify => Pane::Verify,
        api::Pane::Storage => Pane::Storage,
        api::Pane::About => Pane::About,
    }
}

pub(crate) fn item(refs: &mut Refs, i: ItemHandle) -> api::ItemRef {
    match i {
        ItemHandle::Entry(e) => api::ItemRef::Entry(refs.issue(Target::Entry(e))),
        ItemHandle::Group(g) => api::ItemRef::Group(refs.issue(Target::Group(g))),
    }
}
pub(crate) fn item_back(refs: &Refs, i: api::ItemRef) -> Option<ItemHandle> {
    Some(match i {
        api::ItemRef::Entry(r) => ItemHandle::Entry(refs.entry(r)?),
        api::ItemRef::Group(r) => ItemHandle::Group(refs.group(r)?),
    })
}

/// A screen as the page names it. Form screens are never navigation
/// targets, so they have no counterpart.
pub(crate) fn screen(refs: &mut Refs, s: &Screen) -> Option<api::Screen> {
    Some(match s {
        Screen::Browse(g) => api::Screen::Browse(g.map(|g| refs.issue(Target::Group(g)))),
        Screen::Recovered => api::Screen::Recovered,
        Screen::Search => api::Screen::Search,
        Screen::Entry(e) => api::Screen::Entry(refs.issue(Target::Entry(*e))),
        Screen::EditEntry | Screen::EditGroup => return None,
        Screen::Move(i, at) => {
            api::Screen::Move(item(refs, *i), at.map(|g| refs.issue(Target::Group(g))))
        }
        Screen::Trash => api::Screen::Trash,
        Screen::History(e) => api::Screen::History(refs.issue(Target::Entry(*e))),
        Screen::HistoryVersion(e, v) => {
            api::Screen::HistoryVersion(refs.issue(Target::Entry(*e)), v.clone())
        }
        Screen::Conflicts => api::Screen::Conflicts,
        Screen::ConflictRecord(r) => api::Screen::ConflictRecord(r.clone()),
        Screen::Attachments(e) => api::Screen::Attachments(refs.issue(Target::Entry(*e))),
        Screen::Generator => api::Screen::Generator,
        Screen::Snapshots => api::Screen::Snapshots,
        Screen::Archives => api::Screen::Archives,
        Screen::Devices => api::Screen::Devices,
        Screen::Settings(p) => api::Screen::Settings(pane(*p)),
        Screen::Autofill => api::Screen::Autofill,
        Screen::More => api::Screen::More,
        Screen::Kind(k) => api::Screen::Kind(k.to_string()),
        Screen::Tasks => api::Screen::Tasks,
        Screen::TaskEdit => return None,
        Screen::Boards => api::Screen::Boards,
        Screen::Board(e) => api::Screen::Board(refs.issue(Target::Entry(*e))),
        Screen::Files(f) => api::Screen::Files(f.map(|f| refs.issue(Target::Entry(f)))),
        Screen::Notes => api::Screen::Notes,
        Screen::Note(n) => api::Screen::Note(n.map(|n| refs.issue(Target::Entry(n)))),
    })
}

/// The bounded text of a page-supplied ID (record or version, 32 hex).
fn hex_id(s: &str) -> Option<String> {
    (s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_owned())
}

/// A page-named screen, references resolved; `None` if one is stale.
pub(crate) fn screen_back(refs: &Refs, s: &api::Screen) -> Option<Screen> {
    Some(match s {
        api::Screen::Browse(g) => Screen::Browse(match g {
            Some(r) => Some(refs.group(*r)?),
            None => None,
        }),
        api::Screen::Recovered => Screen::Recovered,
        api::Screen::Search => Screen::Search,
        api::Screen::Entry(r) => Screen::Entry(refs.entry(*r)?),
        api::Screen::Move(i, at) => Screen::Move(
            item_back(refs, *i)?,
            match at {
                Some(r) => Some(refs.group(*r)?),
                None => None,
            },
        ),
        api::Screen::Trash => Screen::Trash,
        api::Screen::History(r) => Screen::History(refs.entry(*r)?),
        api::Screen::HistoryVersion(r, v) => Screen::HistoryVersion(refs.entry(*r)?, hex_id(v)?),
        api::Screen::Conflicts => Screen::Conflicts,
        api::Screen::ConflictRecord(r) => Screen::ConflictRecord(hex_id(r)?),
        api::Screen::Attachments(r) => Screen::Attachments(refs.entry(*r)?),
        api::Screen::Generator => Screen::Generator,
        api::Screen::Snapshots => Screen::Snapshots,
        api::Screen::Archives => Screen::Archives,
        api::Screen::Devices => Screen::Devices,
        api::Screen::Settings(p) => Screen::Settings(pane_back(*p)),
        api::Screen::Autofill => Screen::Autofill,
        api::Screen::More => Screen::More,
        api::Screen::Tasks => Screen::Tasks,
        api::Screen::Boards => Screen::Boards,
        api::Screen::Board(r) => Screen::Board(refs.entry(*r)?),
        api::Screen::Files(f) => Screen::Files(match f {
            Some(r) => Some(refs.entry(*r)?),
            None => None,
        }),
        api::Screen::Notes => Screen::Notes,
        api::Screen::Note(n) => Screen::Note(match n {
            Some(r) => Some(refs.entry(*r)?),
            None => None,
        }),
        api::Screen::Kind(k) => {
            // A Vault type list only: tasks and boards have their own
            // spaces (0016 §1.2).
            if k.len() > 64 || qv_core::space_of(k) != qv_core::Space::Vault {
                return None;
            }
            Screen::Kind(Zeroizing::new(k.clone()))
        }
    })
}

pub(crate) fn space(s: qv_core::Space) -> api::Space {
    match s {
        qv_core::Space::Vault => api::Space::Vault,
        qv_core::Space::Tasks => api::Space::Tasks,
        qv_core::Space::Canvas => api::Space::Canvas,
        qv_core::Space::Files => api::Space::Files,
        qv_core::Space::Notes => api::Space::Notes,
    }
}

pub(crate) fn space_back(s: api::Space) -> qv_core::Space {
    match s {
        api::Space::Vault => qv_core::Space::Vault,
        api::Space::Tasks => qv_core::Space::Tasks,
        api::Space::Canvas => qv_core::Space::Canvas,
        api::Space::Files => qv_core::Space::Files,
        api::Space::Notes => qv_core::Space::Notes,
    }
}

fn element_kind(k: crate::board::Kind) -> api::ElementKind {
    use crate::board::Kind as K;
    match k {
        K::Pen => api::ElementKind::Pen,
        K::Rect => api::ElementKind::Rect,
        K::Ellipse => api::ElementKind::Ellipse,
        K::Diamond => api::ElementKind::Diamond,
        K::Line => api::ElementKind::Line,
        K::Arrow => api::ElementKind::Arrow,
        K::Text => api::ElementKind::Text,
        K::Item => api::ElementKind::Item,
    }
}

fn element_kind_back(k: api::ElementKind) -> crate::board::Kind {
    use crate::board::Kind as K;
    match k {
        api::ElementKind::Pen => K::Pen,
        api::ElementKind::Rect => K::Rect,
        api::ElementKind::Ellipse => K::Ellipse,
        api::ElementKind::Diamond => K::Diamond,
        api::ElementKind::Line => K::Line,
        api::ElementKind::Arrow => K::Arrow,
        api::ElementKind::Text => K::Text,
        api::ElementKind::Item => K::Item,
    }
}

/// An element as the page draws it; `chip` is the linked item's title and
/// colour (never a field), when it is a live entry.
pub(crate) fn board_element(
    e: &crate::board::Element,
    chip: Option<api::BoardChip>,
) -> api::BoardElement {
    api::BoardElement {
        id: e.id,
        kind: element_kind(e.kind),
        stroke: e.stroke,
        fill: e.fill,
        width: e.width,
        geom: e.geom,
        points: e.points.iter().flat_map(|(x, y)| [*x, *y]).collect(),
        size: e.size,
        text: Z::from(e.text.clone()),
        chip: if e.kind == crate::board::Kind::Item {
            Some(chip.unwrap_or(api::BoardChip {
                entry: None,
                title: Z::default(),
                hue: String::new(),
            }))
        } else {
            None
        },
    }
}

/// A page element as the scene's: bounded copies only; the editor checks
/// the rest (a refused element is counted, never half-applied).
pub(crate) fn board_element_back(refs: &Refs, e: &api::BoardElement) -> crate::board::Element {
    let points = e
        .points
        .as_chunks::<2>()
        .0
        .iter()
        .take(crate::board::MAX_POINTS + 1)
        .map(|[x, y]| (*x, *y))
        .collect();
    let text = if e.text.len() <= crate::board::MAX_TEXT {
        zeroize::Zeroizing::new(e.text.as_str().to_owned())
    } else {
        // Too long: an empty text, which the editor refuses.
        zeroize::Zeroizing::new(String::new())
    };
    crate::board::Element {
        id: e.id,
        kind: element_kind_back(e.kind),
        stroke: e.stroke,
        fill: e.fill,
        width: e.width,
        geom: e.geom,
        points,
        size: e.size,
        text,
        link: e
            .chip
            .as_ref()
            .and_then(|c| c.entry)
            .and_then(|r| refs.entry(r))
            .and_then(|h| crate::tasks::parse_id(&h.id_hex()))
            .map(|r| r.0),
    }
}

/// A page operation as the editor's; `None` when an id list is too long.
pub(crate) fn board_op_back(refs: &Refs, op: &api::BoardOp) -> Option<crate::board::Op> {
    use crate::board::Op;
    let ids = |v: &Vec<u32>| (v.len() <= crate::board::MAX_ELEMENTS).then(|| v.clone());
    Some(match op {
        api::BoardOp::Add(e) => Op::Add(board_element_back(refs, e)),
        api::BoardOp::Replace(e) => Op::Replace(board_element_back(refs, e)),
        api::BoardOp::Move(v, dx, dy) => Op::Move(ids(v)?, *dx, *dy),
        api::BoardOp::Style(v, s, f, w) => Op::Style(ids(v)?, *s, *f, *w),
        api::BoardOp::Remove(v) => Op::Remove(ids(v)?),
        api::BoardOp::Clear => Op::Clear,
        api::BoardOp::Undo => Op::Undo,
        api::BoardOp::Redo => Op::Redo,
    })
}

pub(crate) fn task_status(s: crate::tasks::TaskStatus) -> api::TaskStatus {
    use crate::tasks::TaskStatus as T;
    match s {
        T::Todo => api::TaskStatus::Todo,
        T::Doing => api::TaskStatus::Doing,
        T::Done => api::TaskStatus::Done,
    }
}

pub(crate) fn task_status_back(s: api::TaskStatus) -> crate::tasks::TaskStatus {
    use crate::tasks::TaskStatus as T;
    match s {
        api::TaskStatus::Todo => T::Todo,
        api::TaskStatus::Doing => T::Doing,
        api::TaskStatus::Done => T::Done,
    }
}

pub(crate) fn reveal(refs: &mut Refs, k: &RevealKey) -> api::RevealKey {
    match k {
        RevealKey::Field(f) => api::RevealKey::Field(refs.issue(Target::Field(*f))),
        RevealKey::History(v, id) => {
            api::RevealKey::History(v.clone(), refs.issue(Target::FieldId(*id)))
        }
        RevealKey::Conflict(r, v, id) => {
            api::RevealKey::Conflict(r.clone(), v.clone(), refs.issue(Target::FieldId(*id)))
        }
        RevealKey::Replacement(i) => api::RevealKey::Replacement(*i),
        RevealKey::Generated => api::RevealKey::Generated,
        RevealKey::Totp(f) => api::RevealKey::Totp(refs.issue(Target::Field(*f))),
        RevealKey::WifiJoin(e) => api::RevealKey::WifiJoin(refs.issue(Target::Entry(*e))),
    }
}
pub(crate) fn reveal_back(refs: &Refs, k: &api::RevealKey) -> Option<RevealKey> {
    Some(match k {
        api::RevealKey::Field(r) => RevealKey::Field(refs.field(*r)?),
        api::RevealKey::History(v, r) => RevealKey::History(hex_id(v)?, refs.field_id(*r)?),
        api::RevealKey::Conflict(rec, v, r) => {
            RevealKey::Conflict(hex_id(rec)?, hex_id(v)?, refs.field_id(*r)?)
        }
        api::RevealKey::Replacement(i) => RevealKey::Replacement(*i),
        api::RevealKey::Generated => RevealKey::Generated,
        api::RevealKey::Totp(r) => RevealKey::Totp(refs.field(*r)?),
        api::RevealKey::WifiJoin(r) => RevealKey::WifiJoin(refs.entry(*r)?),
    })
}
pub(crate) fn copy(refs: &mut Refs, k: &CopyKey) -> api::CopyKey {
    match k {
        CopyKey::Field(e, f) => {
            api::CopyKey::Field(refs.issue(Target::Entry(*e)), refs.issue(Target::Field(*f)))
        }
        CopyKey::Totp(e, f) => {
            api::CopyKey::Totp(refs.issue(Target::Entry(*e)), refs.issue(Target::Field(*f)))
        }
        CopyKey::Generated => api::CopyKey::Generated,
        CopyKey::Notes(e) => api::CopyKey::Notes(refs.issue(Target::Entry(*e))),
    }
}
pub(crate) fn copy_back(refs: &Refs, k: &api::CopyKey) -> Option<CopyKey> {
    Some(match k {
        api::CopyKey::Field(e, f) => CopyKey::Field(refs.entry(*e)?, refs.field(*f)?),
        api::CopyKey::Totp(e, f) => CopyKey::Totp(refs.entry(*e)?, refs.field(*f)?),
        api::CopyKey::Generated => CopyKey::Generated,
        api::CopyKey::Notes(e) => CopyKey::Notes(refs.entry(*e)?),
    })
}

pub(crate) fn item_type(t: ItemType) -> api::ItemType {
    match t {
        ItemType::Login => api::ItemType::Login,
        ItemType::Card => api::ItemType::Card,
        ItemType::Wifi => api::ItemType::Wifi,
        ItemType::Note => api::ItemType::Note,
        ItemType::Other => api::ItemType::Other,
    }
}
pub(crate) fn item_type_back(t: api::ItemType) -> ItemType {
    match t {
        api::ItemType::Login => ItemType::Login,
        api::ItemType::Card => ItemType::Card,
        api::ItemType::Wifi => ItemType::Wifi,
        api::ItemType::Note => ItemType::Note,
        api::ItemType::Other => ItemType::Other,
    }
}
pub(crate) fn type_choice(t: ItemType) -> api::TypeChoice {
    api::TypeChoice {
        kind: item_type(t),
        name: t.name().to_owned(),
        hint: t.hint().to_owned(),
        icon: kind_icon(t.hint()),
        hue: type_hue(t).to_owned(),
    }
}

pub(crate) fn field_kind(k: FieldKind) -> api::FieldKind {
    match k {
        FieldKind::Text => api::FieldKind::Text,
        FieldKind::Secret => api::FieldKind::Secret,
        FieldKind::Url => api::FieldKind::Url,
        FieldKind::Email => api::FieldKind::Email,
        FieldKind::Totp => api::FieldKind::Totp,
        FieldKind::Multiline => api::FieldKind::Multiline,
        FieldKind::Date => api::FieldKind::Date,
        _ => api::FieldKind::Other,
    }
}
/// A page-chosen kind; `Other` is not addable.
pub(crate) fn field_kind_back(k: api::FieldKind) -> Option<FieldKind> {
    Some(match k {
        api::FieldKind::Text => FieldKind::Text,
        api::FieldKind::Secret => FieldKind::Secret,
        api::FieldKind::Url => FieldKind::Url,
        api::FieldKind::Email => FieldKind::Email,
        api::FieldKind::Totp => FieldKind::Totp,
        api::FieldKind::Multiline => FieldKind::Multiline,
        api::FieldKind::Date => FieldKind::Date,
        api::FieldKind::Other => return None,
    })
}

pub(crate) fn gen_mode(m: GenMode) -> api::GenMode {
    match m {
        GenMode::Characters => api::GenMode::Characters,
        GenMode::Words => api::GenMode::Words,
        GenMode::Pin => api::GenMode::Pin,
    }
}
pub(crate) fn gen_mode_back(m: api::GenMode) -> GenMode {
    match m {
        api::GenMode::Characters => GenMode::Characters,
        api::GenMode::Words => GenMode::Words,
        api::GenMode::Pin => GenMode::Pin,
    }
}
pub(crate) fn gen_flag_back(f: api::GenFlag) -> GenFlag {
    match f {
        api::GenFlag::Lower => GenFlag::Lower,
        api::GenFlag::Upper => GenFlag::Upper,
        api::GenFlag::Digits => GenFlag::Digits,
        api::GenFlag::Symbols => GenFlag::Symbols,
        api::GenFlag::Ambiguous => GenFlag::Ambiguous,
        api::GenFlag::Each => GenFlag::Each,
        api::GenFlag::Capitalize => GenFlag::Capitalize,
        api::GenFlag::AppendDigit => GenFlag::AppendDigit,
    }
}

pub(crate) fn mode(m: crate::controller::Mode) -> api::Mode {
    use crate::controller::Mode;
    match m {
        Mode::Unlock => api::Mode::Unlock,
        Mode::Import => api::Mode::Import,
        Mode::Create => api::Mode::Create,
        Mode::Recover => api::Mode::Recover,
        Mode::Join => api::Mode::Join,
    }
}
pub(crate) fn mode_back(m: api::Mode) -> crate::controller::Mode {
    use crate::controller::Mode;
    match m {
        api::Mode::Unlock => Mode::Unlock,
        api::Mode::Import => Mode::Import,
        api::Mode::Create => Mode::Create,
        api::Mode::Recover => Mode::Recover,
        api::Mode::Join => Mode::Join,
    }
}
pub(crate) fn phase(p: crate::controller::Phase) -> api::Phase {
    use crate::controller::Phase;
    match p {
        Phase::Locked => api::Phase::Locked,
        Phase::WeakPassword => api::Phase::WeakPassword,
        Phase::Opening => api::Phase::Opening,
        Phase::Phrase => api::Phase::Phrase,
        Phase::Recovery => api::Phase::Recovery,
        Phase::Unlocked => api::Phase::Unlocked,
        Phase::Rotation => api::Phase::Rotation,
    }
}
pub(crate) fn action_back(a: api::Action) -> crate::controller::Action {
    use crate::controller::Action;
    match a {
        api::Action::SuggestPassword => Action::SuggestPassword,
        api::Action::Create => Action::Create,
        api::Action::ConfirmWeak => Action::ConfirmWeak,
        api::Action::Unlock => Action::Unlock,
        api::Action::ImportVault => Action::ImportVault,
        api::Action::QuickUnlock => Action::QuickUnlock,
        api::Action::Recover => Action::Recover,
        api::Action::RecoverPassword => Action::RecoverPassword,
        api::Action::ConfirmPhrase => Action::ConfirmPhrase,
        api::Action::SkipPhrase => Action::SkipPhrase,
        api::Action::AdoptBaseline => Action::AdoptBaseline,
        api::Action::ConfirmRotation => Action::ConfirmRotation,
        api::Action::InstallRotation => Action::InstallRotation,
        api::Action::CancelRotation => Action::CancelRotation,
        api::Action::ResumeComplete => Action::ResumeComplete,
        api::Action::ResumeRollback => Action::ResumeRollback,
        api::Action::JoinDevice => Action::JoinDevice,
    }
}
pub(crate) fn quick_policy(p: qv_core::platform::QuickPolicy) -> api::QuickPolicy {
    match p {
        qv_core::platform::QuickPolicy::Class3 => api::QuickPolicy::Class3,
        qv_core::platform::QuickPolicy::DeviceCredential => api::QuickPolicy::DeviceCredential,
    }
}
pub(crate) fn quick_policy_back(p: api::QuickPolicy) -> qv_core::platform::QuickPolicy {
    match p {
        api::QuickPolicy::Class3 => qv_core::platform::QuickPolicy::Class3,
        api::QuickPolicy::DeviceCredential => qv_core::platform::QuickPolicy::DeviceCredential,
    }
}

/// A listed vault for the page.
pub(crate) fn vault_choice(
    refs: &mut Refs,
    v: &crate::vaults::Listed,
    current: bool,
    quick: bool,
) -> api::VaultChoice {
    api::VaultChoice {
        id: refs.issue(Target::Vault(v.path.clone())),
        name: Z::from(crate::views::z(&v.name)),
        file: Z::from(crate::views::z(&v.file)),
        place: Z::from(crate::views::z(&v.place)),
        exists: v.exists,
        in_folder: v.in_folder,
        current,
        quick,
        hue: vault_hue(&v.name).to_owned(),
        initial: initial(&v.name),
    }
}

/// Settings for a setup key, to the page.
pub(crate) fn totp_options(o: qv_core::KeyOptions) -> api::TotpOptions {
    api::TotpOptions {
        digits: u8::try_from(o.digits).unwrap_or(6),
        period: o.period,
        hash: match o.algorithm {
            qv_core::OtpAlgorithm::Sha256 => api::OtpHash::Sha256,
            qv_core::OtpAlgorithm::Sha512 => api::OtpHash::Sha512,
            _ => api::OtpHash::Sha1,
        },
    }
}
/// Settings for a setup key, from the page (bounds are checked by the
/// action).
pub(crate) fn totp_options_back(o: api::TotpOptions) -> qv_core::KeyOptions {
    qv_core::KeyOptions {
        digits: u32::from(o.digits),
        period: o.period,
        algorithm: match o.hash {
            api::OtpHash::Sha1 => qv_core::OtpAlgorithm::Sha1,
            api::OtpHash::Sha256 => qv_core::OtpAlgorithm::Sha256,
            api::OtpHash::Sha512 => qv_core::OtpAlgorithm::Sha512,
        },
    }
}
/// A code for the page, grouped for reading: "123 456", "1234 5678",
/// "123 4567" (plan 0073).
pub(crate) fn code(c: &crate::views::CodeNow) -> api::Code {
    let digits = c.code.as_str();
    let split = digits.len() / 2;
    let mut grouped = Zeroizing::new(String::with_capacity(digits.len() + 1));
    grouped.push_str(digits.get(..split).unwrap_or_default());
    grouped.push(' ');
    grouped.push_str(digits.get(split..).unwrap_or_default());
    api::Code {
        code: Z::from(grouped),
        left: c.left,
        period: c.period,
    }
}

/// A revealed value for the page. An empty value is still revealed: the
/// page shows it empty, not masked as if it were hidden.
pub(crate) fn shown(v: Option<qv_core::SecretBytes>) -> Option<Z> {
    v.map(|v| Z::from(crate::views::z(&String::from_utf8_lossy(v.expose_secret()))))
}

/// A capture kind (plan 0075).
pub(super) fn capture_kind(k: crate::capture::Kind) -> api::CaptureKind {
    use crate::capture::Kind;
    match k {
        Kind::Photo => api::CaptureKind::Photo,
        Kind::Video => api::CaptureKind::Video,
        Kind::Audio => api::CaptureKind::Audio,
    }
}

pub(super) fn capture_kind_back(k: api::CaptureKind) -> crate::capture::Kind {
    use crate::capture::Kind;
    match k {
        api::CaptureKind::Photo => Kind::Photo,
        api::CaptureKind::Video => Kind::Video,
        api::CaptureKind::Audio => Kind::Audio,
    }
}

/// A capture body's header, as the capture session reads it.
pub(super) fn capture_body(h: &api::capture::Header) -> crate::capture::Body {
    use crate::capture::Op;
    use api::capture::Op as A;
    crate::capture::Body {
        seq: h.seq,
        op: match h.op {
            A::Live => Op::Live,
            A::Begin => Op::Begin,
            A::Track => Op::Track,
            A::Sample => Op::Sample,
            A::Bytes => Op::Bytes,
            A::End => Op::End,
            A::Fail => Op::Fail,
        },
        track: h.track,
        flags: h.flags,
        format: h.format,
        time: h.time,
        a: h.a,
        b: h.b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_follow_the_record_id_or_the_choice() {
        let id = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
        assert_eq!(id_hue(id), "h6");
        assert_eq!(item_hue(Some(3), id), "h3");
        assert_eq!(id_hue(""), "h0");
        assert_eq!(initial("  bank"), "B");
        assert_eq!(initial(""), "?");
    }

    #[test]
    fn page_ids_are_bounded_hex() {
        let refs = Refs::default();
        assert!(screen_back(&refs, &api::Screen::ConflictRecord("abc123".into())).is_some());
        assert!(screen_back(&refs, &api::Screen::ConflictRecord("../etc".into())).is_none());
        assert!(screen_back(&refs, &api::Screen::Entry(api::Ref([1; 16]))).is_none());
        assert!(screen_back(&refs, &api::Screen::Kind("x".repeat(65))).is_none());
    }

    #[test]
    fn codes_are_grouped_for_reading() {
        let grouped = |digits: &str| {
            super::code(&crate::views::CodeNow {
                code: zeroize::Zeroizing::new(digits.to_owned()),
                left: 9,
                period: 30,
            })
            .code
            .to_string()
        };
        assert_eq!(grouped("123456"), "123 456");
        assert_eq!(grouped("1234567"), "123 4567");
        assert_eq!(grouped("12345678"), "1234 5678");
    }

    #[test]
    fn an_empty_revealed_value_is_shown_empty_not_masked() {
        let shown = |v: &[u8]| {
            super::shown(Some(qv_core::SecretBytes::take_from(&mut v.to_vec())))
                .map(|z| z.to_string())
        };
        assert_eq!(shown(b""), Some(String::new()));
        assert_eq!(shown(b"hunter2"), Some("hunter2".to_owned()));
        assert_eq!(super::shown(None), None);
    }
}
