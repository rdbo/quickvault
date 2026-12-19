// SPDX-License-Identifier: AGPL-3.0-or-later

//! Unlocked screens: navigation, bounded protected inputs, typed actions,
//! confirmations, reveal and clipboard holds. Every action is checked here
//! against the current form epoch and screen before any core call; core
//! handles never leave Rust, and late worker results are dropped after a lock.
use crate::controller::{AppError, Controller, FormEpoch, Phase, State, Worker};
use qv_core::{
    AttachmentHandle, CancelToken, CoreError, DeletionTarget, EntryDraft, EntryHandle, FieldHandle,
    FieldId, FieldKind, Generated, GroupDraft, GroupHandle, ItemHandle, RecoveryPhrase,
    SecretBytes, Session, SettingsDraft,
};
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};
use zeroize::{Zeroize, Zeroizing};

/// Protected values are visible for at most this long after a reveal (0008 §4.3).
pub const REVEAL_FOR: Duration = Duration::from_secs(30);
/// Clipboard holds expire after this long when still owned (0008 §3).
pub const CLIPBOARD_FOR: Duration = Duration::from_secs(20);
// The toast's countdown bar has one CSS width class per second (`.drain0`–
// `.drain19` in app.css, plan 0062).
const _: () = assert!(CLIPBOARD_FOR.as_secs() == 20);
/// The inactivity lock (0009 §1.8; 5 minutes since plan 0069, owner). On
/// Android it is also the background expiry limit (0008 §1.4).
pub const IDLE: Duration = Duration::from_secs(300);
/// Inactivity limit while a recovery phrase is displayed (plan 0031 decision 5).
pub const PHRASE_IDLE: Duration = Duration::from_secs(300);
/// Inactivity limit while a system file picker is open (0009 §1.8).
pub const PICKER_IDLE: Duration = Duration::from_secs(300);
// The phrase and picker limits never shorten the ordinary one.
const _: () =
    assert!(PHRASE_IDLE.as_secs() >= IDLE.as_secs() && PICKER_IDLE.as_secs() >= IDLE.as_secs());
/// Copy feedback without touching the clipboard (plan 0069).
pub(crate) const NOTHING_TO_COPY: &str = "Nothing to copy: this field is empty.";
pub(crate) const NO_NOTES: &str = "Nothing to copy: this item has no notes.";
/// Enrolling past the device's limit of quick-unlock vaults (plan 0074).
pub(crate) const QUICK_LIMIT: &str = "Fingerprint unlock is on for 16 vaults on this phone, the most it keeps. Turn it off in one of their Settings first.";
/// The hold ended because something else was copied (0008 §3 replacement).
pub(crate) const CLIPBOARD_REPLACED: &str =
    "The clipboard now holds something else, so QuickVault left it alone.";
/// Single-line input bound, in UTF-8 bytes (plan 0031 decision 4).
pub const LINE_MAX: usize = 1024;
/// Multi-line notes and protected value bound, below the 64 KiB IPC ingress
/// limit even with six-fold JSON control-character escaping.
pub const MULTI_MAX: usize = 8 * 1024;
/// Search query bound.
pub const QUERY_MAX: usize = 256;
/// Local path bound.
pub const PATH_MAX: usize = 4096;
/// Bounded back stack.
const BACK_MAX: usize = 32;
/// How long a notice toast stays (plan 0068): long enough to read it, about
/// 12 characters a second, between 4 and 12 seconds; at least 8 with Undo.
/// Errors stay until dismissed.
pub(crate) fn notice_for(text: &str, undo: bool) -> Duration {
    let read = (text.chars().count() as u64 / 12).clamp(4, 12);
    Duration::from_secs(if undo { read.max(8) } else { read })
}

