// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the page asks the backend to do. Each variant maps to one existing
//! controller call; references name the handles the frame showed.
use crate::{Ref, Z};
use serde::{Deserialize, Serialize};

/// One bounded input. Values move to protected Rust storage on every
/// keystroke.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Field {
    /// A locked-screen input.
    Locked(LockedField),
    /// An unlocked workspace input.
    Ws(WsField),
    /// The LAN prompt's secret (password or recovery words).
    LanSecret {
        /// The prompt it answers.
        question: u64,
    },
}

/// Locked-screen inputs (`controller::InputField`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)] // Same names as controller::InputField.
pub enum LockedField {
    Path,
    Name,
    Password,
    Repeat,
    Phrase,
    Word0,
    Word1,
    Word2,
    LanCode,
    LanEndpoint,
}

/// Workspace inputs (`workspace::WsField`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)] // Same names as workspace::WsField.
pub enum WsField {
    Query,
    Command,
    Title,
    TypeHint,
    Notes,
    FieldName(u16),
    FieldValue(u16),
    Replacement(u16),
    NewFieldName,
    Start,
    GroupName,
    Path,
    Password,
    NewPassword,
    Repeat,
    Word(u8),
    GenLength,
    GenWords,
    GenSeparator,
    GenExclude,
    VaultName,
    Description,
    HistoryDepth,
    TrashDays,
    AttachMime,
    AttachName,
    Confirmation,
    LanCode,
    LanEndpoint,
    TotpInput,
    CaptureName,
    TaskNew,
    TaskQuery,
    TaskTitle,
    TaskNotes,
    TaskDue,
    BoardName,
    BoardQuery,
    FileQuery,
    FolderName,
    FileName,
    FileText,
    NoteQuery,
    NoteTitle,
    NoteText,
    PdfQuery,
}

impl WsField {
    /// The input's DOM id.
    pub fn dom_id(self) -> String {
        match self {
            Self::Query => "ws-query".into(),
            Self::Command => "palette-input".into(),
            Self::Title => "ws-title".into(),
            Self::TypeHint => "ws-type".into(),
            Self::Notes => "ws-notes".into(),
            Self::FieldName(i) => format!("ws-field-name-{i}"),
            Self::FieldValue(i) => format!("ws-field-value-{i}"),
            Self::Replacement(i) => format!("ws-replacement-{i}"),
            Self::NewFieldName => "ws-new-field".into(),
            Self::Start => "ws-start".into(),
            Self::GroupName => "ws-group-name".into(),
            Self::Path => "ws-path".into(),
            Self::Password => "ws-password".into(),
            Self::NewPassword => "ws-new-password".into(),
            Self::Repeat => "ws-repeat".into(),
            Self::Word(i) => format!("ws-word-{i}"),
            Self::GenLength => "ws-gen-length".into(),
            Self::GenWords => "ws-gen-words".into(),
            Self::GenSeparator => "ws-gen-separator".into(),
            Self::GenExclude => "ws-gen-exclude".into(),
            Self::VaultName => "ws-vault-name".into(),
            Self::Description => "ws-description".into(),
            Self::HistoryDepth => "ws-history-depth".into(),
            Self::TrashDays => "ws-trash-days".into(),
            Self::AttachMime => "ws-attach-mime".into(),
            Self::AttachName => "ws-attach-name".into(),
            Self::Confirmation => "ws-confirmation".into(),
            Self::LanCode => "ws-lan-code".into(),
            Self::LanEndpoint => "ws-lan-endpoint".into(),
            Self::TotpInput => "ws-totp-input".into(),
            Self::CaptureName => "ws-capture-name".into(),
            Self::TaskNew => "task-new".into(),
            Self::TaskQuery => "task-query".into(),
            Self::TaskTitle => "task-title".into(),
            Self::TaskNotes => "task-notes".into(),
            Self::TaskDue => "task-due".into(),
            Self::BoardName => "board-name".into(),
            Self::BoardQuery => "board-query".into(),
            Self::FileQuery => "file-query".into(),
            Self::FolderName => "folder-name".into(),
            Self::FileName => "file-name".into(),
            Self::FileText => "file-text".into(),
            Self::NoteQuery => "note-query".into(),
            Self::NoteTitle => "note-title".into(),
            Self::NoteText => "note-text".into(),
            Self::PdfQuery => "pdf-query".into(),
        }
    }

