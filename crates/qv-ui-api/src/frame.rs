// SPDX-License-Identifier: AGPL-3.0-or-later

//! Frames: what one screen shows, built in Rust from the controller's reads
//! (plan 0071). Display decisions that depend on Rust state are made there
//! too; the page adds only its own local state (open menus, sheets, typed
//! text).
use crate::act::{
    BarPop, BoardElement, CaptureKind, CopyKey, EditorPop, FieldKind, GenMode, ItemRef, ItemType,
    Mode, Pane, QuickPolicy, RevealKey, Screen, Space, TaskStatus, WsAct,
};
use crate::{Ref, Z};
use serde::{Deserialize, Serialize};

/// The app's icons; the page holds the paths.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Icon {
    Lock,
    Search,
    Plus,
    ChevronDown,
    ChevronUpDown,
    Up,
    Right,
    Back,
    All,
    Key,
    Note,
    Card,
    Wifi,
    Generator,
    Devices,
    Trash,
    Conflicts,
    Settings,
    Copy,
    User,
    Eye,
    EyeOff,
    Edit,
    More,
    History,
    Attach,
    Move,
    Globe,
    Sun,
    Moon,
    Minimize,
    Maximize,
    Close,
    Shield,
    Check,
    Finger,
    File,
    Folder,
    Refresh,
    Qr,
    Warn,
    Archive,
    Clock,
    Restore,
    Palette,
    Play,
    Pause,
    Volume,
    Muted,
    Expand,
    Shrink,
    Camera,
    Video,
    Mic,
    Download,
    Image,
    Music,
    Tasks,
    Canvas,
    Cursor,
    Pen,
    Square,
    Circle,
    Diamond,
    Line,
    Arrow,
    Text,
    Eraser,
    Hand,
    Undo,
    Redo,
    Calendar,
    Link,
    Bullets,
    Numbers,
    Pin,
    FitPage,
    Rotate,
}

/// The platform the backend runs on.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Platform {
    Linux,
    Android,
    Windows,
}

/// One whole screen.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Frame {
    /// Increases with every frame.
    pub seq: u64,
    /// The controller's form epoch; actions carry it back.
    pub epoch: u64,
    /// The theme's `data-mode` (`dark`, `light`, `system`).
    pub mode: String,
    /// The platform.
    pub platform: Platform,
    /// The desktop title bar.
    pub title: TitleBar,
    /// The body.
    pub body: Body,
    /// Validation builds only.
    pub fixture: Option<Fixture>,
}

/// Validation-build hooks.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Fixture {
    /// The synthetic vault's private root (a test path).
    pub root: String,
    /// The synthetic LAN peer opened its vault.
    pub peer_opened: bool,
}

/// A listed vault (names are not secret, 0009 §1.8).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct VaultChoice {
    /// Its reference.
    pub id: Ref,
    /// Its name.
    pub name: Z,
    /// Its file name.
    pub file: Z,
    /// Its folder, for display.
    pub place: Z,
    /// The file is there.
    pub exists: bool,
    /// Found by scanning a folder.
    pub in_folder: bool,
    /// The open vault.
    pub current: bool,
    /// Quick unlock is enrolled for it.
    pub quick: bool,
    /// Its colour class.
    pub hue: String,
    /// Its monogram.
    pub initial: String,
}

/// The desktop title bar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TitleBar {
    /// A vault is open.
    pub unlocked: bool,
    /// Seconds to the inactivity lock.
    pub idle_left: u64,
    /// An operation runs.
    pub busy: bool,
    /// The open vault's name.
    pub vault: Option<Z>,
    /// Only idle locking works here.
    pub idle_only: bool,
    /// The light theme is on.
    pub light: bool,
    /// The controller is up (theme toggle, lock).
    pub ready: bool,
    /// The vault switcher's vaults.
    pub vaults: Vec<VaultChoice>,
    /// A form holds unsaved input.
    pub editing: bool,
}

/// The body under the title bar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// The controller could not start.
    Failed {
        /// Heading.
        title: String,
        /// Explanation.
        message: String,
    },
    /// The locked screens.
    Locked(Box<Locked>),
    /// The unlocked shell.
    Unlocked(Box<Shell>),
}

/// One protection check.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct StatusRow {
    /// Label.
    pub label: String,
    /// CSS classes of the value.
    pub class: String,
    /// Value.
    pub text: String,
}

/// Device protection (0009 §1.8).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Protection {
    /// Level name.
    pub label: String,
    /// Level tone.
    pub tone: String,
    /// Something is reduced.
    pub reduced: bool,
    /// The checks.
    pub rows: Vec<StatusRow>,
    /// Quick unlock is available.
    pub quick_unlock: bool,
}

/// Locked-screen phases (`controller::Phase`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Phase {
    Locked,
    WeakPassword,
    Opening,
    Phrase,
    Recovery,
    Unlocked,
    Rotation,
}

/// The locked screens.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Locked {
    /// Workflow.
    pub mode: Mode,
    /// Phase.
    pub phase: Phase,
    /// An operation runs.
    pub busy: bool,
    /// Read-only UI preview build.
    pub preview: bool,
    /// Validation fixture.
    pub fixture: bool,
    /// Error message.
    pub error: Option<String>,
    /// Notice.
    pub notice: Option<String>,
    /// A picked vault file's name.
    pub picked: Option<Z>,
    /// No vault yet.
    pub first_run: bool,
    /// Listed vaults.
    pub vaults: Vec<VaultChoice>,
    /// The selected vault.
    pub selected: Option<VaultChoice>,
    /// The folder new vaults go to.
    pub folder_place: Z,
    /// The recovery phrase (phrase and rotation phases only).
    pub words: Vec<Z>,
    /// The visible passphrase suggestion.
    pub suggestion: Option<Z>,
    /// Vault files can be picked here.
    pub can_pick: bool,
    /// No system picker answered (or a fixture).
    pub fallback: bool,
    /// A typed path input is shown (fixtures).
    pub typed_path: bool,
    /// Quick unlock is offered first.
    pub quick: bool,
    /// Its button label.
    pub quick_label: String,
    /// Device protection.
    pub protection: Protection,
    /// Reduced protection awaits acknowledgement (footer chip).
    pub ack_needed: bool,
    /// Actions are gated on that acknowledgement (the page opens the
    /// protection sheet first).
    pub gate: bool,
    /// An interrupted rotation: needs the new and the old password.
    pub resume: Option<(bool, bool)>,
    /// The rotation's new phrase is confirmed.
    pub rotation_confirmed: bool,
    /// Requested word positions.
    pub positions: [usize; 3],
    /// Seconds before a weak password may be confirmed.
    pub weak_seconds: u64,
    /// The password is fair.
    pub fair_warning: bool,
    /// The live rating of the new master password (plan 0072).
    pub meter: Option<StrengthMeter>,
    /// The suggestion shows.
    pub suggestion_visible: bool,
    /// The two passwords differ.
    pub mismatch: bool,
    /// The import's local file name.
    pub import_name: Z,
    /// The import is ready for its password.
    pub import_ready: bool,
    /// The import is acknowledged.
    pub import_ack: bool,
    /// The join code came from a scan.
    pub code_scanned: bool,
    /// A scanned join waits only for the protection review (plan 0072).
    pub join_review: bool,
    /// Quick unlock prompts by itself for this foreground entry.
    pub autoprompt: Option<u64>,
    /// The autofill banner.
    pub autofill_banner: Option<String>,
    /// The LAN operation.
    pub lan: Option<Lan>,
    /// A QR scan runs.
    pub scanning: bool,
    /// The camera can scan.
    pub camera: bool,
}

