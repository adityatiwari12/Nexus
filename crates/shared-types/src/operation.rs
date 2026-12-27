use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{EntryKind, EntryRef, NexusError, ViewOptions};

/// Several entries of one listing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Selection {
    #[ts(type = "number")]
    pub listing_id: u64,
    pub entry_ids: Vec<u32>,
}

/// Asks for the identifiers at positions `start..end` of a view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct EntryIdsRequest {
    #[ts(type = "number")]
    pub listing_id: u64,
    pub view: ViewOptions,
    pub start: u32,
    pub end: u32,
}

/// Asks where entries with these names appear in a view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LocateRequest {
    #[ts(type = "number")]
    pub listing_id: u64,
    pub view: ViewOptions,
    pub names: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EntryPosition {
    pub id: u32,
    pub index: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ClipboardRequest {
    pub selection: Selection,
    /// Pasting moves the files instead of copying them.
    pub cut: bool,
}

/// What pasting would do now. Contains no paths.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClipboardState {
    pub count: u32,
    pub cut: bool,
    /// Changes whenever any program changes the clipboard.
    pub sequence: u32,
}

/// Pastes the files on the clipboard into the folder of a listing. The engine
/// reads the clipboard itself, so the interface never supplies source paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PasteRequest {
    #[ts(type = "number")]
    pub listing_id: u64,
    /// The user agreed to download cloud-only files.
    pub allow_hydration: bool,
    /// Pastes only if the clipboard still holds what the user agreed to.
    pub sequence: Option<u32>,
}

/// Copies or moves listed entries to the folder of another listing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct TransferRequest {
    pub selection: Selection,
    /// The listing of the folder to put them in.
    #[ts(type = "number")]
    pub listing_id: u64,
    #[serde(rename = "move")]
    pub is_move: bool,
    /// The user agreed to download cloud-only files.
    pub allow_hydration: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct DeleteRequest {
    pub selection: Selection,
    /// The user confirmed deletion without the Recycle Bin.
    pub permanent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct RenameRequest {
    pub entry: EntryRef,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum OperationKind {
    Copy,
    Move,
    Recycle,
    Delete,
    Rename,
    CreateFolder,
    Undo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum OperationState {
    Queued,
    Running,
    /// Waiting for the user to decide about `conflict`.
    AwaitingDecision,
    Succeeded,
    /// Some items were left out; see `failures` and `skipped`.
    Partial,
    Failed,
    Cancelled,
    /// Nexus stopped before the operation finished.
    Interrupted,
}

impl OperationState {
    pub fn is_finished(self) -> bool {
        !matches!(self, Self::Queued | Self::Running | Self::AwaitingDecision)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ItemDetails {
    pub kind: EntryKind,
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    #[ts(type = "number | null")]
    pub modified_ms: Option<i64>,
}

/// An item with the wanted name already exists at the destination.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Conflict {
    /// Identifies this question within its operation.
    pub id: u32,
    pub name: String,
    pub incoming: ItemDetails,
    pub existing: ItemDetails,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ConflictAction {
    /// Gives the incoming item a numbered name.
    KeepBoth,
    /// Moves the existing item to the Recycle Bin first.
    Replace,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ResolveRequest {
    #[ts(type = "number")]
    pub operation_id: i64,
    pub conflict_id: u32,
    pub action: ConflictAction,
    /// Answers every later conflict of this operation the same way.
    pub apply_to_all: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Failure {
    pub name: String,
    pub error: NexusError,
}

/// A change to files, from the moment it is requested until it is history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Operation {
    #[ts(type = "number")]
    pub id: i64,
    pub kind: OperationKind,
    pub state: OperationState,
    /// Name of the first item, for display.
    pub name: String,
    /// Name of the destination folder, or the new name of a renamed item.
    pub destination: Option<String>,
    pub total_items: u32,
    pub done_items: u32,
    pub skipped: u32,
    /// Zero while unknown, and for operations that move no data.
    #[ts(type = "number")]
    pub total_bytes: u64,
    #[ts(type = "number")]
    pub done_bytes: u64,
    pub conflict: Option<Conflict>,
    pub failed: u32,
    /// The first failures; `failed` counts them all.
    pub failures: Vec<Failure>,
    pub can_undo: bool,
    #[ts(type = "number")]
    pub started_ms: i64,
    #[ts(type = "number | null")]
    pub finished_ms: Option<i64>,
}

/// Sent to the interface while operations run, at most about ten times a
/// second for each operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum OperationEvent {
    Changed {
        operation: Box<Operation>,
        /// Folders whose contents changed. Set once the operation finishes.
        folders: Vec<String>,
        /// Names of new items. Empty if there are too many to list.
        created: Vec<String>,
    },
    /// The window was asked to close while operations are running.
    CloseRequested,
}

/// Something Windows does with items, in a window of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ShellAction {
    Properties,
    /// Lets the user choose a program, for one file.
    OpenWith,
    ShowInExplorer,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ShellRequest {
    pub selection: Selection,
    pub action: ShellAction,
}

/// Which folder a pane shows now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct WatchRequest {
    /// 0 or 1.
    pub pane: u8,
    #[ts(type = "number | null")]
    pub listing_id: Option<u64>,
    /// Grows with every request. An older one is ignored.
    #[ts(type = "number")]
    pub sequence: u64,
}

/// What letting go of dragged files would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DragEffect {
    None,
    Copy,
    Move,
}

/// Files that are dragged over the window, from Nexus or another program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum DragEvent {
    /// In pixels of the screen, from the corner of the window.
    Over {
        x: i32,
        y: i32,
        /// How many files and folders are dragged.
        count: u32,
        effect: DragEffect,
    },
    Leave,
    Dropped {
        x: i32,
        y: i32,
        /// Names the files in a [`DropRequest`].
        drag: u32,
    },
}

/// Puts the files that were dropped last into a folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct DropRequest {
    pub drag: u32,
    pub folder: String,
    /// The user agreed to download cloud-only files.
    pub allow_hydration: bool,
}