    /// Its length bound in characters (`maxlength`).
    pub fn limit(self, multiline: bool) -> usize {
        match self {
            Self::Query
            | Self::Command
            | Self::TaskQuery
            | Self::BoardQuery
            | Self::FileQuery
            | Self::NoteQuery
            | Self::PdfQuery => QUERY_MAX,
            Self::Path => PATH_MAX,
            Self::Notes | Self::Replacement(_) | Self::TotpInput | Self::TaskNotes => MULTI_MAX,
            Self::FileText | Self::NoteText => FILE_TEXT_MAX,
            Self::FieldValue(_) if multiline => MULTI_MAX,
            _ => LINE_MAX,
        }
    }
}

/// A Files text file's bound in bytes (files::TEXT_MAX): the request's
/// secret bound.
pub const FILE_TEXT_MAX: usize = crate::MAX_SECRET;
/// A note's text bound in bytes (notes::TEXT_MAX, 0016 §7.5).
pub const NOTE_TEXT_MAX: usize = crate::MAX_SECRET;
/// Query bound (workspace::QUERY_MAX).
pub const QUERY_MAX: usize = 256;
/// Path bound (workspace::PATH_MAX).
pub const PATH_MAX: usize = 4096;
/// Single-line bound (workspace::LINE_MAX).
pub const LINE_MAX: usize = 1024;
/// Multi-line bound in characters (workspace::MULTI_MAX).
pub const MULTI_MAX: usize = 8 * 1024;

/// Window operations from the desktop title bar.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum WindowOp {
    /// Start moving the window with the pressed button.
    Drag,
    /// Maximize or restore.
    ToggleMaximize,
    /// Minimize.
    Minimize,
    /// Close.
    Close,
    /// Start resizing from an edge or corner.
    Resize(Edge),
    /// Window full screen (video), on or off.
    Fullscreen(bool),
}

/// A window edge or corner.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Edge {
    N,
    S,
    E,
    W,
    Ne,
    Nw,
    Se,
    Sw,
}

/// An entry or group.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ItemRef {
    /// An entry.
    Entry(Ref),
    /// A group.
    Group(Ref),
}

/// Settings panes (`workspace::Pane`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Pane {
    Overview,
    General,
    Password,
    Phrase,
    Rotation,
    Verify,
    Storage,
    About,
}

/// A screen to go to (`workspace::Screen`, handles as references).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Screen {
    Browse(Option<Ref>),
    Recovered,
    Search,
    Entry(Ref),
    Move(ItemRef, Option<Ref>),
    Trash,
    History(Ref),
    HistoryVersion(Ref, String),
    Conflicts,
    ConflictRecord(String),
    Attachments(Ref),
    Generator,
    Snapshots,
    Archives,
    Devices,
    Settings(Pane),
    Autofill,
    More,
    Kind(String),
    /// The Tasks space's board (0016 §3).
    Tasks,
    /// The Canvas space's board list (0016 §4).
    Boards,
    /// One board.
    Board(Ref),
    /// The Files space: a folder, `None` the top level (0016 §6).
    Files(Option<Ref>),
    /// The Notes space's cards (0016 §7).
    Notes,
    /// One note; `None` a new one.
    Note(Option<Ref>),
}

/// A board element's kind (0016 §4.2).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum ElementKind {
    Pen,
    Rect,
    Ellipse,
    Diamond,
    Line,
    Arrow,
    Text,
    Item,
}

/// A Vault item on a board: title and colour only (0016 §4.7). In an
/// operation only `entry` counts.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
pub struct BoardChip {
    /// The entry; `None` when it is missing or in the trash.
    pub entry: Option<Ref>,
    /// Its title, or empty.
    #[serde(default)]
    pub title: Z,
    /// Colour class.
    #[serde(default)]
    pub hue: String,
}