/// Time-dependent display.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub struct Live {
    /// Seconds before the reveal hides.
    pub reveal_left: u64,
    /// Seconds before the clipboard clears.
    pub clipboard: u64,
    /// Seconds before weak-password consent.
    pub weak_seconds: u64,
}

/// A paged list's navigation.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct PageNav {
    /// The slot to turn.
    pub slot: String,
    /// The read serial.
    pub serial: u64,
    /// There is a previous page.
    pub previous: bool,
    /// There is a next page.
    pub next: bool,
    /// A page loads.
    pub loading: bool,
    /// A read failed.
    pub error: Option<String>,
    /// A scrolling list (plan 0072): `next` loads more when the end comes
    /// into view while `more` is set, otherwise it offers "Show more";
    /// `previous` offers "Back to the start".
    pub window: bool,
    /// The window can take another page.
    pub more: bool,
}

/// A row's glyph: its type's icon, or the title's monogram.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Glyph {
    /// An icon.
    Icon(Icon),
    /// A letter.
    Letter(String),
}

/// The unlocked shell.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Shell {
    /// Workspace revision.
    pub revision: u64,
    /// Actions are disabled.
    pub busy: bool,
    /// Progress shows.
    pub busy_shown: bool,
    /// A QR scan runs.
    pub scanning: bool,
    /// The scan is for a two-factor code (plan 0073).
    pub scanning_totp: bool,
    /// Countdowns.
    pub live: Live,
    /// Android validation banner.
    pub fixture_banner: bool,
    /// The rollback record may travel with the vault.
    pub anchor_warning: bool,
    /// A vault screen (list + detail).
    pub vault_screen: bool,
    /// A confirmation is pending (the shell is inert).
    pub inert: bool,
    /// The sidebar.
    pub sidebar: Sidebar,
    /// The content.
    pub content: Content,
    /// The floating new-item button.
    pub fab: bool,
    /// Which phone tab is on: the space tab, generator, sync, settings.
    pub tabs: [bool; 4],
    /// The current space (0016 §2).
    pub space: Space,
    /// A vault-wide page open over the space (0016 §2.4): its name and icon.
    pub away: Option<(String, Icon)>,
    /// Switching spaces would discard a form's input.
    pub editing: bool,
    /// The busy toast.
    pub busy_toast: bool,
    /// The LAN operation.
    pub lan: Option<Lan>,
    /// The phone vault sheet's vaults and state.
    pub cards: VaultCards,
    /// The open preview.
    pub viewer: Option<Box<Viewer>>,
    /// The open capture sheet (plan 0075).
    pub capture: Option<Box<Capture>>,
    /// The pending confirmation.
    pub confirm: Option<Confirm>,
    /// Toasts.
    pub toasts: Toasts,
    /// The command bar, while open.
    pub palette: Option<Palette>,
    /// Where a new item goes.
    pub new_in: Option<Ref>,
    /// The root group.
    pub root: Option<Ref>,
    /// The light theme is on.
    pub light: bool,
}

/// The phone vault sheet.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct VaultCards {
    /// Vaults.
    pub vaults: Vec<VaultChoice>,
    /// The open vault has quick unlock.
    pub open_quick: bool,
    /// A form holds unsaved input.
    pub editing: bool,
}

/// Toasts.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct Toasts {
    /// Clipboard seconds left.
    pub clipboard: u64,
    /// Error.
    pub error: Option<String>,
    /// Notice.
    pub notice: Option<String>,
    /// Undo for the notice.
    pub undo: Option<WsAct>,
}

/// The sidebar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Sidebar {
    /// Live entries.
    pub total: usize,
    /// "All items" is on.
    pub all_on: bool,
    /// The five types.
    pub types: Vec<TypeNav>,
    /// The type counts failed.
    pub kind_error: Option<String>,
    /// The root group (New group).
    pub root: Option<Ref>,
    /// Top-level groups.
    pub groups: Vec<GroupNav>,
    /// Their pages.
    pub group_page: Option<PageNav>,
    /// Recovered items.
    pub recovered: usize,
    /// "Recovered items" is on.
    pub recovered_on: bool,
    /// Tools.
    pub tools: Vec<ToolNav>,
    /// Settings is on.
    pub settings_on: bool,
}

/// A type in the sidebar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TypeNav {
    /// Its bucket.
    pub kind: String,
    /// Its label.
    pub label: String,
    /// It is on.
    pub on: bool,
    /// Its count, once known.
    pub count: Option<usize>,
    /// Its icon.
    pub icon: Icon,
}

/// A group in the sidebar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct GroupNav {
    /// The group.
    pub id: Ref,
    /// Its name.
    pub name: Z,
    /// Its colour class.
    pub hue: String,
    /// Live entries.
    pub entries: usize,
    /// It is on.
    pub on: bool,
}

/// A tool in the sidebar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ToolNav {
    /// Where it goes.
    pub target: Screen,
    /// Label.
    pub label: String,
    /// Icon.
    pub icon: Icon,
    /// DOM id.
    pub id: String,
    /// Badge count.
    pub count: usize,
    /// It is on.
    pub on: bool,
}

/// The main content.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    /// A vault screen: list and detail.
    Vault {
        /// The list.
        list: Box<ListPane>,
        /// The detail.
        detail: Box<Detail>,
    },
    /// A section page.
    Page(Box<Page>),
}

/// What a list row copies.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum RowCopy {
    /// Nothing.
    None,
    /// Username and password buttons.
    Pair {
        /// A username.
        user: bool,
        /// A password.
        secret: bool,
    },
    /// The password.
    Secret,
    /// A menu of fields.
    Menu,
}

/// A list row.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Row {
    /// The entry.
    pub id: Ref,
    /// Its record ID (selection key).
    pub rid: String,
    /// Title.
    pub title: Z,
    /// Subtitle (or the type's name).
    pub sub: Z,
    /// Tile colour class.
    pub hue: String,
    /// Tile glyph.
    pub glyph: Glyph,
    /// Conflicted.
    pub conflict: bool,
    /// What it copies.
    pub copy: RowCopy,
    /// A card.
    pub card: bool,
    /// Its chosen colour.
    pub colour: Option<u8>,
}