/// The unlocked screen authorized by Rust state.
#[derive(Clone, PartialEq)]
pub enum Screen {
    /// A group's children; `None` is the root.
    Browse(Option<GroupHandle>),
    /// Entries whose group is missing (0003 §4.1).
    Recovered,
    /// Search over non-protected data.
    Search,
    /// One entry.
    Entry(EntryHandle),
    /// The entry form.
    EditEntry,
    /// The group form.
    EditGroup,
    /// Choose a destination group for a move.
    Move(ItemHandle, Option<GroupHandle>),
    /// Trash.
    Trash,
    /// An entry's retained history.
    History(EntryHandle),
    /// One retained version, by full version ID.
    HistoryVersion(EntryHandle, String),
    /// All conflicted records.
    Conflicts,
    /// One conflicted record, by full record ID.
    ConflictRecord(String),
    /// An entry's attachments.
    Attachments(EntryHandle),
    /// Password generator.
    Generator,
    /// Local snapshots.
    Snapshots,
    /// Archive export and merge.
    Archives,
    /// LAN sync with one-use codes (0013, 0014).
    Devices,
    /// Settings.
    Settings(Pane),
    /// Choose a login for the bound autofill request.
    Autofill,
    /// The narrow layout's list of sections that have no bottom tab.
    More,
    /// Every entry of one type hint (lower-cased), as a list (plan 0040 R6).
    Kind(Zeroizing<String>),
    /// The Tasks space's board (0016 §3).
    Tasks,
    /// A task's details form, over the board or the item it was added from.
    TaskEdit,
    /// The Canvas space's board list (0016 §4).
    Boards,
    /// One board, open for drawing.
    Board(EntryHandle),
    /// The Files space: a folder's contents, `None` the top level (0016 §6).
    Files(Option<EntryHandle>),
    /// The Notes space's cards (0016 §7).
    Notes,
    /// One note, open for editing; `None` a new one not stored yet.
    Note(Option<EntryHandle>),
}
/// Desktop keyboard shortcuts; each runs an action the screens already offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    /// Ctrl+F: open Search.
    Search,
    /// Ctrl+N: a new entry in the listed group.
    NewEntry,
    /// Ctrl+L: lock.
    Lock,
    /// Ctrl+S: save the open entry or group form.
    Save,
    /// Escape: cancel a pending question, else go back.
    Escape,
}
impl Shortcut {
    /// Map a key name (as the webview reports it) and the Ctrl state.
    pub fn from_key(key: &str, ctrl: bool) -> Option<Self> {
        match (key, ctrl) {
            ("Escape", false) => Some(Self::Escape),
            ("f" | "F", true) => Some(Self::Search),
            ("n" | "N", true) => Some(Self::NewEntry),
            ("l" | "L", true) => Some(Self::Lock),
            ("s" | "S", true) => Some(Self::Save),
            _ => None,
        }
    }
}
impl Screen {
    /// A list the three-pane layout shows beside a detail screen.
    pub fn is_list(&self) -> bool {
        matches!(
            self,
            Self::Browse(_) | Self::Search | Self::Recovered | Self::Kind(_)
        )
    }
    /// A vault screen shown in the detail pane, next to its list.
    pub fn is_vault_detail(&self) -> bool {
        matches!(
            self,
            Self::Entry(_)
                | Self::EditEntry
                | Self::EditGroup
                | Self::Move(..)
                | Self::History(_)
                | Self::HistoryVersion(..)
                | Self::Attachments(_)
        )
    }
    /// A form whose unsaved input a list selection must not discard.
    pub fn is_form(&self) -> bool {
        matches!(
            self,
            Self::EditEntry | Self::EditGroup | Self::Move(..) | Self::TaskEdit
        )
    }
}
// Variant names only: no handle, ID or vault text reaches debug output.
impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Browse(_) => "Browse",
            Self::Recovered => "Recovered",
            Self::Search => "Search",
            Self::Entry(_) => "Entry",
            Self::EditEntry => "EditEntry",
            Self::EditGroup => "EditGroup",
            Self::Move(..) => "Move",
            Self::Trash => "Trash",
            Self::History(_) => "History",
            Self::HistoryVersion(..) => "HistoryVersion",
            Self::Conflicts => "Conflicts",
            Self::ConflictRecord(_) => "ConflictRecord",
            Self::Attachments(_) => "Files",
            Self::Generator => "Generator",
            Self::Snapshots => "Snapshots",
            Self::Archives => "Archives",
            Self::Devices => "Devices",
            Self::Settings(_) => "Settings",
            Self::Autofill => "Autofill",
            Self::More => "More",
            Self::Kind(_) => "Kind",
            Self::Tasks => "Tasks",
            Self::TaskEdit => "TaskEdit",
            Self::Boards => "Boards",
            Self::Board(_) => "Board",
            Self::Files(_) => "FilesSpace",
            Self::Notes => "Notes",
            Self::Note(_) => "Note",
        })
    }
}
/// Settings panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// The settings home: grouped rows leading to the other panes.
    Overview,
    /// Vault name, description and retention.
    General,
    /// Change the master password.
    Password,
    /// Redisplay the recovery phrase after reauthentication.
    Phrase,
    /// Key rotation.
    Rotation,
    /// Integrity verification.
    Verify,
    /// Vault file size, free space and compaction (plan 0060).
    Storage,
    /// Unverified header and vault overview.
    About,
}
/// One bounded input. Values are protected immediately; none is kept in a
/// frontend string cache.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WsField {
    /// Search query.
    Query,
    /// The command bar's query (plan 0040 R7); same bound as `Query`.
    Command,
    /// Entry title.
    Title,
    /// Entry type hint.
    TypeHint,
    /// Entry notes.
    Notes,
    /// A field name in the entry form.
    FieldName(u16),
    /// An unprotected field value in the entry form.
    FieldValue(u16),
    /// A protected replacement in the entry form; blank means unchanged.
    Replacement(u16),
    /// Name for a new field.
    NewFieldName,
    /// The new item's start box (protected: people paste card numbers).
    Start,
    /// Group name.
    GroupName,
    /// Local path (Linux) or file name (Android private vaults).
    Path,
    /// Current master password (reauthentication).
    Password,
    /// New master password.
    NewPassword,
    /// New password confirmation.
    Repeat,
    /// A requested recovery word.
    Word(u8),
    /// Generator length (characters or PIN digits).
    GenLength,
    /// Generator word count.
    GenWords,
    /// Generator separator.
    GenSeparator,
    /// Generator excluded characters.
    GenExclude,
    /// Vault name.
    VaultName,
    /// Vault description.
    Description,
    /// History depth.
    HistoryDepth,
    /// Trash retention days.
    TrashDays,
    /// Attachment MIME type.
    AttachMime,
    /// Attachment name.
    AttachName,
    /// A typed confirmation word (key rotation).
    Confirmation,
    /// A typed or scanned LAN code (protected: it carries the code's secret).
    LanCode,
    /// The other device's address, `ip:port`.
    LanEndpoint,
    /// A two-factor setup key or `otpauth://` link (protected, plan 0073).
    TotpInput,
    /// The name an in-app capture is saved under (plan 0075).
    CaptureName,
    /// The Tasks space's quick-add line (0016 §3.3).
    TaskNew,
    /// The Tasks space's title filter (0016 §1.3).
    TaskQuery,
    /// The task form's title.
    TaskTitle,
    /// The task form's details.
    TaskNotes,
    /// The task form's due date, `YYYY-MM-DD` or empty.
    TaskDue,
    /// A new or renamed board's name.
    BoardName,
    /// The board list's name filter (0016 §1.3).
    BoardQuery,
    /// The Files space's name search (0016 §6.2).
    FileQuery,
    /// A new folder's name.
    FolderName,
    /// A folder's or file's new name.
    FileName,
    /// A Files text file's text (0016 §6.3).
    FileText,
    /// The Notes space's search (0016 §7.2).
    NoteQuery,
    /// The open note's title (0016 §7.3).
    NoteTitle,
    /// The open note's text.
    NoteText,
    /// Find in the open PDF (0003 §6.4, plan 0087).
    PdfQuery,
}
impl WsField {
    fn limit(self, multiline: bool) -> usize {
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
            Self::FileText => crate::files::TEXT_MAX,
            Self::NoteText => crate::notes::TEXT_MAX,
            Self::NoteTitle => crate::notes::TITLE_MAX,
            Self::FieldValue(_) if multiline => MULTI_MAX,
            _ => LINE_MAX,
        }
    }
}
/// What a reveal shows; at most one at a time.
#[derive(Clone, PartialEq)]
pub enum RevealKey {
    /// A current field.
    Field(FieldHandle),
    /// A field of a retained version.
    History(String, FieldId),
    /// A field of one conflicting version.
    Conflict(String, String, FieldId),
    /// A protected replacement typed or generated in the entry form.
    Replacement(u16),
    /// The generator's latest value.
    Generated,
    /// The current code of a TOTP field (never its seed).
    Totp(FieldHandle),
    /// A Wi‑Fi entry's join QR payload; it carries the password (0009 §1.8).
    WifiJoin(EntryHandle),
}
/// What a copy sends to the OS clipboard.
#[derive(Clone)]
pub enum CopyKey {
    /// A current field of a non-conflicted entry.
    Field(EntryHandle, FieldHandle),
    /// The current TOTP code of a field.
    Totp(EntryHandle, FieldHandle),
    /// The generator's latest value.
    Generated,
    /// The notes of a non-conflicted entry (plan 0063: the page cancels
    /// browser copies, so notes need their own button).
    Notes(EntryHandle),
}
/// Generator mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenMode {
    /// Random characters.
    Characters,
    /// Passphrase.
    Words,
    /// PIN.
    Pin,
}
/// Generator toggles.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GenFlag {
    /// a–z.
    Lower,
    /// A–Z.
    Upper,
    /// 0–9.
    Digits,
    /// Punctuation.
    Symbols,
    /// Remove ambiguous characters.
    Ambiguous,
    /// Require every enabled character class.
    Each,
    /// Capitalize words.
    Capitalize,
    /// Append one digit.
    AppendDigit,
}
/// What the toast's Undo puts back.
#[derive(Clone, PartialEq, Debug)]
pub enum Undo {
    /// One item.
    Item(ItemHandle),
    /// A batch of entries trashed together (plan 0044).
    Entries(Vec<EntryHandle>),
}
impl Undo {
    /// The action that undoes it.
    pub fn action(&self) -> WsAction {
        match self {
            Self::Item(i) => WsAction::Restore(*i),
            Self::Entries(e) => WsAction::RestoreMany(e.clone()),
        }
    }
}
/// Typed, allowlisted unlocked actions.
#[derive(Clone)]
pub enum WsAction {
    /// Run the bounded search query.
    Search,
    /// Reveal one protected value for 30 s.
    Reveal(RevealKey),
    /// Hide the revealed value.
    Hide,
    /// Copy through Rust to the OS clipboard.
    Copy(CopyKey),
    /// Start a new entry in a group.
    NewEntry(GroupHandle),
    /// Edit an existing entry.
    EditEntry(EntryHandle),
    /// Leave the start step as this type, or as the guessed one.
    StartAs(Option<crate::editor::ItemType>),
    /// Change the item's type (templates; filled fields are kept).
    SetType(crate::editor::ItemType),
    /// Place the entry in a group on save.
    SetGroup(GroupHandle),
    /// Pick the open entry's or group's colour (`None`: automatic).
    SetHue(Option<u8>),
    /// Add a field named by the new-field input, of this kind or the kind
    /// its name suggests.
    AddField(Option<FieldKind>),
    /// Add a field with a suggested name and the kind it suggests.
    AddNamedField(&'static str),
    /// Move a form field up (`true`) or down.
    MoveField(u16, bool),
    /// Put back the last removed form field.
    UndoRemoveField,
    /// Move the generator's displayed value into a protected replacement.
    UseGenerated(u16),
    /// Put a field's saved protected value into its input for editing
    /// (plan 0078).
    LoadSaved(u16),
    /// The page drew a field's fill (its serial).
    Filled(u16, u32),
    /// Remove a form field.
    RemoveField(u16),
    /// Toggle a form field's protection.
    ToggleProtect(u16),
    /// Generate a protected replacement with the vault defaults.
    GenerateInto(u16),
    /// Save the entry form.
    SaveEntry,
    /// Start a new group under a parent.
    NewGroup(GroupHandle),
    /// Rename a group.
    RenameGroup(GroupHandle),
    /// Save the group form.
    SaveGroup,
    /// Move an item to a group.
    MoveTo(ItemHandle, GroupHandle),
    /// Move an item to the trash.
    Delete(ItemHandle),
    /// Restore an item from the trash.
    Restore(ItemHandle),
    /// Move selected entries to the trash, in one transaction (plan 0044).
    TrashMany(Vec<EntryHandle>),
    /// Restore entries trashed together (the batch Undo).
    RestoreMany(Vec<EntryHandle>),
    /// Move selected entries into a group.
    MoveMany(Vec<EntryHandle>, GroupHandle),
    /// Set the selected entries' colour (`None`: automatic).
    ColourMany(Vec<EntryHandle>, Option<u8>),
    /// Preview an attachment of the open entry in the app (0003 §6.4).
    Preview(AttachmentHandle),
    /// Explicit consent for this preview's potentially large image decode.
    LoadPreview(AttachmentHandle),
    /// Preview the previous (-1) or next (+1) attachment of the entry.
    PreviewStep(i8),
    /// List a folder of the open archive (plan 0089).
    ArchiveFolder(AttachmentHandle, u32),
    /// Open a file of the open archive in the viewer.
    ArchiveOpen(AttachmentHandle, u32),
    /// Back from an archive's file to its listing.
    ArchiveBack,
    /// Save a copy of a file of the open archive, where the save choice says.
    SaveArchiveFile(AttachmentHandle, u32),
    /// Add the open archive's folders and files to Files.
    ArchiveToFiles(AttachmentHandle),
    /// Close the preview, wiping its content.
    ClosePreview,
    /// Permanently delete all non-conflicted trash.
    EmptyTrash,
    /// Permanently delete trash past its retention.
    PurgeExpired,
    /// Restore a retained version as a new edit.
    RestoreHistory(EntryHandle, String, bool),
    /// Suppress and purge an entry's history.
    PurgeHistory(EntryHandle),
    /// Choose a complete version for a conflicted record.
    Resolve(String, String),
    /// Restore a snapshot into a new vault file (reauthenticates).
    RestoreSnapshot(String),
    /// Export an archive; `true` adds the password slot.
    ExportArchive(bool),
    /// Merge an archive from the path input.
    MergeArchive,
    /// Add an attachment from the path input.
    AddAttachment(EntryHandle),
    /// Save an attachment's plaintext to the path input.
    SaveAttachment(AttachmentHandle),
    /// Permanently remove an attachment.
    RemoveAttachment(AttachmentHandle),
    /// Generator mode.
    GenMode(GenMode),
    /// Generator toggle.
    GenToggle(GenFlag),
    /// Generate with the current generator settings.
    Generate,
    /// Suggest a six-word master password without exposing it to clipboard IPC.
    SuggestPassword,
    /// Store the generator settings as the vault defaults.
    SaveGeneratorDefaults,
    /// Save general settings.
    SaveSettings,
    /// Change the master password.
    ChangePassword,
    /// Enroll a validated device-local hardware wrapping policy.
    EnrollQuick(qv_core::platform::QuickPolicy),
    /// Destroy the quick-unlock handle and process policy.
    DisableQuick,
    /// Fill the bound autofill request from this chosen entry head.
    AutofillFill(qv_core::autofill::CandidateKey),
    /// Abandon the bound autofill request.
    AutofillCancel,
    /// Link the requesting app's verified identity to this entry.
    AutofillLink(EntryHandle),
    /// Open the OS autofill-service settings.
    OpenAutofillSettings,
    /// Allow (after a confirmation) or forbid screenshots on this device
    /// (Android, 0008 §3).
    Screenshots(bool),
    /// Delete snapshots taken before a password change.
    DeleteOldSnapshots,
    /// Delete one snapshot (0007 §3.3).
    DeleteSnapshot(String),
    /// Delete every snapshot of the vault (0007 §3.3).
    DeleteAllSnapshots,
    /// Rewrite the vault file without its free space (0004 §1.4).
    Compact,
    /// Show the recovery phrase after reauthentication.
    ShowPhrase,
    /// Confirm requested recovery words for the displayed phrase.
    ConfirmWords,
    /// Hide the displayed recovery phrase.
    HidePhrase,
    /// Start key rotation (password inputs, typed confirmation). The prepared
    /// rotation continues in the controller's rotation phase.
    BeginRotation,
    /// Verify integrity.
    Verify,
    /// Open a one-use sync window and show its code (0013 §4, §8).
    LanOffer,
    /// Sync once with the code in the form (0013 §4.8).
    LanSync,
    /// Answer the pending confirmation.
    Answer(bool),
    /// In a permanent deletion's confirmation: keep the snapshots that hold
    /// the deleted data (0007 §3.3; they are removed otherwise).
    KeepSnapshots(bool),
    /// Dismiss the current notice or report.
    Dismiss,
    /// Rate the new master password once typing pauses (0010 §4.2).
    RatePassword,
    /// Open the two-factor setup sheet for an entry-form field, or to add
    /// one (plan 0073).
    TotpOpen(Option<u16>),
    /// Check the setup input once typing pauses.
    TotpCheck,
    /// Find the query in the open PDF once typing pauses (plan 0087).
    PdfFind,
    /// Settings for a setup key.
    TotpOptions(qv_core::KeyOptions),
    /// Store the checked input in the form.
    TotpAdd,
    /// Close the sheet without changing the form.
    TotpClose,
    /// Open the capture sheet for an item (0009 §1.9, plan 0075).
    CaptureOpen(EntryHandle, crate::capture::Kind),
    /// Take another kind, before anything is taken.
    CaptureMode(crate::capture::Kind),
    /// Discard the taken photo or recording and go back to the viewfinder.
    CaptureRetake,
    /// Save the taken photo or recording as an attachment.
    CaptureSave,
    /// Close the sheet, discarding anything unsaved.
    CaptureClose,
    /// Add a task titled by the quick-add line (0016 §3.3).
    TaskAdd,
    /// Move a task to a column.
    TaskMove(EntryHandle, crate::tasks::TaskStatus),
    /// Done, or back to To do.
    TaskToggle(EntryHandle),
    /// Open a task's details form.
    TaskOpen(EntryHandle),
    /// Set the form's status.
    TaskSetStatus(crate::tasks::TaskStatus),
    /// Remove the form's linked item.
    TaskUnlink,
    /// Save the task form.
    TaskSave,
    /// Show every task, or one colour's.
    TaskFilter(Option<u8>),
    /// Set a task's colour (`None`: no colour).
    TaskColour(EntryHandle, Option<u8>),
    /// Set the form's colour.
    TaskSetColour(Option<u8>),
    /// A new task linked to this entry, in its details form.
    TaskForEntry(EntryHandle),
    /// Move the form's task to the trash (Undo).
    TaskDelete,
    /// Move the Done tasks the board shows to the trash, one Undo for all.
    TaskClearDone,
    /// A copy of a task in a column (0016 §3.3).
    TaskDuplicate(EntryHandle, crate::tasks::TaskStatus),
    /// A new board named by the name input, opened at once.
    BoardNew,
    /// Rename the open board from the name input.
    BoardRename,
    /// A change to the open board (0016 §4.4).
    Board(crate::board::Op),
    /// The open board's view on the page (0016 §4.8).
    BoardView(crate::board_views::View),
    /// A new folder in the shown folder, named by its input (0016 §6.3).
    FolderNew,
    /// Add the picked file to a folder (`None`: the top level).
    FileAdd(Option<EntryHandle>),
    /// Rename a folder or file from the name input.
    FileRename(EntryHandle),
    /// Move a folder or file into a folder (`None`: the top level).
    FileMove(EntryHandle, Option<EntryHandle>),
    /// Move a file, or a folder with everything below it, to the trash.
    FileDelete(EntryHandle),
    /// Open or close a Files dialog.
    FileDialog(Option<FileDialog>),
    /// Make the shown folder's missing thumbnails (0016 §6.4).
    FileThumbs,
    /// A thumbnail the page made for a file.
    FileThumb(EntryHandle, Zeroizing<Vec<u8>>),
    /// The page could not make the file's thumbnail.
    FileThumbFailed(EntryHandle),
    /// Save the text dialog: a new text file in the shown folder, or the
    /// edited one.
    FileTextSave,
    /// Open the capture sheet for a new file in a folder (`None`: the top
    /// level).
    FileCapture(Option<EntryHandle>, crate::capture::Kind),
    /// Add several local files to a folder: chosen together, or dropped on
    /// the window (desktop; at most [`crate::files::MAX_ADD`]).
    FileAddPaths(Option<EntryHandle>, Vec<std::path::PathBuf>),
    /// Open a new, empty note (0016 §7.3).
    NoteNew,
    /// Pin or unpin a note from its card.
    NotePin(EntryHandle, bool),
    /// Set a note's colour from its card (`None`: no colour).
    NoteColour(EntryHandle, Option<u8>),
    /// Pin or unpin the open note.
    NoteEditPin(bool),
    /// Set the open note's colour.
    NoteEditColour(Option<u8>),
    /// Move the open note to the trash (Undo), or discard a new one.
    NoteEditDelete,
    /// Save the open note now (Ctrl+S).
    NoteSaveNow,
}
/// A Files dialog (0016 §6.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileDialog {
    /// Name a new folder.
    NewFolder,
    /// Rename a folder or file.
    Rename(EntryHandle),
    /// Choose where a folder or file goes.
    Move(EntryHandle),
    /// Write a new text file, or edit this one.
    Text(Option<EntryHandle>),
}
/// The thumbnail being made on the page (0016 §6.4). The page bridge (`ui`
/// feature) reads what the page is given.
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
pub(crate) struct ThumbJob {
    /// The file.
    pub(crate) file: EntryHandle,
    /// Image or video.
    pub(crate) kind: crate::preview::Kind,
    /// The content's sniffed type.
    pub(crate) mime: &'static str,
    /// The content's size.
    pub(crate) size: u64,
    /// The `/make/` route; never logged.
    pub(crate) src: Zeroizing<String>,
    /// When the page was given it.
    pub(crate) since: Instant,
}
/// The notice of a change saved without its snapshot (0007 §3.3).
pub(crate) const SNAPSHOT_SKIPPED: &str = "Saved, but there wasn't enough free space to keep a snapshot of the vault from before this change.";
/// Confirmation kinds, each with fixed text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmKind {
    /// Delete a non-empty group with its contents.
    DeleteRecursive,
    /// Empty the trash; how many snapshots hold its items.
    EmptyTrash(usize),
    /// Purge expired trash, with a clock warning when needed; how many
    /// snapshots hold the items.
    PurgeExpired(bool, usize),
    /// Purge an entry's history; how many snapshots hold the entry.
    PurgeHistory(usize),
    /// Remove an attachment; how many snapshots hold it.
    RemoveAttachment(usize),
    /// Write attachment plaintext to the chosen destination.
    SaveAttachment,
    /// Include the password slot in an exported archive.
    SelfContained,
    /// Create a complete-version resolution; `true` for permanent deletion.
    Resolve(bool),
    /// Restore over conflicting heads.
    RestoreConflicts,
    /// The mandatory recovery snapshot needs this many bytes over budget.
    OverBudget(u64),
    /// Delete snapshots taken before the password change.
    OldSnapshots(usize),
    /// Delete this many snapshots; with the space they use when all of
    /// them go.
    DeleteSnapshots(usize, Option<u64>),
    /// Accept a weak new master password.
    WeakPassword,
    /// Device PIN/pattern becomes a vault credential.
    ReducedQuick,
    /// Link an OS-verified app identity to an entry.
    LinkApp,
    /// Add an attachment of this many bytes (over 256 MiB).
    LargeAttachment(u64),
    /// Trash a folder with this many folders and files below it.
    DeleteFolder(usize),
    /// Trash this many Done tasks (Tasks' *Clear done*).
    ClearDone(usize),
    /// Allow screenshots of the app on this device (0008 §3).
    AllowScreenshots,
}
struct Pending {
    kind: ConfirmKind,
    action: WsAction,
    over_budget: bool,
    /// "Keep in snapshots" is ticked (permanent deletions only).
    keep: bool,
}
/// The entry form wraps an owned core draft; protected values stay in it or
/// in protected replacements. One reaches the page only as a fill: a saved
/// value when the user starts editing that field, a generated or start-box
/// value when it is used (0008 §4.4, plan 0078).
pub(crate) struct EntryForm {
    pub(crate) draft: EntryDraft,
    pub(crate) new: bool,
    pub(crate) replacements: BTreeMap<u16, SecretBytes>,
    /// Replacements that are still the saved value, loaded for editing and
    /// not typed into since: Save leaves those fields as they are.
    pub(crate) loaded: Vec<u16>,
    /// Pending fills: the row's input is to show its replacement (empty if
    /// none), under this serial, until the page confirms it (plan 0078).
    pub(crate) fills: BTreeMap<u16, u32>,
    pub(crate) fill_serial: u32,
    pub(crate) too_large: Vec<u16>,
    pub(crate) notes_too_large: bool,
    /// The "What are you saving?" step of a new item.
    pub(crate) start: bool,
    /// The last removed field, for Undo.
    pub(crate) removed: Option<crate::editor::Removed>,
}
impl EntryForm {
    /// Ask the page to put row `i`'s replacement into its input. The view
    /// sends it only for a field drawn as an input (plan 0078).
    pub(crate) fn fill(&mut self, i: u16) {
        self.fill_serial = self.fill_serial.wrapping_add(1);
        self.fills.insert(i, self.fill_serial);
    }
}
/// The two-factor setup sheet (0009 §1.8, plan 0073). The typed input is
/// `inputs[WsField::TotpInput]`; this holds what Rust made of it.
pub(crate) struct TotpSheet {
    /// The entry-form field it sets; `None` adds a field named `name`.
    pub(crate) target: Option<u16>,
    /// The name of the field it adds.
    pub(crate) name: zeroize::Zeroizing<String>,
    /// Settings for a setup key (a link carries its own).
    pub(crate) options: qv_core::KeyOptions,
    /// The last check of the input, run once typing pauses; `None` before
    /// one or for an empty input.
    pub(crate) checked: Option<Result<qv_core::TotpSetup, qv_core::TotpError>>,
    /// The input came from a camera scan (it is never rendered).
    pub(crate) scanned: bool,
}
/// The name a two-factor field gets when the sheet adds it.
pub(crate) const TOTP_NAME: &str = "Two-factor code";
/// The task details form (0016 §3.3): an owned core draft; title, details
/// and due date are typed into it directly.
pub(crate) struct TaskForm {
    pub(crate) draft: EntryDraft,
    /// The saved task, `None` for a new one.
    pub(crate) task: Option<EntryHandle>,
    /// Where saving or deleting returns: the board, or the item the task
    /// was added from.
    pub(crate) back: Screen,
    /// The saved status when the form opened (`None`: a new task), so a
    /// save stamps the time only for a real move (0016 §3.4).
    pub(crate) opened: Option<crate::tasks::TaskStatus>,
}
/// The group form.
pub(crate) struct GroupForm {
    pub(crate) draft: GroupDraft,
    pub(crate) new: bool,
}
/// Generator form state; settings are revalidated by core at use.
#[derive(Clone)]
pub(crate) struct GenForm {
    pub(crate) mode: GenMode,
    pub(crate) length: u32,
    pub(crate) words: u32,
    pub(crate) pin: u32,
    pub(crate) flags: [bool; 8],
    pub(crate) separator: char,
    pub(crate) exclude: zeroize::Zeroizing<String>,
}
/// A recovery phrase redisplayed after reauthentication (0002 §4.2).
pub(crate) enum PhraseView {
    Redisplay {
        phrase: RecoveryPhrase,
        positions: [usize; 3],
        confirmed: bool,
    },
}
/// Fixed-label results; no secret, path or record content.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    /// Archive merge outcome.
    Merge {
        /// A new acceptance committed.
        accepted: bool,
        /// Remaining conflicts.
        conflicts: usize,
        /// Completion failed after durable acceptance.
        incomplete: bool,
    },
    /// Archive export outcome.
    Export {
        /// Published archive ID.
        id: String,
        /// Includes a password slot.
        self_contained: bool,
        /// Durability unconfirmed after publication.
        incomplete: bool,
    },
    /// Conflict resolution outcome.
    Resolved {
        /// Remaining conflicts.
        conflicts: usize,
        /// Completion failed after durable publication.
        incomplete: bool,
    },
    /// Integrity verification.
    Verify {
        /// Every check passed and the anchor is verified or advanced.
        ok: bool,
        /// Fixed anchor label.
        anchor: &'static str,
        /// Objects re-hashed.
        objects: u64,
        /// Bytes re-hashed.
        bytes: u64,
        /// Records checked.
        records: u64,
        /// Fixed note labels.
        notes: Vec<&'static str>,
    },
    /// Trash purge outcome.
    Purged {
        /// Items deleted.
        purged: usize,
        /// Conflicted items kept.
        kept: usize,
    },
}
/// Clipboard hold slot; dropping the workspace cancels it.
struct Clip {
    cancel: CancelToken,
    remaining: Arc<AtomicU64>,
}
/// State of the unlocked screens; dropped on every lock.
pub struct Workspace {
    pub(crate) screen: Screen,
    pub(crate) back: Vec<Screen>,
    pub(crate) inputs: BTreeMap<WsField, SecretBytes>,
    /// The form's LAN code came from a scan (never rendered, 0014 §6.5).
    pub(crate) lan_scanned: bool,
    pub(crate) entry_form: Option<EntryForm>,
    pub(crate) group_form: Option<GroupForm>,
    pub(crate) settings: Option<SettingsDraft>,
    pub(crate) generator: GenForm,
    pub(crate) generated: Option<(Generated, Instant)>,
    reveal: Option<(RevealKey, SecretBytes, Instant)>,
    pending: Option<Pending>,
    /// The answered deletion keeps the snapshots holding its data; taken
    /// by the deletion when it runs.
    pub(crate) keep_snapshots: bool,
    pub(crate) notice: Option<&'static str>,
    /// The notice being timed (its text, whether it offers Undo) and when it
    /// was first seen.
    notice_since: Option<(&'static str, bool, Instant)>,
    pub(crate) error: Option<AppError>,
    pub(crate) report: Option<Report>,
    /// What was just moved to the trash, until the next navigation (Undo).
    pub(crate) undo: Option<Undo>,
    /// This vault's device-view tag, and the group ID (empty: "All items")
    /// last remembered for it (plan 0063).
    pub(crate) view_tag: Option<String>,
    pub(crate) view_note: Option<String>,
    /// The open attachment preview (0003 §6.4).
    pub(crate) preview: Option<crate::preview::PreviewView>,
    /// The list's multi-selection (record IDs), `None` when not selecting.
    /// Kept here so Escape and Android Back can end it (plan 0044).
    pub(crate) selection: Option<std::collections::BTreeSet<String>>,
    pub(crate) phrase: Option<PhraseView>,
    pub(crate) old_snapshots: Vec<String>,
    pub(crate) searched: bool,
    pub(crate) weak_until: Option<Instant>,
    pub(crate) weak_accepted: bool,
    pub(crate) fair_warning: bool,
    /// The live rating of the new master password (0010 §4.2, plan 0072).
    pub(crate) rating: crate::meter::Rating,
    /// The open two-factor setup sheet (plan 0073).
    pub(crate) totp: Option<TotpSheet>,
    /// The open capture sheet (plan 0075).
    pub(crate) capture: Option<crate::capture::Capture>,
    /// The Tasks space's colour filter (0016 §3.5).
    pub(crate) task_filter: Option<u8>,
    /// The open task form.
    pub(crate) task_form: Option<TaskForm>,
    /// The open board (0016 §4.4).
    pub(crate) board: Option<crate::boards::BoardEdit>,
    /// A left board with unsaved changes, saved by the pump.
    pub(crate) board_closing: Option<crate::boards::BoardEdit>,
    /// This vault's boards' last views on this device (board ID, view),
    /// most recent first (0016 §4.8), and whether the file is behind.
    pub(crate) board_views: Vec<(String, crate::board_views::View)>,
    pub(crate) board_views_dirty: bool,
    /// The Files folder last shown, the space's home (0016 §2.3).
    pub(crate) files_home: Option<EntryHandle>,
    /// The open Files dialog.
    pub(crate) file_dialog: Option<FileDialog>,
    /// Files waiting for a thumbnail, and the one being made (0016 §6.4).
    pub(crate) thumb_queue: std::collections::VecDeque<EntryHandle>,
    pub(crate) thumb_job: Option<ThumbJob>,
    /// Files are being dragged over the window (desktop).
    pub(crate) file_drag: bool,
    /// What runs once the asked Android document choice arrives, and
    /// whether that choice is a new document (Files, 0016 §6.3).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) after_pick: Option<(WsAction, bool)>,
    /// A made thumbnail waiting for the pump to store it.
    pub(crate) thumb_ready: Option<(EntryHandle, Zeroizing<Vec<u8>>)>,
    /// This workspace's thumbnail routes' owner.
    pub(crate) thumb_owner: u64,
    /// The open note (0016 §7.3).
    pub(crate) note: Option<crate::notes::NoteEdit>,
    /// Left notes with unsaved changes, saved by the pump, oldest first.
    pub(crate) note_closing: Vec<crate::notes::NoteClosing>,
    /// Openings of the note page so far, to match saves to them.
    pub(crate) note_ids: u64,
    clip: Option<Clip>,
}
impl Drop for Workspace {
    fn drop(&mut self) {
        if let Some(clip) = &self.clip {
            clip.cancel.cancel();
        }
    }
}
/// Renderer-visible time-dependent state, compared to trigger a refresh.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Live {
    /// A reveal is currently visible.
    pub reveal: bool,
    /// Seconds before the visible reveal hides; 0 when none.
    pub reveal_left: u64,
    /// Seconds before the clipboard hold ends; 0 when none.
    pub clipboard: u64,
    /// The generated value is still displayed.
    pub generated: bool,
    /// Rust-enforced delay before weak-master-password consent.
    pub weak_seconds: u64,
    /// The current second while two-factor codes may be on screen (an open
    /// entry or the setup sheet), else 0: frames follow their countdown
    /// (plan 0073).
    pub code_tick: u64,
}
/// Expire time-limited values and report the visible state.
pub(crate) fn live(s: &mut State) -> (u64, Live) {
    let mut changed = false;
    let live = match s.workspace.as_mut() {
        Some(ws) => {
            if ws
                .reveal
                .as_ref()
                .is_some_and(|r| r.2.elapsed() >= REVEAL_FOR)
            {
                ws.reveal = None;
                changed = true;
            }
            if ws
                .generated
                .as_ref()
                .is_some_and(|g| g.1.elapsed() >= REVEAL_FOR)
            {
                ws.generated = None;
                changed = true;
            }
            let clipboard = ws
                .clip
                .as_ref()
                .map_or(0, |c| c.remaining.load(Ordering::SeqCst));
            Live {
                reveal: ws.reveal.is_some(),
                reveal_left: ws.reveal.as_ref().map_or(0, |r| {
                    let left = REVEAL_FOR.saturating_sub(r.2.elapsed());
                    left.as_secs() + u64::from(left.subsec_nanos() > 0)
                }),
                clipboard,
                generated: ws.generated.is_some(),
                weak_seconds: ws.weak_until.map_or(0, |until| {
                    let left = until.saturating_duration_since(Instant::now());
                    left.as_secs() + u64::from(left.subsec_nanos() > 0)
                }),
                code_tick: if matches!(ws.screen, Screen::Entry(_)) || ws.totp.is_some() {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs())
                } else {
                    0
                },
            }
        }
        None => Live::default(),
    };
    if changed {
        s.revision = s.revision.wrapping_add(1);
    }
    (s.revision, live)
}
impl Workspace {
    pub(crate) fn new(recovered_with_phrase: bool) -> Self {
        let mut ws = Self {
            screen: Screen::Browse(None),
            back: Vec::new(),
            inputs: BTreeMap::new(),
            lan_scanned: false,
            entry_form: None,
            group_form: None,
            settings: None,
            generator: GenForm {
                mode: GenMode::Characters,
                length: 24,
                words: 6,
                pin: 6,
                flags: [true, true, true, true, false, false, false, true],
                separator: '.',
                exclude: zeroize::Zeroizing::new(String::new()),
            },
            generated: None,
            reveal: None,
            pending: None,
            keep_snapshots: false,
            notice: None,
            notice_since: None,
            error: None,
            report: None,
            undo: None,
            view_tag: None,
            view_note: None,
            preview: None,
            selection: None,
            phrase: None,
            old_snapshots: Vec::new(),
            searched: false,
            weak_until: None,
            weak_accepted: false,
            fair_warning: false,
            rating: crate::meter::Rating::default(),
            totp: None,
            capture: None,
            task_filter: None,
            task_form: None,
            board: None,
            board_closing: None,
            board_views: Vec::new(),
            board_views_dirty: false,
            files_home: None,
            file_dialog: None,
            thumb_queue: std::collections::VecDeque::new(),
            thumb_job: None,
            thumb_ready: None,
            file_drag: false,
            after_pick: None,
            thumb_owner: crate::thumbs::owner(),
            note: None,
            note_closing: Vec::new(),
            note_ids: 0,
            clip: None,
        };
        if recovered_with_phrase {
            ws.screen = Screen::Settings(Pane::Password);
            ws.notice = Some(
                "Opened with the recovery phrase. You can set a new master password now, or skip.",
            );
        }
        ws
    }
    /// Whether a recovery phrase is on screen (longer inactivity limit).
    pub(crate) fn shows_phrase(&self) -> bool {
        self.phrase.is_some()
    }
    fn clear_transient(&mut self) {
        self.close_board();
        self.close_note();
        self.selection = None;
        // An open preview's plaintext never outlives its screen (plan 0044).
        if self.preview.take().is_some() {
            crate::preview::close();
        }
        // An unsaved capture never outlives its screen either (plan 0075).
        self.capture = None;
        // A note still shown keeps its title and text (0016 §7.3).
        let note = self.note.is_some();
        self.inputs
            .retain(|f, _| note && matches!(f, WsField::NoteTitle | WsField::NoteText));
        self.rating.clear();
        self.totp = None;
        self.lan_scanned = false;
        self.generated = None;
        self.weak_until = None;
        self.weak_accepted = false;
        self.fair_warning = false;
        self.entry_form = None;
        self.group_form = None;
        self.task_form = None;
        self.settings = None;
        self.reveal = None;
        self.pending = None;
        self.phrase = None;
        self.report = None;
        self.error = None;
        self.searched = false;
        self.undo = None;
        self.file_dialog = None;
        self.after_pick = None;
        // Thumbnail routes and work never outlive the Files space (0016 §6.4).
        if !matches!(self.screen, Screen::Files(_)) {
            self.stop_thumbs();
        }
    }
    /// Ends thumbnail work on the page and drops every thumbnail route; a
    /// made thumbnail waiting to be stored is kept.
    pub(crate) fn stop_thumbs(&mut self) {
        self.thumb_queue.clear();
        self.thumb_job = None;
        crate::thumbs::revoke(self.thumb_owner);
    }
    /// Clears a notice (and its Undo) once it has shown for
    /// [`notice_for`]; `true` when it did. A new notice text restarts the
    /// time.
    pub(crate) fn expire_notice(&mut self, now: Instant) -> bool {
        let Some(text) = self.notice else {
            self.notice_since = None;
            return false;
        };
        let undo = self.undo.is_some();
        match self.notice_since {
            Some((seen, had_undo, since)) if seen == text && had_undo == undo => {
                if now.saturating_duration_since(since) < notice_for(text, undo) {
                    return false;
                }
                self.notice = None;
                self.undo = None;
                self.notice_since = None;
                true
            }
            _ => {
                self.notice_since = Some((text, undo, now));
                false
            }
        }
    }
    pub(crate) fn go(&mut self, to: Screen) {
        if self.screen != to {
            let from = std::mem::replace(&mut self.screen, to);
            // A note opened from a note replaces it: Back leads to the
            // list (0016 §7.3).
            let note_to_note = matches!((&from, &self.screen), (Screen::Note(_), Screen::Note(_)));
            if self.back.len() == BACK_MAX {
                self.back.remove(0);
            }
            if !note_to_note {
                self.back.push(from);
            }
        }
        self.clear_transient();
        self.notice = None;
    }
    /// Open a form (entry or group editor) over the current screen. The
    /// current screen goes on the back stack, so the list beside the form and
    /// Cancel stay where the form was opened.
    pub(crate) fn open_form(&mut self, to: Screen) {
        if self.screen != to {
            let from = std::mem::replace(&mut self.screen, to);
            if self.back.len() == BACK_MAX {
                self.back.remove(0);
            }
            self.back.push(from);
        }
    }
    /// Leave a saved form for `to`, without stacking `to` twice when the
    /// form was opened from it (editing from the entry, renaming from the
    /// group).
    pub(crate) fn land(&mut self, to: Screen) {
        if self.back.last() == Some(&to) {
            self.back.pop();
        }
        self.screen = to;
    }
    /// Replace the current vault detail screen with a sibling, so Back still
    /// returns to the list. Anywhere else this is an ordinary navigation.
    pub(crate) fn select(&mut self, to: Screen) {
        if self.screen.is_vault_detail() && !self.screen.is_form() {
            self.screen = to;
            self.clear_transient();
            self.notice = None;
        } else {
            self.go(to);
        }
    }
    /// The list shown beside the current screen: the screen itself when it is
    /// a list, else the nearest list in the back stack, else the root group.
    pub(crate) fn list_context(&self) -> Screen {
        std::iter::once(&self.screen)
            .chain(self.back.iter().rev())
            .find(|s| s.is_list())
            .cloned()
            .unwrap_or(Screen::Browse(None))
    }
    pub(crate) fn input(&self, field: WsField) -> &[u8] {
        self.inputs
            .get(&field)
            .map_or(&[][..], SecretBytes::expose_secret)
    }
    pub(crate) fn text(&self, field: WsField) -> Result<&str, AppError> {
        std::str::from_utf8(self.input(field)).map_err(|_| AppError::InvalidInput)
    }
    /// The revealed value for a key, while unexpired.
    pub(crate) fn revealed(&self, key: &RevealKey) -> Option<&SecretBytes> {
        self.reveal
            .as_ref()
            .filter(|r| &r.0 == key && r.2.elapsed() < REVEAL_FOR)
            .map(|r| &r.1)
    }
    pub(crate) fn pending(&self) -> Option<ConfirmKind> {
        self.pending.as_ref().map(|p| p.kind)
    }
    /// The attachment a pending removal names, for its confirmation.
    #[cfg_attr(not(feature = "ui"), allow(dead_code))] // Read by the UI.
    pub(crate) fn pending_removal(&self) -> Option<AttachmentHandle> {
        match self.pending.as_ref().map(|p| &p.action) {
            Some(WsAction::RemoveAttachment(h)) => Some(*h),
            _ => None,
        }
    }
    /// Whether the pending deletion keeps the snapshots holding its data.
    #[cfg_attr(not(feature = "ui"), allow(dead_code))] // Read by the UI.
    pub(crate) fn pending_keep(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| p.keep)
    }
    /// Ask for a typed confirmation before re-dispatching `action`.
    pub(crate) fn set_pending(&mut self, kind: ConfirmKind, action: WsAction, over_budget: bool) {
        self.pending = Some(Pending {
            kind,
            action,
            over_budget,
            keep: false,
        });
    }
}
/// A worker's effect on controller state, applied only within the same lock
/// generation (and so never to a later session).
pub(crate) type Apply = Box<dyn FnOnce(&mut State) + Send>;
/// Apply an effect to the workspace only.
pub(crate) fn on_ws(f: impl FnOnce(&mut Workspace) + Send + 'static) -> Apply {
    Box::new(move |s: &mut State| {
        if let Some(ws) = s.workspace.as_mut() {
            #[cfg(target_os = "android")]
            let previous = ws.screen.clone();
            f(ws);
            #[cfg(target_os = "android")]
            if previous != ws.screen {
                crate::android::forget_pick();
            }
        }
    })
}
/// Copy bounded bytes into a protected container.
pub(crate) fn protect(bytes: &[u8]) -> Result<SecretBytes, AppError> {
    SecretBytes::try_init(bytes.len(), |out| {
        out.copy_from_slice(bytes);
        Ok::<(), AppError>(())
    })
}
impl Controller {
    /// Current unlocked screen, if the epoch is current and a workspace exists.
    pub fn screen(&self, epoch: FormEpoch) -> Option<Screen> {
        let s = self.state();
        (s.epoch == epoch.0)
            .then(|| s.workspace.as_ref().map(|w| w.screen.clone()))
            .flatten()
    }
    /// Run `f` on the unlocked workspace for the current epoch.
    pub(crate) fn with_ws<T>(
        &self,
        epoch: FormEpoch,
        f: impl FnOnce(&mut Workspace, &Arc<Session>) -> T,
    ) -> Option<T> {
        let mut s = self.state();
        if s.epoch != epoch.0 || s.phase != Phase::Unlocked {
            return None;
        }
        let session = s.session.clone()?;
        s.active = Instant::now();
        #[cfg(target_os = "android")]
        let previous = s.workspace.as_ref()?.screen.clone();
        let out = f(s.workspace.as_mut()?, &session);
        #[cfg(target_os = "android")]
        if s.workspace.as_ref()?.screen != previous {
            crate::android::forget_pick();
        }
        s.revision = s.revision.wrapping_add(1);
        Some(out)
    }
    /// The unlocked session, weakly, for routes that must end with it (the
    /// page bridge's, `ui` feature).
    #[cfg_attr(not(feature = "ui"), allow(dead_code))]
    pub(crate) fn session_weak(&self, epoch: FormEpoch) -> Option<std::sync::Weak<Session>> {
        let s = self.state();
        if s.epoch != epoch.0 || s.phase != Phase::Unlocked {
            return None;
        }
        s.session.as_ref().map(Arc::downgrade)
    }
    /// Read-only access for rendering. The state lock is released before the
    /// core call; nothing is read while a worker owns the session.
    pub(crate) fn read<T>(
        &self,
        epoch: FormEpoch,
        f: impl FnOnce(&Session) -> Result<T, CoreError>,
    ) -> Option<Result<T, AppError>> {
        let session = {
            let s = self.state();
            if s.epoch != epoch.0
                || s.phase != Phase::Unlocked
                || self.0.working.load(Ordering::SeqCst)
            {
                return None;
            }
            s.session.clone()?
        };
        Some(f(&session).map_err(AppError::from))
    }
    /// Advance the revision for an outside change screens must show (a
    /// system file picker finishing).
    #[cfg_attr(not(feature = "ui"), allow(dead_code))]
    pub(crate) fn touch(&self) {
        let mut s = self.state();
        s.revision = s.revision.wrapping_add(1);
    }
    /// Pointer or keyboard activity in the window (moving the mouse,
    /// scrolling, clicking anywhere) postpones the inactivity lock, as typing
    /// and actions already do. It never unlocks, never redraws and is ignored
    /// for a stale epoch.
    pub fn activity(&self, epoch: FormEpoch) {
        let mut s = self.state();
        if s.epoch == epoch.0 {
            s.active = Instant::now();
        }
    }
    /// The window was hidden: a timed reveal ends, so the field shows
    /// masked on return (0008 §4.3, plan 0077). Ending a reveal is never
    /// wrong, so no epoch is needed; it is not activity, and it does not
    /// wait for a running operation.
    pub fn window_hidden(&self) {
        let mut s = self.state();
        let ended = s
            .workspace
            .as_mut()
            .is_some_and(|ws| ws.reveal.take().is_some());
        if ended {
            s.revision = s.revision.wrapping_add(1);
        }
    }
    /// Read the workspace without changing the revision.
    pub(crate) fn peek<T>(&self, epoch: FormEpoch, f: impl FnOnce(&Workspace) -> T) -> Option<T> {
        let s = self.state();
        if s.epoch != epoch.0 || s.phase != Phase::Unlocked {
            return None;
        }
        s.workspace.as_ref().map(f)
    }
    /// The list's multi-selection, if selecting.
    pub fn selection(&self, epoch: FormEpoch) -> Option<std::collections::BTreeSet<String>> {
        self.peek(epoch, |ws| ws.selection.clone()).flatten()
    }
    /// Start, change (`Some`) or end (`None`) the list's multi-selection.
    pub fn set_selection(
        &self,
        epoch: FormEpoch,
        selection: Option<std::collections::BTreeSet<String>>,
    ) {
        let mut s = self.state();
        if s.epoch != epoch.0 || s.phase != Phase::Unlocked {
            return;
        }
        if let Some(ws) = s.workspace.as_mut() {
            ws.selection = selection;
        }
        s.active = Instant::now();
        s.revision = s.revision.wrapping_add(1);
    }
    /// Navigate; forms, reveals and pending confirmations are discarded and the
    /// form epoch advances so late input for the old screen is ignored.
    pub fn navigate(&self, epoch: FormEpoch, to: Screen) {
        self.navigate_with(epoch, to, false);
    }
    /// Open a sibling from the list pane (see [`Workspace::select`]).
    pub fn select(&self, epoch: FormEpoch, to: Screen) {
        self.navigate_with(epoch, to, true);
    }
    /// The list shown beside the current screen (see [`Workspace::list_context`]).
    pub fn list_context(&self, epoch: FormEpoch) -> Option<Screen> {
        self.peek(epoch, Workspace::list_context)
    }
    fn navigate_with(&self, epoch: FormEpoch, to: Screen, replace: bool) {
        let mut s = self.state();
        if s.epoch != epoch.0 || s.phase != Phase::Unlocked || self.0.working.load(Ordering::SeqCst)
        {
            return;
        }
        // Document picks are screen-scoped, like the Linux path field.
        #[cfg(target_os = "android")]
        crate::android::forget_pick();
        let Some(session) = s.session.clone() else {
            return;
        };
        let Some(ws) = s.workspace.as_mut() else {
            return;
        };
        if matches!(to, Screen::EditEntry | Screen::EditGroup | Screen::TaskEdit) {
            return;
        }
        if replace {
            ws.select(to);
        } else {
            ws.go(to);
        }
        crate::ops::on_enter(ws, &session);
        s.epoch = s.epoch.wrapping_add(1);
        s.active = Instant::now();
        s.revision = s.revision.wrapping_add(1);
    }
    /// Return to the previous screen.
    pub fn back(&self, epoch: FormEpoch) {
        let mut s = self.state();
        if s.epoch != epoch.0 || s.phase != Phase::Unlocked || self.0.working.load(Ordering::SeqCst)
        {
            return;
        }
        let Some(ws) = s.workspace.as_mut() else {
            return;
        };
        #[cfg(target_os = "android")]
        crate::android::forget_pick();
        let to = ws.back.pop().unwrap_or(Screen::Browse(None));
        ws.screen = to;
        ws.clear_transient();
        ws.notice = None;
        if let Some(session) = s.session.clone()
            && let Some(ws) = s.workspace.as_mut()
        {
            crate::ops::on_enter(ws, &session);
        }
        s.epoch = s.epoch.wrapping_add(1);
        s.active = Instant::now();
        s.revision = s.revision.wrapping_add(1);
    }
    /// Run a desktop shortcut for an existing action on the current unlocked
    /// screen. Lock always applies; everything else is ignored while a task
    /// runs. Escape never confirms: it cancels a pending question first, then
    /// goes back. Returns whether the key was used.
    pub fn shortcut(&self, epoch: FormEpoch, key: Shortcut) -> bool {
        let Some(screen) = self.screen(epoch) else {
            return false;
        };
        if key == Shortcut::Lock {
            self.lock();
            return true;
        }
        if self.0.working.load(Ordering::SeqCst) {
            return false;
        }
        match key {
            Shortcut::Lock => false,
            // Search and new items belong to the Vault; the other spaces'
            // pages handle these keys themselves (0016 §1.3).
            Shortcut::Search | Shortcut::NewEntry
                if matches!(
                    crate::spaces::of(&screen),
                    Some(
                        crate::spaces::Space::Tasks
                            | crate::spaces::Space::Canvas
                            | crate::spaces::Space::Files
                            | crate::spaces::Space::Notes
                    )
                ) =>
            {
                false
            }
            Shortcut::Search => {
                self.navigate(epoch, Screen::Search);
                true
            }
            Shortcut::NewEntry => {
                let group = match self.list_context(epoch) {
                    Some(Screen::Browse(Some(g))) => Some(g),
                    _ => self.read(epoch, |s| s.root()).and_then(Result::ok),
                };
                let Some(group) = group else {
                    return false;
                };
                self.act(epoch, WsAction::NewEntry(group));
                true
            }
            Shortcut::Save => match screen {
                Screen::EditEntry => {
                    self.act(epoch, WsAction::SaveEntry);
                    true
                }
                Screen::EditGroup => {
                    self.act(epoch, WsAction::SaveGroup);
                    true
                }
                Screen::TaskEdit => {
                    self.act(epoch, WsAction::TaskSave);
                    true
                }
                Screen::Note(_) => {
                    self.act(epoch, WsAction::NoteSaveNow);
                    true
                }
                _ => false,
            },
            Shortcut::Escape => {
                if self.peek(epoch, |ws| ws.capture.is_some()).unwrap_or(false) {
                    // The capture sheet answers Escape itself: it stops a
                    // recording and asks before discarding one (plan 0075).
                    true
                } else if self.pending(epoch).is_some() {
                    self.act(epoch, WsAction::Answer(false));
                    true
                } else if self.selection(epoch).is_some() {
                    // Escape and Android Back leave the multi-selection first.
                    self.set_selection(epoch, None);
                    true
                } else if screen != Screen::Browse(None) {
                    self.back(epoch);
                    true
                } else {
                    false
                }
            }
        }
    }
    /// Transfer one bounded framework value into protected state, clearing the
    /// framework string even when the input is stale or refused.
    pub fn ws_input(&self, epoch: FormEpoch, field: WsField, value: &mut String) {
        // Typing in a note goes on while its save runs (0016 §7.3): it only
        // changes the workspace, and the note counts its changes.
        let busy = self.0.working.load(Ordering::SeqCst)
            && !matches!(field, WsField::NoteTitle | WsField::NoteText);
        let mut s = self.state();
        let current = s.epoch == epoch.0 && s.phase == Phase::Unlocked && !busy;
        if current && let Some(ws) = s.workspace.as_mut() {
            if field == WsField::LanCode {
                // A typed code replaces a scanned one.
                ws.lan_scanned = false;
            }
            if field == WsField::TotpInput
                && let Some(sheet) = ws.totp.as_mut()
            {
                // Typing replaces a scanned code; the check runs on a pause.
                sheet.scanned = false;
            }
            if matches!(
                field,
                WsField::NewPassword | WsField::Repeat | WsField::Confirmation
            ) {
                ws.weak_until = None;
                ws.weak_accepted = false;
                ws.fair_warning = false;
                if ws.pending() == Some(ConfirmKind::WeakPassword) {
                    ws.pending = None;
                }
            }
            let multiline = match field {
                WsField::FieldValue(i) => ws.entry_form.as_ref().is_some_and(|f| {
                    f.draft
                        .entry()
                        .fields
                        .get(usize::from(i))
                        .is_some_and(|x| x.kind == FieldKind::Multiline)
                }),
                _ => false,
            };
            let result = if value.len() > field.limit(multiline) || value.contains('\0') {
                Err(AppError::InvalidInput)
            } else {
                apply_input(ws, field, value)
            };
            if matches!(field, WsField::NewPassword) {
                // Rated once typing pauses (WsAction::RatePassword), not per
                // keystroke (plan 0072).
                ws.rating.typed(ws.input(field).is_empty());
            }
            match result {
                Ok(()) => ws.error = None,
                Err(e) => {
                    // A refused note value keeps the last good one: the note
                    // must never be saved emptied.
                    if !matches!(field, WsField::NoteTitle | WsField::NoteText) {
                        ws.inputs.remove(&field);
                    }
                    ws.error = Some(e);
                }
            }
            s.active = Instant::now();
            s.revision = s.revision.wrapping_add(1);
        }
        drop(s);
        value.zeroize();
        value.clear();
    }
    /// The protected value currently revealed for `key`, copied for display.
    pub fn revealed(&self, epoch: FormEpoch, key: &RevealKey) -> Option<SecretBytes> {
        self.peek(epoch, |ws| {
            ws.revealed(key)
                .and_then(|v| protect(v.expose_secret()).ok())
        })
        .flatten()
    }
    /// The generated value while displayed (30 s).
    pub fn generated(&self, epoch: FormEpoch) -> Option<(SecretBytes, f64)> {
        self.peek(epoch, |ws| {
            ws.generated.as_ref().and_then(|(g, at)| {
                (at.elapsed() < REVEAL_FOR)
                    .then(|| {
                        protect(g.expose_secret().as_bytes())
                            .ok()
                            .map(|v| (v, g.estimate().bits))
                    })
                    .flatten()
            })
        })
        .flatten()
    }
    /// Dispatch a typed unlocked action; refusals are shown on the screen.
    pub fn act(&self, epoch: FormEpoch, action: WsAction) {
        if let Err(error) = self.dispatch(epoch, action, false, false) {
            // A click during a quick operation that does not show as busy
            // yet is dropped quietly rather than reported.
            if error == AppError::Busy && !self.busy_shown_in(&self.state()) {
                return;
            }
            self.with_ws(epoch, |ws, _| ws.error = Some(error));
        }
    }
    pub(crate) fn dispatch(
        &self,
        epoch: FormEpoch,
        action: WsAction,
        confirmed: bool,
        over_budget: bool,
    ) -> Result<(), AppError> {
        // Drawing never waits for a save (0016 §4.4).
        if let WsAction::Board(op) = action {
            return self.board_op(epoch, op);
        }
        if let WsAction::BoardView(view) = action {
            return self.board_view(epoch, view);
        }
        // A thumbnail from the page waits for the pump, never for a worker.
        if matches!(
            action,
            WsAction::FileThumb(..) | WsAction::FileThumbFailed(_)
        ) {
            return crate::file_ops::run(self, epoch, action);
        }
        // The open note's pin, colour and Ctrl+S change only the workspace:
        // they never wait for its save (0016 §7.3).
        if matches!(
            action,
            WsAction::NoteEditPin(_) | WsAction::NoteEditColour(_) | WsAction::NoteSaveNow
        ) {
            return crate::note_ops::run(self, epoch, action);
        }
        if self.0.working.load(Ordering::SeqCst) {
            return Err(AppError::Busy);
        }
        if let WsAction::Answer(yes) = action {
            let pending = self
                .with_ws(epoch, |ws, _| {
                    if yes
                        && ws.pending() == Some(ConfirmKind::WeakPassword)
                        && ws.weak_until.is_none_or(|until| Instant::now() < until)
                    {
                        return None;
                    }
                    if !yes {
                        ws.weak_until = None;
                    }
                    if yes && ws.pending() == Some(ConfirmKind::WeakPassword) {
                        ws.weak_accepted = true;
                    }
                    ws.pending.take()
                })
                .ok_or(AppError::InvalidInput)?;
            let Some(p) = pending else {
                return Err(AppError::InvalidInput);
            };
            if !yes {
                return Ok(());
            }
            let over = p.over_budget || matches!(p.kind, ConfirmKind::OverBudget(_));
            let keep = p.keep;
            self.with_ws(epoch, |ws, _| ws.keep_snapshots = keep)
                .ok_or(AppError::InvalidInput)?;
            return self.dispatch(epoch, p.action, true, over);
        }
        if let WsAction::KeepSnapshots(keep) = action {
            return self
                .with_ws(epoch, |ws, _| {
                    if let Some(p) = ws.pending.as_mut() {
                        p.keep = keep;
                    }
                })
                .ok_or(AppError::InvalidInput);
        }
        if !confirmed && let Some(kind) = self.needs_confirmation(epoch, &action)? {
            self.with_ws(epoch, |ws, _| {
                ws.pending = Some(Pending {
                    kind,
                    action,
                    over_budget,
                    keep: false,
                })
            })
            .ok_or(AppError::InvalidInput)?;
            return Ok(());
        }
        crate::ops::run(self, epoch, action, over_budget)
    }
    fn needs_confirmation(
        &self,
        epoch: FormEpoch,
        action: &WsAction,
    ) -> Result<Option<ConfirmKind>, AppError> {
        Ok(match action {
            WsAction::Delete(ItemHandle::Group(g)) => {
                let g = *g;
                let nonempty = self
                    .read(epoch, |s| {
                        let l = s.list_page(
                            g,
                            None,
                            qv_core::PageLimit::default(),
                            &qv_core::CancelToken::new(),
                        )?;
                        if !l.items.is_empty() {
                            return Ok(true);
                        }
                        // Vault lists leave other spaces' entries out, but
                        // deleting the group trashes them too (0016 §1.4).
                        for kind in [
                            crate::tasks::HINT,
                            crate::boards::HINT,
                            crate::files::FOLDER,
                            crate::files::FILE,
                        ] {
                            let page = s.items_page(
                                qv_core::ItemFilter {
                                    group: Some(g),
                                    kind: Some(kind),
                                    ..qv_core::ItemFilter::default()
                                },
                                None,
                                qv_core::PageLimit::default(),
                                &qv_core::CancelToken::new(),
                            )?;
                            if !page.items.is_empty() {
                                return Ok(true);
                            }
                        }
                        Ok(false)
                    })
                    .ok_or(AppError::InvalidInput)??;
                nonempty.then_some(ConfirmKind::DeleteRecursive)
            }
            WsAction::EnrollQuick(qv_core::platform::QuickPolicy::DeviceCredential) => {
                Some(ConfirmKind::ReducedQuick)
            }
            WsAction::AutofillLink(_) => Some(ConfirmKind::LinkApp),
            WsAction::Screenshots(true) => Some(ConfirmKind::AllowScreenshots),
            WsAction::EmptyTrash => {
                Some(ConfirmKind::EmptyTrash(self.holding(epoch, |s| {
                    s.snapshots_holding(DeletionTarget::Trash)
                })?))
            }
            WsAction::PurgeExpired => {
                let anomaly = self
                    .read(epoch, |s| Ok(s.expiry_summary()?.clock_anomaly))
                    .ok_or(AppError::InvalidInput)??;
                let holding = self.holding(epoch, |s| {
                    let items = s.expired_handles()?;
                    s.snapshots_holding(DeletionTarget::Items(&items))
                })?;
                Some(ConfirmKind::PurgeExpired(anomaly, holding))
            }
            WsAction::PurgeHistory(entry) => {
                let entry = *entry;
                Some(ConfirmKind::PurgeHistory(self.holding(epoch, |s| {
                    s.snapshots_holding(DeletionTarget::History(entry))
                })?))
            }
            WsAction::RemoveAttachment(handle) => {
                let handle = *handle;
                Some(ConfirmKind::RemoveAttachment(self.holding(epoch, |s| {
                    s.snapshots_holding(DeletionTarget::Attachment(handle))
                })?))
            }
            WsAction::SaveAttachment(_) => Some(ConfirmKind::SaveAttachment),
            WsAction::SaveArchiveFile(..) => Some(ConfirmKind::SaveAttachment),
            WsAction::ArchiveToFiles(handle) => crate::archive::declared(*handle)
                .filter(|&n| n > crate::documents::LARGE_ATTACHMENT)
                .map(ConfirmKind::LargeAttachment),
            WsAction::FileDelete(_) => {
                crate::file_ops::confirm(self, epoch, action).map(ConfirmKind::DeleteFolder)
            }
            WsAction::TaskClearDone => {
                crate::task_ops::confirm(self, epoch, action).map(ConfirmKind::ClearDone)
            }
            WsAction::FileAdd(_) => self
                .peek(epoch, crate::documents::attachment_size)
                .ok_or(AppError::InvalidInput)?
                .filter(|&n| n > crate::documents::LARGE_ATTACHMENT)
                .map(ConfirmKind::LargeAttachment),
            // Several files ask once, for all of them together.
            WsAction::FileAddPaths(_, paths) => Some(
                paths
                    .iter()
                    .filter_map(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .fold(0u64, u64::saturating_add),
            )
            .filter(|&n| n > crate::documents::LARGE_ATTACHMENT)
            .map(ConfirmKind::LargeAttachment),
            WsAction::AddAttachment(_) => self
                .peek(epoch, crate::documents::attachment_size)
                .ok_or(AppError::InvalidInput)?
                .filter(|&n| n > crate::documents::LARGE_ATTACHMENT)
                .map(ConfirmKind::LargeAttachment),
            WsAction::ExportArchive(true) => Some(ConfirmKind::SelfContained),
            WsAction::Resolve(record, version) => {
                let final_delete = self
                    .read(epoch, |s| crate::ops::is_final_deletion(s, record, version))
                    .ok_or(AppError::InvalidInput)??;
                Some(ConfirmKind::Resolve(final_delete))
            }
            WsAction::RestoreHistory(_, _, true) => Some(ConfirmKind::RestoreConflicts),
            WsAction::DeleteOldSnapshots => {
                let n = self
                    .peek(epoch, |ws| ws.old_snapshots.len())
                    .ok_or(AppError::InvalidInput)?;
                Some(ConfirmKind::OldSnapshots(n))
            }
            WsAction::DeleteSnapshot(_) => Some(ConfirmKind::DeleteSnapshots(1, None)),
            WsAction::DeleteAllSnapshots => {
                let (n, bytes) = self
                    .read(epoch, |s| {
                        Ok((s.snapshots()?.snapshots.len(), s.storage()?.snapshot_bytes))
                    })
                    .ok_or(AppError::InvalidInput)??;
                (n > 0).then_some(ConfirmKind::DeleteSnapshots(n, Some(bytes)))
            }
            _ => None,
        })
    }
    /// How many snapshots hold what a deletion would delete (0007 §3.3).
    fn holding(
        &self,
        epoch: FormEpoch,
        count: impl FnOnce(&Session) -> Result<usize, CoreError>,
    ) -> Result<usize, AppError> {
        self.read(epoch, count).ok_or(AppError::InvalidInput)?
    }
    /// Run one vault operation on the single worker. Lock cancels it; a late
    /// result from an older lock generation is dropped, never applied.
    pub(crate) fn run_op<F>(
        &self,
        epoch: FormEpoch,
        retry: Option<WsAction>,
        op: F,
    ) -> Result<(), AppError>
    where
        F: FnOnce(&Session, &CancelToken, &Controller) -> Result<Apply, AppError> + Send + 'static,
    {
        self.run_op_with(epoch, retry, false, op)
    }
    /// [`Self::run_op`] for work the app starts by itself (storing a made
    /// thumbnail): it is not activity, and it keeps the notice and error
    /// shown; its own failure is dropped.
    pub(crate) fn run_background<F>(&self, epoch: FormEpoch, op: F) -> Result<(), AppError>
    where
        F: FnOnce(&Session, &CancelToken, &Controller) -> Result<Apply, AppError> + Send + 'static,
    {
        self.run_op_with(epoch, None, true, op)
    }
    fn run_op_with<F>(
        &self,
        epoch: FormEpoch,
        retry: Option<WsAction>,
        quiet: bool,
        op: F,
    ) -> Result<(), AppError>
    where
        F: FnOnce(&Session, &CancelToken, &Controller) -> Result<Apply, AppError> + Send + 'static,
    {
        let mut s = self.state();
        if s.epoch != epoch.0 || s.phase != Phase::Unlocked {
            return Err(AppError::InvalidInput);
        }
        if self.0.working.swap(true, Ordering::SeqCst) {
            return Err(AppError::Busy);
        }
        let worker = Worker(self.0.clone());
        let Some(session) = s.session.clone() else {
            return Err(AppError::InvalidInput);
        };
        let token = s.cancel.clone();
        let generation = s.lock_gen;
        s.op_running = true;
        s.op_started = Some(Instant::now());
        if !quiet {
            s.active = Instant::now();
        }
        // No revision bump here: screens redraw when the result lands, so a
        // quick operation causes one redraw with fresh data instead of a
        // redraw while reads are refused (plan 0044). Slow ones show as busy
        // through `View::busy_shown`.
        if let Some(ws) = s.workspace.as_mut().filter(|_| !quiet) {
            ws.error = None;
            ws.notice = None;
            ws.report = None;
        }
        drop(s);
        let controller = self.clone();
        std::thread::Builder::new()
            .name("qv-app-op".into())
            .spawn(move || {
                let _wake = crate::controller::WakeOnDrop;
                let result = op(&session, &token, &controller);
                // A change saved without its snapshot says so (0007 §3.3).
                let skipped = session.take_snapshot_skipped().is_some();
                let mut s = controller.state();
                if s.lock_gen != generation || token.is_cancelled() {
                    drop(result);
                    drop(s);
                    drop(worker);
                    return;
                }
                s.op_running = false;
                s.revision = s.revision.wrapping_add(1);
                if !quiet {
                    s.active = Instant::now();
                }
                // Release the permit before applying so the next action may start.
                drop(worker);
                if quiet && result.is_err() {
                    return;
                }
                if let Ok(apply) = result {
                    apply(&mut s);
                    if skipped && let Some(ws) = s.workspace.as_mut() {
                        ws.notice = Some(SNAPSHOT_SKIPPED);
                    }
                    return;
                }
                if let Some(ws) = s.workspace.as_mut() {
                    match result {
                        Ok(_) => {}
                        Err(AppError::Core(CoreError::SnapshotOverBudget { needed }))
                            if retry.is_some() =>
                        {
                            if let Some(action) = retry {
                                ws.pending = Some(Pending {
                                    kind: ConfirmKind::OverBudget(needed),
                                    action,
                                    over_budget: true,
                                    keep: false,
                                });
                            }
                        }
                        Err(e) => ws.error = Some(e),
                    }
                }
            })
            .map_err(|_| {
                self.0.working.store(false, Ordering::SeqCst);
                self.state().op_running = false;
                AppError::Unavailable
            })?;
        Ok(())
    }
    /// Store a revealed value for 30 s, replacing any other.
    pub(crate) fn set_reveal(ws: &mut Workspace, key: RevealKey, value: SecretBytes) {
        ws.reveal = Some((key, value, Instant::now()));
    }
    pub(crate) fn hide(ws: &mut Workspace) {
        ws.reveal = None;
    }
    /// Start a clipboard hold, replacing (and cancelling) any previous one.
    /// The value never reaches the progress callback.
    pub(crate) fn start_clip(
        &self,
        epoch: FormEpoch,
        value: SecretBytes,
        session: Option<Arc<Session>>,
    ) -> Result<(), AppError> {
        if !self.0.services.status().clipboard {
            return Err(AppError::ClipboardUnavailable);
        }
        let cancel = CancelToken::new();
        let remaining = Arc::new(AtomicU64::new(CLIPBOARD_FOR.as_secs()));
        let generation = {
            let mut s = self.state();
            if s.epoch != epoch.0 || s.phase != Phase::Unlocked {
                return Err(AppError::InvalidInput);
            }
            let generation = s.lock_gen;
            let ws = s.workspace.as_mut().ok_or(AppError::InvalidInput)?;
            if let Some(old) = ws.clip.replace(Clip {
                cancel: cancel.clone(),
                remaining: remaining.clone(),
            }) {
                old.cancel.cancel();
            }
            s.revision = s.revision.wrapping_add(1);
            generation
        };
        let services = self.0.services.clone();
        let controller = self.clone();
        let mine = cancel.clone();
        std::thread::Builder::new()
            .name("qv-app-clipboard".into())
            .spawn(move || {
                let _wake = crate::controller::WakeOnDrop;
                let counter = remaining.clone();
                let mut progress = move |left: u64| {
                    counter.store(left, Ordering::SeqCst);
                    Ok(())
                };
                let result = match session {
                    Some(session) => session
                        .hold_clipboard(
                            services.clipboard(),
                            value,
                            CLIPBOARD_FOR,
                            Some(&mine),
                            &mut progress,
                        )
                        .map_err(AppError::from),
                    None => {
                        let token = mine.clone();
                        services
                            .clipboard()
                            .hold(
                                value,
                                CLIPBOARD_FOR,
                                Arc::new(move || token.is_cancelled()),
                                &mut progress,
                            )
                            .map_err(|e| match e {
                                qv_core::platform::PlatformError::ClipboardReplaced => {
                                    AppError::Core(CoreError::ClipboardReplaced)
                                }
                                qv_core::platform::PlatformError::Unavailable => {
                                    AppError::ClipboardUnavailable
                                }
                                _ => AppError::ClipboardFailed,
                            })
                    }
                };
                let mut s = controller.state();
                if s.lock_gen != generation {
                    return;
                }
                if let Some(ws) = s.workspace.as_mut()
                    && ws
                        .clip
                        .as_ref()
                        .is_some_and(|c| Arc::ptr_eq(&c.remaining, &remaining))
                {
                    ws.clip = None;
                    // The countdown toast is the only copy feedback (plan 0054).
                    // Another copy replacing ours is not a failure (plan 0069).
                    match result {
                        _ if mine.is_cancelled() => {}
                        Ok(()) => {}
                        Err(AppError::Core(CoreError::ClipboardReplaced)) => {
                            ws.notice = Some(CLIPBOARD_REPLACED);
                        }
                        Err(
                            AppError::ClipboardUnavailable | AppError::Core(CoreError::NotAllowed),
                        ) => ws.error = Some(AppError::ClipboardUnavailable),
                        Err(_) => ws.error = Some(AppError::ClipboardFailed),
                    }
                    s.revision = s.revision.wrapping_add(1);
                }
            })
            .map_err(|_| AppError::Unavailable)?;
        Ok(())
    }
    /// The pending confirmation, if any.
    pub fn pending(&self, epoch: FormEpoch) -> Option<ConfirmKind> {
        self.peek(epoch, Workspace::pending).flatten()
    }
}
/// Apply one bounded input. Unprotected entry values update the draft;
/// protected replacements stay separate until save; blank means unchanged.
fn apply_input(ws: &mut Workspace, field: WsField, value: &str) -> Result<(), AppError> {
    let text = |v: &str| qv_core::Text::new(v).map_err(|_| AppError::InvalidInput);
    match field {
        WsField::TaskTitle | WsField::TaskNotes | WsField::TaskDue => {
            let form = ws.task_form.as_mut().ok_or(AppError::InvalidInput)?;
            let entry = form.draft.entry_mut();
            match field {
                WsField::TaskTitle => entry.title = text(value)?,
                WsField::TaskNotes => {
                    entry.notes = (!value.is_empty()).then(|| text(value)).transpose()?;
                }
                _ => {
                    entry.expires_at = if value.is_empty() {
                        None
                    } else {
                        Some(crate::tasks::due_at(value).ok_or(AppError::InvalidInput)?)
                    };
                }
            }
            Ok(())
        }
        WsField::Title
        | WsField::TypeHint
        | WsField::Notes
        | WsField::FieldName(_)
        | WsField::FieldValue(_) => {
            let form = ws.entry_form.as_mut().ok_or(AppError::InvalidInput)?;
            let entry = form.draft.entry_mut();
            match field {
                WsField::Title => entry.title = text(value)?,
                WsField::TypeHint => entry.type_hint = text(value)?,
                WsField::Notes => {
                    if form.notes_too_large {
                        return Err(AppError::TooLargeForApp);
                    }
                    entry.notes = (!value.is_empty()).then(|| text(value)).transpose()?;
                }
                WsField::FieldName(i) => {
                    let f = entry
                        .fields
                        .get_mut(usize::from(i))
                        .ok_or(AppError::InvalidInput)?;
                    if value.is_empty() {
                        return Err(AppError::InvalidInput);
                    }
                    f.name = text(value)?;
                }
                WsField::FieldValue(i) => {
                    if form.too_large.contains(&i) {
                        return Err(AppError::TooLargeForApp);
                    }
                    let f = entry
                        .fields
                        .get_mut(usize::from(i))
                        .ok_or(AppError::InvalidInput)?;
                    if f.protected {
                        return Err(AppError::InvalidInput);
                    }
                    f.value =
                        qv_core::FieldValue::text(value).map_err(|_| AppError::InvalidInput)?;
                }
                _ => {}
            }
            Ok(())
        }
        WsField::Replacement(i) => {
            let form = ws.entry_form.as_mut().ok_or(AppError::InvalidInput)?;
            if usize::from(i) >= form.draft.entry().fields.len() {
                return Err(AppError::InvalidInput);
            }
            if form.too_large.contains(&i) {
                return Err(AppError::TooLargeForApp);
            }
            // Typing wins over a fill the page has not drawn yet (plan 0078).
            form.loaded.retain(|g| *g != i);
            form.fills.remove(&i);
            let replacement = (!value.is_empty())
                .then(|| protect(value.as_bytes()))
                .transpose()?;
            // A "show" of this input stays on for its 30 s while typing: the
            // revealed copy follows the input instead of going stale.
            if let Some(r) = ws
                .reveal
                .as_mut()
                .filter(|r| r.0 == RevealKey::Replacement(i))
            {
                match &replacement {
                    Some(v) => r.1 = protect(v.expose_secret())?,
                    None => ws.reveal = None,
                }
            }
            match replacement {
                Some(v) => form.replacements.insert(i, v),
                None => form.replacements.remove(&i),
            };
            Ok(())
        }
        WsField::NoteTitle | WsField::NoteText => {
            let shown = matches!(
                (&ws.screen, &ws.note),
                (Screen::Note(h), Some(n)) if *h == n.entry && n.read_only.is_none()
            );
            if !shown {
                return Err(AppError::InvalidInput);
            }
            if ws.input(field) != value.as_bytes() {
                ws.inputs.insert(field, protect(value.as_bytes())?);
                if let Some(n) = ws.note.as_mut() {
                    n.changed();
                }
            }
            Ok(())
        }
        WsField::GroupName => {
            let form = ws.group_form.as_mut().ok_or(AppError::InvalidInput)?;
            if value.is_empty() {
                return Err(AppError::InvalidInput);
            }
            form.draft.group_mut().name = text(value)?;
            Ok(())
        }
        WsField::GenLength | WsField::GenWords => {
            let n: u32 = value.parse().map_err(|_| AppError::InvalidInput)?;
            match (field, ws.generator.mode) {
                (WsField::GenWords, _) => ws.generator.words = n,
                (_, GenMode::Pin) => ws.generator.pin = n,
                _ => ws.generator.length = n,
            }
            Ok(())
        }
        WsField::GenSeparator => {
            let mut chars = value.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => ws.generator.separator = c,
                _ => return Err(AppError::InvalidInput),
            }
            Ok(())
        }
        WsField::GenExclude => {
            ws.generator.exclude = zeroize::Zeroizing::new(value.to_owned());
            Ok(())
        }
        WsField::VaultName | WsField::Description | WsField::HistoryDepth | WsField::TrashDays => {
            let draft = ws.settings.as_mut().ok_or(AppError::InvalidInput)?;
            let meta = draft.meta_mut();
            match field {
                WsField::VaultName => {
                    if value.is_empty() {
                        return Err(AppError::InvalidInput);
                    }
                    meta.name = text(value)?;
                }
                WsField::Description => {
                    meta.description = (!value.is_empty()).then(|| text(value)).transpose()?;
                }
                WsField::HistoryDepth => {
                    meta.settings.history_depth = parse_opt(value)?;
                }
                _ => meta.settings.trash_retention_days = parse_opt(value)?,
            }
            Ok(())
        }
        _ => {
            if value.is_empty() {
                ws.inputs.remove(&field);
            } else {
                ws.inputs.insert(field, protect(value.as_bytes())?);
            }
            Ok(())
        }
    }
}
fn parse_opt(value: &str) -> Result<Option<u32>, AppError> {
    if value.is_empty() {
        return Ok(None);
    }
    value.parse().map(Some).map_err(|_| AppError::InvalidInput)
}
#[cfg(test)]
pub(crate) fn backdate_reveal(ws: &mut Workspace, by: Duration) {
    if let Some(r) = ws.reveal.as_mut() {
        r.2 = r.2.checked_sub(by).unwrap_or(r.2);
    }
}
#[cfg(test)]
pub(crate) fn backdate_generated(ws: &mut Workspace, by: Duration) {
    if let Some(g) = ws.generated.as_mut() {
        g.1 = g.1.checked_sub(by).unwrap_or(g.1);
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;

    // Owner report (plan 0068): notices go away by themselves.
    #[test]
    fn notices_expire_after_their_reading_time_and_restart_when_replaced() {
        let mut ws = Workspace::new(false);
        let t0 = Instant::now();
        assert!(!ws.expire_notice(t0), "nothing to expire");
        ws.notice = Some("Saved");
        assert!(!ws.expire_notice(t0), "first seen starts the time");
        assert!(!ws.expire_notice(t0 + Duration::from_millis(3900)));
        assert!(ws.expire_notice(t0 + Duration::from_secs(4)));
        assert_eq!(ws.notice, None);
        // A different notice restarts the time; Undo keeps it longer and
        // goes with it.
        ws.notice = Some("Saved");
        assert!(!ws.expire_notice(t0));
        ws.notice = Some("Moved to the trash.");
        ws.undo = Some(Undo::Entries(Vec::new()));
        assert!(!ws.expire_notice(t0 + Duration::from_secs(3)));
        assert!(!ws.expire_notice(t0 + Duration::from_secs(10)));
        assert!(ws.expire_notice(t0 + Duration::from_secs(11)));
        assert_eq!((ws.notice, ws.undo.is_none()), (None, true));
        // Long instructions stay long enough to read; never past 12 s.
        assert_eq!(notice_for(&"x".repeat(96), false), Duration::from_secs(8));
        assert_eq!(notice_for(&"x".repeat(400), false), Duration::from_secs(12));
        assert_eq!(notice_for("Saved", true), Duration::from_secs(8));
    }
}