/// One board element (0016 §4.2). `geom` is `[x, y, w, h]` for a box,
/// `[x1, y1, x2, y2]` for a line or arrow, `[x, y, 0, 0]` for text and
/// chips; a stroke's points are `x, y` pairs, absolute.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
pub struct BoardElement {
    /// Unique in the board, 1 or more.
    pub id: u32,
    /// Its kind.
    pub kind: ElementKind,
    /// Colour 0–7.
    pub stroke: u8,
    /// 0 none, 1–8 a tint.
    pub fill: u8,
    /// 1–3.
    pub width: u8,
    /// See the type.
    pub geom: [i32; 4],
    /// A stroke's points.
    #[serde(default)]
    pub points: Vec<i32>,
    /// A text's size, 1–3.
    #[serde(default)]
    pub size: u8,
    /// A text's text.
    #[serde(default)]
    pub text: Z,
    /// A chip's item.
    #[serde(default)]
    pub chip: Option<BoardChip>,
}

/// A change to the open board (0016 §4.4).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum BoardOp {
    /// Add an element on top.
    Add(BoardElement),
    /// Replace an element (same id and kind).
    Replace(BoardElement),
    /// Move elements by an offset.
    Move(Vec<u32>, i32, i32),
    /// Restyle elements: stroke, fill, width.
    Style(Vec<u32>, Option<u8>, Option<u8>, Option<u8>),
    /// Remove elements.
    Remove(Vec<u32>),
    /// Remove everything.
    Clear,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
}

/// The app's spaces (0016 §1).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Space {
    /// Passwords and every other item.
    #[default]
    Vault,
    /// The Kanban task board.
    Tasks,
    /// Whiteboards.
    Canvas,
    /// Folders and files.
    Files,
    /// Plain-text notes.
    Notes,
}

impl Space {
    /// Every space, in menu order.
    pub const ALL: [Self; 5] = [
        Self::Vault,
        Self::Tasks,
        Self::Canvas,
        Self::Files,
        Self::Notes,
    ];
    /// Its name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Vault => "Vault",
            Self::Tasks => "Tasks",
            Self::Canvas => "Canvas",
            Self::Files => "Files",
            Self::Notes => "Notes",
        }
    }
}

/// A task's column (0016 §3.1).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// Not started.
    Todo,
    /// In progress.
    Doing,
    /// Finished.
    Done,
}

/// What a reveal shows (`workspace::RevealKey`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum RevealKey {
    /// A current field.
    Field(Ref),
    /// A retained version's field: version ID, field ID reference.
    History(String, Ref),
    /// A conflicting version's field: record ID, version ID, field ID reference.
    Conflict(String, String, Ref),
    /// A protected replacement in the entry form.
    Replacement(u16),
    /// The generator's value.
    Generated,
    /// A TOTP field's current code.
    Totp(Ref),
    /// A Wi‑Fi entry's join QR.
    WifiJoin(Ref),
}

/// What a copy sends to the OS clipboard (`workspace::CopyKey`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CopyKey {
    /// Entry, field.
    Field(Ref, Ref),
    /// Entry, TOTP field.
    Totp(Ref, Ref),
    /// The generator's value.
    Generated,
    /// An entry's notes.
    Notes(Ref),
}

/// Item types (`editor::ItemType`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum ItemType {
    Login,
    Card,
    Wifi,
    Note,
    Other,
}

/// Field kinds (`qv_core::FieldKind`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum FieldKind {
    Text,
    Secret,
    Url,
    Email,
    Totp,
    Multiline,
    Date,
    Other,
}

/// Generator modes.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum GenMode {
    Characters,
    Words,
    Pin,
}

/// Generator toggles.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum GenFlag {
    Lower,
    Upper,
    Digits,
    Symbols,
    Ambiguous,
    Each,
    Capitalize,
    AppendDigit,
}

/// Quick-unlock policies.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum QuickPolicy {
    /// Fingerprint.
    Class3,
    /// Screen-lock PIN or pattern.
    DeviceCredential,
}