/// One letter's rows.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Section {
    /// The letter.
    pub letter: String,
    /// Rows.
    pub rows: Vec<Row>,
}

/// A field in a copy menu (no value).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct MenuField {
    /// The field.
    pub field: Ref,
    /// Its name.
    pub name: Z,
    /// Its icon.
    pub icon: Icon,
    /// A two-factor code field: copying it copies the current code.
    pub code: bool,
}

/// A group chip.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Chip {
    /// Where it goes.
    pub target: Screen,
    /// Name.
    pub name: Z,
    /// Colour class (top-level chips).
    pub hue: String,
    /// It is on.
    pub on: bool,
}

/// A bounded group picker.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct GroupChoices {
    /// "No group".
    pub root: Option<Ref>,
    /// Groups: id, name, colour class, current.
    pub groups: Vec<(Ref, Z, String, bool)>,
    /// A nested current group not in the page.
    pub extra: Option<(Ref, Z)>,
    /// Pages.
    pub page: Option<PageNav>,
}

/// Which list.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum ListKind {
    All,
    Group,
    Kind,
    Recovered,
    Search,
}

/// The list beside the detail.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ListPane {
    /// Which list.
    pub kind: ListKind,
    /// Title.
    pub title: Z,
    /// Rows shown.
    pub count: usize,
    /// A held page shows while its replacement loads.
    pub stale: bool,
    /// The first page has loaded.
    pub loaded: bool,
    /// The shown group.
    pub group: Option<Ref>,
    /// Rows are disabled (a form or an operation).
    pub form: bool,
    /// Multi-selection is on (and no form).
    pub in_selection: bool,
    /// Selected record IDs.
    pub chosen: Vec<String>,
    /// Shown record IDs and entries, in order.
    pub order: Vec<(String, Ref)>,
    /// The open entry.
    pub current: Option<Ref>,
    /// The filter's value.
    pub query: Z,
    /// The filter's label and placeholder.
    pub filter: String,
    /// The filter's placeholder.
    pub placeholder: String,
    /// Focus the filter (Search).
    pub autofocus: bool,
    /// Pages.
    pub page: Option<PageNav>,
    /// Top-level group chips (phone), with New group.
    pub chips: Option<(Vec<Chip>, Option<Ref>)>,
    /// Subgroup chips.
    pub subgroups: Vec<Chip>,
    /// Conflicted items.
    pub conflicts: usize,
    /// Rows by letter.
    pub sections: Vec<Section>,
    /// The empty list's text and icon.
    pub empty: (String, Icon),
    /// The open vault's tile (phone head).
    pub vault: Option<VaultChoice>,
    /// Recovered items link (All items).
    pub recovered: usize,
    /// Where a new item goes.
    pub new_in: Option<Ref>,
    /// The group menu is open.
    pub group_menu: bool,
    /// The selection bar's popover.
    pub bar_pop: Option<BarPop>,
    /// Groups to move the selection to (while that popover is open).
    pub move_choices: Option<GroupChoices>,
    /// The open copy menu: record ID and fields.
    pub copy_menu: Option<(String, Vec<MenuField>)>,
    /// The open row menu: record ID and, for menu rows, fields.
    pub row_menu: Option<(String, Vec<MenuField>)>,
}

/// A finished task's result.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ReportCard {
    /// It went well.
    pub ok: bool,
    /// Lines.
    pub lines: Vec<String>,
}

/// The detail pane.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Detail {
    /// Nothing is open (a list screen).
    pub closed: bool,
    /// A report.
    pub report: Option<ReportCard>,
    /// What shows.
    pub inner: DetailInner,
}

/// The detail's content.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DetailInner {
    /// Select an item.
    Empty,
    /// Loading or an error message.
    Unreadable(String),
    /// An entry.
    Entry(Box<EntryScreen>),
    /// The entry editor.
    EditEntry(Box<Editor>),
    /// The group editor.
    EditGroup(GroupEditor),
    /// Move to a group.
    Move(MoveScreen),
    /// History.
    History(HistoryScreen),
    /// A retained version.
    Version(Box<VersionScreen>),
    /// Attachments.
    Attachments(AttachmentsScreen),
}

/// A card's face (never its number).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct CardFace {
    /// Brand.
    pub brand: String,
    /// Masked number with its last four.
    pub number: String,
    /// Name on the card.
    pub name: Z,
    /// Expiry.
    pub expiry: Z,
}

/// A QR symbol as an SVG path.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Qr {
    /// Side with the quiet zone.
    pub side: usize,
    /// The path.
    pub path: Z,
}

/// One field of an entry.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct FieldLine {
    /// Name.
    pub name: Z,
    /// Kind name.
    pub kind_name: String,
    /// A TOTP field.
    pub totp: bool,
    /// Plain value.
    pub value: Option<Z>,
    /// Protected.
    pub protected: bool,
    /// The revealed value.
    pub shown: Option<Z>,
    /// The current TOTP code (no reveal needed, plan 0073).
    pub code: Option<Code>,
    /// Its reveal.
    pub reveal: RevealKey,
    /// Its code's reveal (TOTP).
    pub code_key: Option<RevealKey>,
    /// Its copy, when it may be copied.
    pub copy: Option<CopyKey>,
}

/// An entry's fields and notes.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct EntryBody {
    /// The entry.
    pub entry: Ref,
    /// Current (not a retained version).
    pub current: bool,
    /// Title.
    pub title: Z,
    /// Tile colour class.
    pub tile: String,
    /// Tile glyph.
    pub glyph: Glyph,
    /// The first URL.
    pub url: Option<Z>,
    /// Type hint.
    pub type_hint: Z,
    /// Its icon.
    pub kind_icon: Icon,
    /// Group name and colour class.
    pub group: Option<(Z, String)>,
    /// Active versions.
    pub versions: usize,
    /// Record ID.
    pub record: String,
    /// Expiry.
    pub expires: Option<String>,
    /// A card's face.
    pub card: Option<CardFace>,
    /// The Wi‑Fi join card: entry, QR while revealed.
    pub wifi: Option<Option<Qr>>,
    /// Fields.
    pub fields: Vec<FieldLine>,
    /// Notes.
    pub notes: Option<Z>,
}

/// A file on the shelf.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct FileTile {
    /// The attachment.
    pub id: Ref,
    /// Name.
    pub name: Z,
    /// Tone class.
    pub tone: String,
    /// Icon.
    pub icon: Icon,
    /// Conflicted.
    pub conflicted: bool,
    /// Size text.
    pub size: String,
}

/// An entry screen.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct EntryScreen {
    /// The entry.
    pub entry: Ref,
    /// It may be edited.
    pub editable: bool,
    /// In the trash.
    pub deleted: bool,
    /// Attachment count.
    pub attachments: usize,
    /// Body.
    pub body: EntryBody,
    /// Files.
    pub files: Vec<FileTile>,
    /// Files are chosen and saved through the system's file dialog (desktop
    /// with a portal, Windows); otherwise on the Files screen (a typed path,
    /// Android's document picker).
    pub direct_files: bool,
    /// Modified.
    pub modified: String,
    /// Created.
    pub created: String,
    /// Open tasks linked to it (0016 §3.3).
    pub tasks: Vec<TaskCard>,
}

/// A suggested type on the start step.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TypeChoice {
    /// The type.
    pub kind: ItemType,
    /// Its name.
    pub name: String,
    /// Its hint (DOM ids).
    pub hint: String,
    /// Its icon.
    pub icon: Icon,
    /// Its tile colour class.
    pub hue: String,
}

/// The entry editor.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Editor {
    /// "What are you saving?"
    Start {
        /// The guess: type, headline, second line.
        guess: Option<(TypeChoice, Z, Z)>,
        /// Every type.
        types: Vec<TypeChoice>,
    },
    /// The form.
    Form(Box<Form>),
}

/// How the editor shows a field.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Role {
    Plain,
    Password,
    Hidden,
    CardNumber,
    Expiry,
    Security,
}

/// One form row.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct FormRow {
    /// Index in the draft.
    pub index: u16,
    /// The field's reference: the same while the field stays in the form,
    /// wherever it moves, so the page keeps its row (plan 0077).
    pub key: Ref,
    /// Name.
    pub name: Z,
    /// Kind.
    pub kind: FieldKind,
    /// Protected.
    pub protected: bool,
    /// Plain value.
    pub value: Option<Z>,
    /// A replacement is set.
    pub replaced: bool,
    /// A protected value for the row's input, sent once: (serial, value).
    /// The page applies each serial once and confirms it with
    /// `WsAct::Filled`, which drops it from later frames (plan 0078).
    pub fill: Option<(u32, Z)>,
    /// Too large to edit here.
    pub too_large: bool,
    /// A protected value is saved.
    pub stored: bool,
    /// Role.
    pub role: Role,
    /// The masked text, shown until a saved value is loaded.
    pub masked: String,
    /// A check: text and classes.
    pub check: Option<(String, String)>,
    /// Placeholder.
    pub placeholder: String,
    /// A two-factor field's current code.
    pub code: Option<Code>,
}

/// A two-factor code at this moment (plan 0073).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Code {
    /// The digits, grouped for reading ("123 456").
    pub code: Z,
    /// Seconds until the next code.
    pub left: u32,
    /// The code's time step in seconds.
    pub period: u32,
}

/// The two-factor setup sheet (plan 0073).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TotpSheet {
    /// It replaces a field's code.
    pub replacing: bool,
    /// A camera scan exists here.
    pub can_scan: bool,
    /// The input came from a scan.
    pub scanned: bool,
    /// Settings for a setup key.
    pub options: crate::act::TotpOptions,
    /// What the last check found.
    pub state: TotpState,
}

/// What the setup sheet's last check found.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TotpState {
    /// Nothing typed yet.
    Empty,
    /// Refused, with why.
    Invalid(String),
    /// A setup key, with its current code.
    Key(Option<Code>),
    /// A link (its own settings apply), with its current code.
    Link(Option<Code>),
}

/// The generator popover.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct GenPopover {
    /// The value.
    pub value: Option<Z>,
    /// Passphrase mode.
    pub words: bool,
    /// Length or words.
    pub n: u32,
    /// Range.
    pub min: u32,
    /// Range.
    pub max: u32,
    /// Symbols on.
    pub symbols: bool,
    /// Strength text.
    pub bits: Option<String>,
}

/// The entry form.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Form {
    /// Record ID.
    pub id: String,
    /// A new entry.
    pub new: bool,
    /// Its type.
    pub kind: ItemType,
    /// Its type's name.
    pub type_name: String,
    /// Its icon.
    pub icon: Icon,
    /// A note.
    pub is_note: bool,
    /// Tile colour class.
    pub hue: String,
    /// Chosen colour.
    pub colour: Option<u8>,
    /// Title.
    pub title: Z,
    /// Title placeholder.
    pub placeholder: Z,
    /// Where the automatic title comes from, while the title is empty.
    pub auto_from: Option<String>,
    /// Focus the title.
    pub title_focus: bool,
    /// The group: name and colour class.
    pub group: Option<(Z, String)>,
    /// Rows.
    pub rows: Vec<FormRow>,
    /// The row to focus.
    pub focus: Option<u16>,
    /// The removed field, for Undo.
    pub removed: Option<Z>,
    /// The new field's suggested kind.
    pub new_kind: FieldKind,
    /// Notes.
    pub notes: Z,
    /// Notes too large.
    pub notes_too_large: bool,
    /// Notes start open.
    pub notes_open: bool,
    /// Focus the notes.
    pub notes_focus: bool,
    /// A card's face.
    pub card: Option<CardFace>,
    /// Wi‑Fi: network name, security label.
    pub wifi: Option<(Z, String)>,
    /// A save would pass.
    pub ready: bool,
    /// The replacement whose eye is on.
    pub showing: Option<u16>,
    /// The open popover.
    pub pop: Option<EditorPop>,
    /// The generator popover.
    pub generator: Option<GenPopover>,
    /// The group picker (while open).
    pub group_choices: Option<GroupChoices>,
    /// Every type.
    pub types: Vec<TypeChoice>,
    /// Common field names for this type.
    pub common: Vec<String>,
    /// Kinds for a new field: kind, label.
    pub add_kinds: Vec<(FieldKind, String)>,
    /// Wi‑Fi security choices: value, label.
    pub security: Vec<(String, String)>,
    /// Labels of every field kind, for the kind pill.
    pub kind_labels: Vec<(FieldKind, String)>,
    /// A login without a two-factor field: offer to set one up.
    pub totp_slot: bool,
    /// The open two-factor setup sheet.
    pub totp_sheet: Option<TotpSheet>,
}

/// The group editor.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct GroupEditor {
    /// A new group.
    pub new: bool,
    /// Tile colour class.
    pub hue: String,
    /// Name.
    pub name: Z,
    /// Chosen colour.
    pub colour: Option<u8>,
}

/// Move to a group.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct MoveScreen {
    /// What moves.
    pub item: ItemRef,
    /// Breadcrumbs.
    pub crumbs: Vec<(Ref, Z)>,
    /// The empty level's text.
    pub empty: Option<Z>,
    /// Groups here.
    pub groups: Vec<(Ref, Z)>,
    /// The shown group.
    pub here: Ref,
    /// Pages.
    pub page: Option<PageNav>,
}

/// One retained version.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct HistoryRow {
    /// Version ID.
    pub version: String,
    /// Modified.
    pub modified: String,
    /// What changed.
    pub changed: Z,
    /// Concurrent.
    pub conflict: bool,
}

/// History.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct HistoryScreen {
    /// The entry.
    pub entry: Ref,
    /// Rows.
    pub rows: Vec<HistoryRow>,
}