/// Unlocked actions (`workspace::WsAction`), handles as references.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)] // Same meaning as workspace::WsAction.
pub enum WsAct {
    Search,
    Reveal(RevealKey),
    Hide,
    Copy(CopyKey),
    NewEntry(Ref),
    EditEntry(Ref),
    StartAs(Option<ItemType>),
    SetType(ItemType),
    SetGroup(Ref),
    SetHue(Option<u8>),
    AddField(Option<FieldKind>),
    /// A suggested name, by its index in the form's `common` list.
    AddNamedField(u8),
    MoveField(u16, bool),
    UndoRemoveField,
    UseGenerated(u16),
    LoadSaved(u16),
    /// Row index and the fill's serial.
    Filled(u16, u32),
    RemoveField(u16),
    ToggleProtect(u16),
    GenerateInto(u16),
    SaveEntry,
    NewGroup(Ref),
    RenameGroup(Ref),
    SaveGroup,
    MoveTo(ItemRef, Ref),
    Delete(ItemRef),
    Restore(ItemRef),
    TrashMany(Vec<Ref>),
    RestoreMany(Vec<Ref>),
    MoveMany(Vec<Ref>, Ref),
    ColourMany(Vec<Ref>, Option<u8>),
    Preview(Ref),
    LoadPreview(Ref),
    PreviewStep(i8),
    ClosePreview,
    /// List a folder of the open archive (plan 0089).
    ArchiveFolder(Ref, u32),
    /// Open a file of the open archive.
    ArchiveOpen(Ref, u32),
    /// Back from an archive's file to its listing.
    ArchiveBack,
    /// Add the open archive's folders and files to Files.
    ArchiveToFiles(Ref),
    EmptyTrash,
    PurgeExpired,
    RestoreHistory(Ref, String, bool),
    PurgeHistory(Ref),
    Resolve(String, String),
    RestoreSnapshot(String),
    ExportArchive(bool),
    MergeArchive,
    AddAttachment(Ref),
    SaveAttachment(Ref),
    RemoveAttachment(Ref),
    GenMode(GenMode),
    GenToggle(GenFlag),
    Generate,
    SuggestPassword,
    SaveGeneratorDefaults,
    SaveSettings,
    ChangePassword,
    EnrollQuick(QuickPolicy),
    DisableQuick,
    AutofillFill(Ref),
    AutofillCancel,
    AutofillLink(Ref),
    OpenAutofillSettings,
    Screenshots(bool),
    DeleteOldSnapshots,
    DeleteSnapshot(String),
    DeleteAllSnapshots,
    Compact,
    ShowPhrase,
    ConfirmWords,
    HidePhrase,
    BeginRotation,
    Verify,
    LanOffer,
    LanSync,
    Answer(bool),
    KeepSnapshots(bool),
    Dismiss,
    RatePassword,
    TotpOpen(Option<u16>),
    TotpCheck,
    PdfFind,
    TotpOptions(TotpOptions),
    TotpAdd,
    TotpClose,
    CaptureOpen(Ref, CaptureKind),
    CaptureMode(CaptureKind),
    CaptureRetake,
    CaptureSave,
    CaptureClose,
    TaskAdd,
    TaskMove(Ref, TaskStatus),
    TaskToggle(Ref),
    TaskOpen(Ref),
    TaskSetStatus(TaskStatus),
    TaskUnlink,
    TaskSave,
    TaskFilter(Option<u8>),
    TaskColour(Ref, Option<u8>),
    TaskSetColour(Option<u8>),
    TaskForEntry(Ref),
    TaskDelete,
    /// Move the Done tasks shown to the trash (0016 §3.3).
    TaskClearDone,
    /// A copy of a task in a column (0016 §3.3).
    TaskDuplicate(Ref, TaskStatus),
    BoardNew,
    BoardRename,
    Board(BoardOp),
    /// The open board's view once it stays still (0016 §4.8): x and y in
    /// pixels, zoom in thousandths.
    BoardView([i32; 3]),
    /// A new folder in the shown folder (0016 §6.3).
    FolderNew,
    /// Add the chosen file (Android, a typed path) to a folder.
    FileAdd(Option<Ref>),
    FileRename(Ref),
    /// Move a folder or file into a folder, `None` the top level.
    FileMove(Ref, Option<Ref>),
    FileDelete(Ref),
    FileDialog(Option<FileDialog>),
    /// Make the shown folder's missing thumbnails (0016 §6.4).
    FileThumbs,
    /// The page could not make this file's thumbnail.
    FileThumbFailed(Ref),
    /// Save the text dialog.
    FileTextSave,
    /// Take a photo or record into a new file in a folder (`None`: the top
    /// level).
    FileCapture(Option<Ref>, CaptureKind),
    /// Open a new note (0016 §7.3).
    NoteNew,
    /// Pin or unpin a note from its card.
    NotePin(Ref, bool),
    /// Set a note's colour from its card.
    NoteColour(Ref, Option<u8>),
    /// Pin or unpin the open note.
    NoteEditPin(bool),
    /// Set the open note's colour.
    NoteEditColour(Option<u8>),
    /// Move the open note to the trash, or discard a new one.
    NoteEditDelete,
    /// Save the open note now.
    NoteSaveNow,
}