/// A retained version.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct VersionScreen {
    /// The entry.
    pub entry: Ref,
    /// Version ID.
    pub version: String,
    /// Body.
    pub body: EntryBody,
    /// The entry is conflicted.
    pub conflicted: bool,
}

/// How files are chosen here.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Picker {
    /// The system picker.
    Portal,
    /// A typed path.
    Typed,
    /// Android documents, with the chosen name.
    Android(Option<Z>),
}

/// An attachment row.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Attachment {
    /// The attachment.
    pub id: Ref,
    /// Name.
    pub name: Z,
    /// MIME type.
    pub mime: Z,
    /// Size in bytes.
    pub size: u64,
    /// Size text ("4.2 MB").
    pub size_label: String,
    /// Tone class (the FILES shelf's colors).
    pub tone: String,
    /// Icon.
    pub icon: Icon,
    /// Conflicted.
    pub conflicted: bool,
}

/// Attachments.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct AttachmentsScreen {
    /// The entry.
    pub entry: Ref,
    /// Rows.
    pub rows: Vec<Attachment>,
    /// File choice.
    pub picker: Picker,
}

/// An in-app capture sheet (0003 §6.5, 0009 §1.9; plan 0075).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Capture {
    /// The capture's token (hex) for the capture script's requests.
    pub token: String,
    /// What it takes.
    pub kind: CaptureKind,
    /// Where it is.
    pub phase: CapturePhase,
    /// The item it adds to.
    pub entry_title: Z,
    /// What happened, and what to do (a failure, or why recording stopped).
    pub note: Option<String>,
    /// The note is a failure: no camera or microphone is live.
    pub failed: bool,
    /// A finished capture.
    pub review: Option<CaptureReview>,
    /// The attachment's name (the input's value).
    pub name: Z,
    /// The size bound, in bytes.
    pub limit: u64,
}

/// Where a capture is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CapturePhase {
    /// Asking for the camera or microphone.
    Starting,
    /// The viewfinder or the microphone is live.
    Live,
    /// Recording, or taking the photo.
    Recording,
    /// Done: save or discard.
    Review,
    /// Saving into the vault.
    Saving,
}

/// A finished capture.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct CaptureReview {
    /// Its length ("0:42"); empty for a photo.
    pub length: String,
    /// Its size ("4.2 MB").
    pub size: String,
    /// A recording's playback address on the media scheme (an unguessable
    /// per-review route, revoked when the review ends); none for a photo.
    pub src: Option<Z>,
    /// Its type ("video/mp4", "audio/mp4").
    pub mime: String,
    /// Its size in bytes (the player reads it by ranges).
    pub bytes: u64,
}

/// The preview viewer.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Viewer {
    /// Remount key (version ID).
    pub key: String,
    /// The attachment.
    pub id: Ref,
    /// Its entry.
    pub entry: Ref,
    /// Name.
    pub name: Z,
    /// `image`, `audio`, `video`, `text`, `pdf` or `file`.
    pub kind: String,
    /// Kind name.
    pub kind_name: String,
    /// Sniffed type.
    pub mime: String,
    /// Size in bytes.
    pub size: u64,
    /// Size text.
    pub size_label: String,
    /// The media URL.
    pub src: Option<Z>,
    /// Text.
    pub text: Option<Z>,
    /// Text lines.
    pub lines: usize,
    /// Text continues.
    pub cut: bool,
    /// An image waiting for consent: its description.
    pub image_load: Option<String>,
    /// Position.
    pub index: usize,
    /// Count.
    pub count: usize,
    /// Tone class.
    pub tone: String,
    /// Icon.
    pub icon: Icon,
    /// Save through the system picker.
    pub direct_save: bool,
    /// Android, in Files: choose where, then the copy is saved (0016 §6.3).
    pub pick_save: bool,
    /// A PDF's pages (plan 0086).
    pub pdf: Option<PdfPages>,
    /// An archive's listing, also while one of its files is shown (kind is
    /// then the file's; plan 0089).
    pub archive: Option<ArchiveView>,
}

/// An archive in the viewer, one folder at a time (plan 0089).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ArchiveView {
    /// The archive's name.
    pub name: Z,
    /// The folder listed (0: the top).
    pub folder: u32,
    /// From the top to the folder listed: (folder, name).
    pub path: Vec<(u32, Z)>,
    /// The folder's contents: folders first, then files.
    pub rows: Vec<ArchiveRow>,
    /// Rows not listed.
    pub more: usize,
    /// "12 files · 3 folders · 48.2 MB" for the whole archive.
    pub summary: String,
    /// Entries not listed (links, devices, unsafe names).
    pub hidden: usize,
    /// The listing stopped at a bound.
    pub cut: bool,
    /// The file shown, if one is open.
    pub open: Option<u32>,
    /// The file asked for is too large to show here.
    pub too_large: bool,
    /// Why there is no listing.
    pub problem: Option<ArchiveProblem>,
}

/// One row of an archive folder.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ArchiveRow {
    /// The folder's or the file's number, for the acts.
    pub id: u32,
    /// Its name.
    pub name: Z,
    /// A folder row.
    pub folder: bool,
    /// A file's size text, or a folder's item count text.
    pub detail: String,
    /// Whether a file can be opened.
    pub state: ArchiveState,
    /// A file's kind, from its name, for the icon.
    pub kind: FileKind,
}

/// Whether an archive's file can be opened.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveState {
    /// It can.
    Ok,
    /// Password-protected.
    Protected,
    /// A compression method or type the reader does not support.
    Unsupported,
}

/// Why an archive shows no listing.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveProblem {
    /// Damaged or using features the reader does not support.
    Damaged,
    /// One part of a split archive.
    Split,
}

/// A PDF in the viewer: page images are `<base>/<index>/<width>` on the
/// media scheme, `width` a multiple of 256 up to 4,096 pixels.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct PdfPages {
    /// The page route prefix; absent when `problem` is set.
    pub base: Option<Z>,
    /// Each shown page's width and height in points, after rotation.
    pub sizes: Vec<(u16, u16)>,
    /// The document's page count (more than `sizes` when cut).
    pub total: usize,
    /// Why no pages show.
    pub problem: Option<PdfProblem>,
    /// The last Find's matches (plan 0087).
    pub find: Option<PdfFind>,
}

/// Find's matches in a PDF: only boxes, never the text.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct PdfFind {
    /// Changes with each search.
    pub serial: u64,
    /// Each match in reading order.
    pub hits: Vec<PdfHit>,
    /// More matches exist than are listed.
    pub capped: bool,
}

/// One match: its page and its boxes in page points (origin top left), as
/// `[x0, y0, x1, y1]`.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct PdfHit {
    /// Page index.
    pub page: u32,
    /// One box per line the match spans.
    pub rects: Vec<[f32; 4]>,
}

/// Why a PDF shows no pages.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum PdfProblem {
    /// Larger than the viewer opens.
    TooLarge,
    /// Needs a password.
    Protected,
    /// Not readable.
    Damaged,
}

/// A confirmation.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Confirm {
    /// Its heading; "Are you sure?" when empty.
    pub heading: String,
    /// What it acts on, shown above the message (a file's name).
    pub subject: Option<Z>,
    /// Message.
    pub message: String,
    /// The confirming button's label; "Continue" when empty.
    pub yes: String,
    /// The weak-password confirmation.
    pub weak: bool,
    /// Snapshots holding the data.
    pub holding: usize,
    /// "Keep in snapshots" is ticked.
    pub keep: bool,
    /// Seconds before it may continue.
    pub seconds: u64,
}

/// An item in the command bar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Hit {
    /// The entry.
    pub id: Ref,
    /// Tile colour class.
    pub hue: String,
    /// Glyph.
    pub glyph: Glyph,
    /// Title.
    pub title: Z,
    /// Subtitle.
    pub sub: Z,
}

/// The command bar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Palette {
    /// The query.
    pub query: Z,
    /// Matching items.
    pub hits: Vec<Hit>,
    /// Matching groups.
    pub groups: Vec<(Ref, Z)>,
    /// Pages.
    pub page: Option<PageNav>,
}

/// A LAN question.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Question {
    Approve { sas: String, vault: String },
    JoinVault { vault: String, sas: String },
    ChooseCredential,
    RecoveryPhrase,
    JoinRecoveredVault { vault: String },
    Password { offering: bool, retry: bool },
}

/// A finished LAN operation.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Receipt {
    /// Tone class.
    pub tone: String,
    /// Title.
    pub title: String,
    /// Second line.
    pub sub: String,
    /// Icon.
    pub icon: Icon,
    /// New, changed, trashed.
    pub counts: [usize; 3],
    /// Total changes.
    pub total: usize,
    /// Changes: mark, entry, title.
    pub listed: Vec<(String, Option<Ref>, Z)>,
    /// Conflicts.
    pub conflicts: usize,
    /// Countdown ring offset.
    pub ring: Option<String>,
}

/// The LAN operation.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Lan {
    /// The outcome.
    pub done: Option<Receipt>,
    /// Title.
    pub title: String,
    /// Window or sync (names the vault).
    pub names_vault: bool,
    /// The open vault: name, colour class.
    pub vault: Option<(Z, String)>,
    /// The QR code.
    pub qr: Option<Qr>,
    /// The code.
    pub code: Option<Z>,
    /// This device's addresses.
    pub endpoints: Vec<String>,
    /// Seconds left.
    pub seconds: u64,
    /// The other device is admitted.
    pub admitted: bool,
    /// The comparison code while waiting.
    pub sas: Option<String>,
    /// Progress.
    pub info: Option<String>,
    /// The question.
    pub question: Option<Question>,
    /// Its id.
    pub question_id: u64,
}

/// A section page.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Page {
    /// Remount key.
    pub key: String,
    /// A report.
    pub report: Option<ReportCard>,
    /// The page.
    pub body: PageBody,
}

/// Section pages.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum PageBody {
    Empty,
    Unreadable(String),
    Generator(Generator),
    Devices(Devices),
    Trash(Trash),
    Conflicts(Conflicts),
    Compare(Box<Compare>),
    Snapshots(Snapshots),
    Archives(Archives),
    Settings(Box<Settings>),
    Autofill(Box<Autofill>),
    Tasks(Box<Tasks>),
    Boards(Boards),
    Board(Box<Board>),
    Files(Box<Files>),
    Notes(Box<Notes>),
    Note(Box<Note>),
}

/// The Notes space's cards (0016 §7.2).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Notes {
    /// Pinned notes, in list order.
    pub pinned: Vec<NoteCard>,
    /// The others, in list order.
    pub others: Vec<NoteCard>,
    /// The search's value.
    pub query: Z,
    /// More notes exist than were read.
    pub more: bool,
    /// The first read is still loading.
    pub loading: bool,
    /// The read failed.
    pub error: Option<String>,
}

/// One note card.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct NoteCard {
    /// The note.
    pub id: Ref,
    /// Its title; empty when it has none (the card shows its text).
    pub title: Z,
    /// The start of its text.
    pub start: Z,
    /// Its colour label.
    pub colour: Option<u8>,
    /// Pinned.
    pub pinned: bool,
    /// Its last change, `YYYY-MM-DD`.
    pub modified: String,
    /// It has conflicting versions.
    pub conflict: bool,
}

/// Whether the open note is stored (0016 §7.3).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum NoteState {
    /// A new note with nothing in it yet.
    Empty,
    /// Every change is stored.
    Saved,
    /// Changes wait for their save, or it runs.
    Saving,
    /// The last save failed.
    Failed,
}

/// The open note (0016 §7.3).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Note {
    /// The note; `None` until a new one is stored.
    pub id: Option<Ref>,
    /// This opening: the page's fields start over when it changes.
    pub opening: u64,
    /// Its title.
    pub title: Z,
    /// Its text.
    pub text: Z,
    /// Its colour label.
    pub colour: Option<u8>,
    /// Pinned.
    pub pinned: bool,
    /// Whether it is stored.
    pub state: NoteState,
    /// Why it cannot be edited here, if so.
    pub read_only: Option<String>,
    /// The text's bound in bytes.
    pub max: usize,
}

/// The Files space (0016 §6).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Files {
    /// The shown folder; `None` the top level.
    pub folder: Option<Ref>,
    /// The folder's path from the top level, itself last.
    pub path: Vec<FileCrumb>,
    /// Folders, by name.
    pub folders: Vec<SpaceFolder>,
    /// Files, by name.
    pub files: Vec<SpaceFile>,
    /// The search's value; matches come from every folder.
    pub query: Z,
    /// More folders or files exist than were read.
    pub more: bool,
    /// The first read is still loading.
    pub loading: bool,
    /// The read failed.
    pub error: Option<String>,
    /// Thumbnails are on for this device (0016 §6.5).
    pub thumbnails: bool,
    /// Making thumbnails is waiting or running.
    pub making: bool,
    /// The open dialog.
    pub dialog: Option<FilesDialog>,
    /// The thumbnail the page is asked to make.
    pub make: Option<ThumbMake>,
    /// How files are chosen here.
    pub picker: Picker,
    /// Files are being dragged over the window.
    pub dragging: bool,
}

/// One part of the Files path.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct FileCrumb {
    /// The folder.
    pub id: Ref,
    /// Its name.
    pub title: Z,
}

/// One folder tile.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct SpaceFolder {
    /// The folder.
    pub id: Ref,
    /// Its name.
    pub title: Z,
    /// Folders and files directly inside.
    pub items: usize,
    /// The folder it is in, in search results.
    pub place: Option<Z>,
    /// It has conflicting versions.
    pub conflict: bool,
}

/// What a file's name says it holds: the tile's icon only.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum FileKind {
    Image,
    Video,
    Audio,
    Text,
    Other,
}