/// A Files dialog (0016 §6.3).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum FileDialog {
    /// Name a new folder.
    NewFolder,
    /// Rename a folder or file.
    Rename(Ref),
    /// Choose where a folder or file goes.
    Move(Ref),
    /// Write a new text file, or edit this one.
    Text(Option<Ref>),
}

/// What an in-app capture takes (0009 §1.9, plan 0075).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CaptureKind {
    /// A JPEG photo (the camera).
    Photo,
    /// An MP4 video (camera and microphone).
    Video,
    /// MP4 audio (the microphone).
    Audio,
}

/// A two-factor code's hash (`qv_core::OtpAlgorithm`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum OtpHash {
    Sha1,
    Sha256,
    Sha512,
}

/// Settings for a two-factor setup key (plan 0073).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct TotpOptions {
    /// 6–8.
    pub digits: u8,
    /// 30 or 60 seconds.
    pub period: u32,
    /// The hash.
    pub hash: OtpHash,
}

/// Locked-screen actions (`controller::Action`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)] // Same meaning as controller::Action.
pub enum Action {
    SuggestPassword,
    Create,
    ConfirmWeak,
    Unlock,
    ImportVault,
    QuickUnlock,
    Recover,
    RecoverPassword,
    ConfirmPhrase,
    SkipPhrase,
    AdoptBaseline,
    ConfirmRotation,
    InstallRotation,
    CancelRotation,
    ResumeComplete,
    ResumeRollback,
    JoinDevice,
}

/// The consent a locked action carries.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Consent {
    /// The controller's recorded consent (`Controller::consent`).
    Recorded,
    /// Given in this action.
    Given(bool),
}

/// Locked-screen workflows (`controller::Mode`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Mode {
    Unlock,
    Import,
    Create,
    Recover,
    Join,
}

/// Where switching vaults leads.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SwitchTo {
    /// A listed vault.
    Vault(Ref),
    /// A locked-screen workflow.
    Mode(Mode),
}

/// What a QR scan is for.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum QrTarget {
    /// Join as a new device.
    NewDevice,
    /// Sync with the open vault.
    Sync,
    /// Set up a two-factor code.
    Totp,
}

/// Desktop file choices through the system picker.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    /// Open a vault file (lists and selects it).
    Vault,
    /// The folder for new vaults.
    Folder,
    /// Where to save one new vault.
    NewVault,
    /// A file to add as an attachment, then add it to this entry.
    AddAttachment(Ref),
    /// Where to save an attachment, then save it.
    SaveAttachment(Ref),
    /// Where to save a file of the open archive, then save it (plan 0089).
    SaveArchiveFile(Ref, u32),
    /// Where to restore a snapshot, then restore it.
    RestoreSnapshot(String),
    /// A folder to export an archive into (with the password slot or not).
    ExportArchive(bool),
    /// An archive to merge.
    MergeArchive,
    /// A file to add to a Files folder (`None`: the top level), then add it.
    AddFile(Option<Ref>),
}