/// One file tile.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct SpaceFile {
    /// The file.
    pub id: Ref,
    /// Its name.
    pub title: Z,
    /// Its content, to open or save; `None` when it has none.
    pub content: Option<Ref>,
    /// The content's size, for people.
    pub size: String,
    /// Its icon kind.
    pub kind: FileKind,
    /// Its stored thumbnail's route and size.
    pub thumb: Option<(Z, u64)>,
    /// It can be edited as text in the app.
    pub editable: bool,
    /// The folder it is in, in search results.
    pub place: Option<Z>,
    /// It has conflicting versions.
    pub conflict: bool,
}

/// A Files dialog.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FilesDialog {
    /// Name a new folder.
    NewFolder {
        /// The name input's value.
        name: Z,
    },
    /// Rename a folder or file.
    Rename {
        /// The folder or file.
        id: Ref,
        /// Its name now.
        title: Z,
        /// The name input's value.
        name: Z,
    },
    /// Choose where a folder or file goes.
    Move {
        /// The folder or file.
        id: Ref,
        /// Its name.
        title: Z,
        /// The folders it can go to, by path; the top level is offered too.
        to: Vec<FileCrumb>,
    },
    /// Write a new text file, or edit one.
    Text {
        /// The file being edited; `None` for a new one.
        id: Option<Ref>,
        /// The name input's value.
        name: Z,
        /// The text's value.
        text: Z,
        /// The largest text, in bytes.
        max: usize,
    },
}

/// A thumbnail for the page to make (0016 §6.4).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ThumbMake {
    /// The file.
    pub file: Ref,
    /// A video (else an image).
    pub video: bool,
    /// The content's route; read in ranges.
    pub src: Z,
    /// The content's type.
    pub mime: String,
    /// The content's size.
    pub size: u64,
    /// The longest side to draw, in pixels.
    pub edge: u32,
    /// The largest thumbnail accepted, in bytes.
    pub max: usize,
}

/// The Canvas space's board list (0016 §4).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Boards {
    /// The boards, by name.
    pub rows: Vec<BoardRow>,
    /// The name filter's value.
    pub query: Z,
    /// The new board name's value.
    pub name: Z,
    /// More boards exist than listed.
    pub more: bool,
    /// The first read is still loading.
    pub loading: bool,
    /// The read failed.
    pub error: Option<String>,
}

/// One board in the list.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct BoardRow {
    /// The board.
    pub id: Ref,
    /// Its name.
    pub title: Z,
    /// Its last change, `YYYY-MM-DD`.
    pub modified: String,
    /// Colour class.
    pub hue: String,
    /// It has conflicting versions.
    pub conflict: bool,
}

/// The open board.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Board {
    /// The board.
    pub id: Ref,
    /// Its name.
    pub title: Z,
    /// The rename input's value.
    pub name: Z,
    /// Its elements, back to front (later apps' elements are not drawn).
    pub elements: Vec<BoardElement>,
    /// Operations counted since it opened: the page drops its pending
    /// changes once this reaches them.
    pub ops: u64,
    /// Why it is read-only.
    pub read_only: Option<String>,
    /// Undo has something.
    pub undo: bool,
    /// Redo has something.
    pub redo: bool,
    /// Unsaved changes wait for the save.
    pub dirty: bool,
    /// The item picker's results, while it is open (Vault items only).
    pub picker: Option<Vec<Hit>>,
    /// The picker's query.
    pub query: Z,
    /// The view it was last left at on this device (0016 §4.8): x and y in
    /// pixels, zoom in thousandths.
    pub view: Option<[i32; 3]>,
}

/// The Tasks space (0016 §3).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Tasks {
    /// To do, Doing, Done.
    pub columns: Vec<TaskColumn>,
    /// The quick-add line's value.
    pub draft: Z,
    /// The title filter's value.
    pub query: Z,
    /// Colour filters: All, then each colour in use.
    pub chips: Vec<TaskChip>,
    /// More tasks exist than the board shows.
    pub more: bool,
    /// The first read is still loading.
    pub loading: bool,
    /// The read failed.
    pub error: Option<String>,
    /// The open details form.
    pub form: Option<TaskForm>,
}

/// One column.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TaskColumn {
    /// Its status.
    pub status: TaskStatus,
    /// Its name.
    pub label: String,
    /// Its cards, in order.
    pub cards: Vec<TaskCard>,
}

/// One card.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TaskCard {
    /// The task.
    pub id: Ref,
    /// Its title.
    pub title: Z,
    /// Its due date, `YYYY-MM-DD` (the page marks overdue and today).
    pub due: Option<String>,
    /// Its linked item.
    pub link: Option<TaskLink>,
    /// Its colour label (0–11).
    pub colour: Option<u8>,
    /// It has conflicting versions.
    pub conflict: bool,
    /// When it entered its column, ms since 1970 UTC (0016 §3.4).
    pub since: Option<i64>,
}

/// A linked Vault item: title and colour only.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TaskLink {
    /// The entry.
    pub id: Ref,
    /// Its title.
    pub title: Z,
    /// Colour class.
    pub hue: String,
}

/// A colour filter chip.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TaskChip {
    /// The colour (0–11), `None` for All.
    pub colour: Option<u8>,
    /// How many tasks it shows.
    pub count: usize,
    /// It is on.
    pub on: bool,
}

/// The task details form.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TaskForm {
    /// Title.
    pub title: Z,
    /// Details.
    pub notes: Z,
    /// Due date, `YYYY-MM-DD` or empty.
    pub due: String,
    /// Status.
    pub status: TaskStatus,
    /// The linked item.
    pub link: Option<TaskLink>,
    /// Its colour label (0–11).
    pub colour: Option<u8>,
    /// It is not saved yet.
    pub new: bool,
    /// The saved task's creation time, ms since 1970 UTC (0016 §3.4).
    pub created: Option<i64>,
    /// When it first entered Doing, when known.
    pub started: Option<i64>,
    /// When it entered its saved column, when known.
    pub since: Option<i64>,
    /// The saved status (`None` for a new task): what `since` is about.
    pub saved: Option<TaskStatus>,
}

/// The generator.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Generator {
    /// The value.
    pub value: Option<Z>,
    /// Mode.
    pub mode: GenMode,
    /// Length.
    pub length: u32,
    /// Words.
    pub words: u32,
    /// PIN digits.
    pub pin: u32,
    /// Toggles.
    pub flags: [bool; 8],
    /// Separator.
    pub separator: String,
    /// Excluded characters.
    pub exclude: Z,
    /// Entropy.
    pub bits: Option<f64>,
}

/// Sync.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Devices {
    /// A scanned code waits for its address.
    pub scanned: bool,
    /// The camera can scan.
    pub scan: bool,
    /// The open vault.
    pub vault: Option<VaultChoice>,
    /// An operation runs.
    pub busy: bool,
}