/// Android document choices.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum AndroidPick {
    /// Any file to read (attachments).
    Open,
    /// Where to write a file (attachments).
    Create,
    /// An archive to read.
    ArchiveOpen,
    /// Where to write an archive.
    ArchiveCreate,
    /// Several files to read (Files).
    OpenMany,
    /// Where to save a copy of this attachment, named as it is.
    SaveCopy(Ref),
    /// Where to save a copy of a file of the open archive (plan 0089).
    SaveArchiveFile(Ref, u32),
}

/// Popovers whose content the backend reads, so their open state lives in
/// Rust like the page reads they own.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum UiOp {
    /// The command bar, open or closed.
    Palette(bool),
    /// A list row's copy menu (record ID), or none.
    CopyMenu(Option<String>),
    /// A list row's context menu (record ID), or none.
    RowMenu(Option<String>),
    /// The list head's group menu.
    GroupMenu(bool),
    /// The selection bar's popover.
    BarPop(Option<BarPop>),
    /// The editor's popover.
    EditorPop(Option<EditorPop>),
    /// The board's item picker (0016 §4.7), open or closed.
    ItemPicker(bool),
}

/// The selection bar's popovers.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum BarPop {
    /// Colour swatches.
    Colour,
    /// Move to a group.
    Move,
}

/// The editor's popovers; one at a time.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum EditorPop {
    Colour,
    Type,
    Group,
    Field(u16),
    Kind,
    Gen(u16),
}

/// Every typed action.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Act {
    /// Lock now.
    Lock,
    /// Set the theme (`dark`, `light`, `system`).
    Theme(String),
    /// A locked-screen action.
    Perform(Action, Consent),
    /// Acknowledge reduced protection, then run the gated action if any
    /// (with the recorded consent).
    AcknowledgeProtection(Option<Action>),
    /// The quick-unlock button was pressed (before its gated action).
    QuickStarted,
    /// Rate the new master password; sent once typing pauses (plan 0072).
    RatePassword,
    /// Choose a locked-screen workflow.
    SelectMode(Mode),
    /// Choose a listed vault (clears a typed path first).
    SelectVault(Ref),
    /// Remove a missing vault from the list.
    ForgetVault(Ref),
    /// Accept or decline the private-import acknowledgement.
    ImportAck(bool),
    /// Lock and switch to another vault or workflow.
    SwitchVault(SwitchTo),
    /// Lock, then open a vault file through the picker.
    SwitchToFile,
    /// A system file picker.
    Pick(Pick),
    /// An Android document picker.
    AndroidPick(AndroidPick),
    /// Go to a screen.
    Go(Screen),
    /// Select a list row (keeps a form open).
    Select(Screen),
    /// Back.
    Back,
    /// An unlocked action.
    Ws(WsAct),
    /// A list row's quick copy: its username (`false`) or password.
    QuickCopy(Ref, bool),
    /// Set or end the multi-selection (record IDs).
    Selection(Option<Vec<String>>),
    /// Start a QR scan.
    RequestQr(QrTarget),
    /// Cancel a QR scan.
    CancelQr,
    /// Answer the LAN prompt.
    LanAnswer(u64, bool),
    /// Cancel the LAN operation.
    LanCancel,
    /// Keep the LAN receipt open.
    LanKeep,
    /// Close the LAN receipt.
    LanDismiss,
    /// Close the receipt and open the conflicts.
    LanResolve,
    /// Open a changed entry from the receipt.
    LanOpen(Ref),
    /// A popover whose content Rust reads.
    Ui(UiOp),
    /// Validation builds only: a synthetic flow's report.
    Fixture(String),
    /// Switch to a space's home (0016 §2).
    Space(Space),
    /// Turn Files thumbnails on or off on this device (0016 §6.5).
    Thumbnails(bool),
}