/// A trash row.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct TrashRow {
    /// The item.
    pub item: ItemRef,
    /// Name.
    pub name: Z,
    /// Colour class.
    pub hue: String,
    /// Monogram.
    pub initial: String,
    /// When deleted.
    pub deleted: String,
    /// Conflicted.
    pub conflict: bool,
}

/// Trash.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Trash {
    /// Clock warning.
    pub clock_anomaly: bool,
    /// Rows.
    pub items: Vec<TrashRow>,
    /// The first page has loaded.
    pub loaded: bool,
    /// Expired items.
    pub expired: usize,
    /// Pages.
    pub page: Option<PageNav>,
}

/// A conflicted record.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ConflictRow {
    /// Record ID.
    pub record: String,
    /// Name or kind.
    pub name: Z,
    /// Kind.
    pub kind: String,
    /// Versions.
    pub versions: usize,
}

/// Conflicts.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Conflicts {
    /// Rows.
    pub rows: Vec<ConflictRow>,
    /// The first page has loaded.
    pub loaded: bool,
    /// Pages.
    pub page: Option<PageNav>,
}

/// A comparison cell.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Cell {
    /// Empty text.
    Empty,
    /// Text.
    Text(Z),
    /// Not in this version.
    Missing,
    /// A protected value and its reveal.
    Masked(RevealKey, Option<Z>),
    /// The same protected value in every version (never shown).
    SameProtected,
}

/// A version's column head.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Head {
    /// Letter.
    pub label: String,
    /// Version ID.
    pub version: String,
    /// State.
    pub state: String,
    /// Modified.
    pub modified: String,
}

/// A conflict comparison.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Compare {
    /// Record ID.
    pub record: String,
    /// Lead text.
    pub lead: String,
    /// The versions look the same.
    pub identical: bool,
    /// Choosing needs a password.
    pub needs_password: bool,
    /// Kind label.
    pub kind: String,
    /// Column class.
    pub cols: String,
    /// Heads.
    pub heads: Vec<Head>,
    /// Differing rows: label, cells.
    pub diff: Vec<(Z, Vec<Cell>)>,
    /// Same rows: label, first cell.
    pub same: Vec<(Z, Cell)>,
}

/// A snapshot row.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Snapshot {
    /// Archive ID.
    pub id: String,
    /// Created.
    pub created: String,
    /// Kind.
    pub kind: String,
    /// Size text.
    pub size: String,
}

/// Snapshots.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Snapshots {
    /// Rows.
    pub rows: Vec<Snapshot>,
    /// Unreadable files.
    pub unreadable: u64,
    /// Size kept only by snapshots.
    pub kept: String,
    /// A typed path or name: its label.
    pub typed: Option<String>,
    /// Restore through the system picker.
    pub portal: bool,
}

/// Archives.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Archives {
    /// How files are chosen.
    pub picker: Picker,
}

/// Settings.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Settings {
    /// The pane.
    pub pane: Pane,
    /// Nested (has a back link).
    pub nested: bool,
    /// The pane's content.
    pub body: SettingsBody,
}

/// Settings panes.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum SettingsBody {
    Overview(Box<Overview>),
    General(Option<General>),
    Password(PasswordPane),
    Phrase(PhrasePane),
    Rotation(Guidance),
    Verify,
    Storage(Result<Storage, String>),
    About(About),
}

/// The settings home.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Overview {
    /// Theme name.
    pub theme: String,
    /// Only idle locking works.
    pub idle_only: bool,
    /// Protection detail.
    pub detail: String,
    /// Level label.
    pub level: String,
    /// Level tone.
    pub tone: String,
    /// The quick-unlock row's line.
    pub quick: String,
    /// The open vault: file, place.
    pub file: Option<(Z, Z)>,
    /// Folder for new vaults.
    pub folder: Z,
    /// The folder can be changed through the picker.
    pub folder_change: bool,
    /// Files thumbnails are on for this device (0016 §6.5).
    pub thumbnails: bool,
    /// Screenshots are allowed on this device (Android, 0008 §3).
    pub screenshots: bool,
}

/// Name and retention.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct General {
    /// Name.
    pub name: Z,
    /// Description.
    pub description: Z,
    /// History depth.
    pub history_depth: String,
    /// Trash days.
    pub trash_days: String,
}

/// The live rating of a new master password (0010 §4.2, plan 0072): its
/// label and estimated bits, never the password.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct StrengthMeter {
    /// "Weak", "Fair", "Strong" or "Very strong".
    pub label: String,
    /// Whole estimated bits.
    pub bits: u32,
    /// The estimator rated only the first 100 characters, so `bits` is a
    /// floor, shown as "N+ bits" (0010 §3.2, §4.2).
    pub partial: bool,
    /// 0 (weak) to 3 (very strong).
    pub level: u8,
}

/// Password guidance.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Guidance {
    /// The password is fair.
    pub fair: bool,
    /// The live rating of the new master password.
    pub meter: Option<StrengthMeter>,
    /// The suggestion.
    pub suggestion: Option<Z>,
}

/// Password and quick unlock.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct PasswordPane {
    /// Quick unlock is available.
    pub quick_available: bool,
    /// The enrolled policy.
    pub policy: Option<QuickPolicy>,
    /// Autofill is available.
    pub autofill: bool,
    /// Guidance.
    pub guidance: Guidance,
}

/// The recovery phrase pane.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct PhrasePane {
    /// The shown phrase: words, confirmed, positions.
    pub shown: Option<(Vec<Z>, bool, [usize; 3])>,
}

/// Storage.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Storage {
    /// File size.
    pub file: String,
    /// Free space inside.
    pub free: String,
    /// Kept by snapshots.
    pub snapshots: String,
    /// Free on the device.
    pub disk: String,
    /// Nothing to compact.
    pub empty: bool,
}

/// About this vault.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct About {
    /// Entries, groups, trash, conflicts.
    pub overview: Option<[usize; 4]>,
    /// Vault ID, key generation, format, KDF text.
    pub header: Option<(String, u32, u32, String)>,
    /// App version.
    pub version: String,
}

/// An autofill candidate.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Candidate {
    /// Its key.
    pub key: Ref,
    /// Colour class.
    pub hue: String,
    /// Monogram.
    pub initial: String,
    /// Title.
    pub title: Z,
    /// Username.
    pub username: Z,
    /// Conflicted.
    pub conflicted: bool,
}

/// Autofill.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Autofill {
    /// The request: who receives the values.
    pub label: Option<Z>,
    /// Candidates.
    pub candidates: Vec<Candidate>,
    /// The first page has loaded.
    pub loaded: bool,
    /// Pages.
    pub page: Option<PageNav>,
    /// An app request: package, signers.
    pub app: Option<(String, String)>,
    /// The link search query.
    pub query: Z,
    /// Link results: entry, title.
    pub results: Vec<(Ref, Z)>,
    /// Their pages.
    pub link_page: Option<PageNav>,
}
