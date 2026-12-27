//! Contracts that cross the boundary between the Rust engine and the UI.
//!
//! TypeScript definitions are generated from these types by `cargo test`
//! into `apps/desktop/src/ipc/bindings`. CI fails if they are out of date.

mod content;
mod diagnostics;
mod document;
mod downloads;
mod error;
mod listing;
mod operation;
mod places;
mod search;
mod storage;
mod usage;

pub use content::{
    ContentChange, ContentState, ContentStatus, ExcerptsRequest, Preview, PreviewPieceRequest,
    PreviewRequest, ThumbnailsRequest, UnreadCounts,
};
pub use diagnostics::{DataPart, Diagnostics};
pub use document::{DocumentLayout, PageSize};
pub use downloads::{
    AssignRequest, BrowserLink, Confidence, DownloadRule, DownloadsChange, DownloadsRequest,
    DownloadsStatus, FileSource, FileType, Proposal, RuleMode, RulePreview, SourceCount,
};
pub use error::{ErrorCode, NexusError};
pub use listing::{
    DirectoryPage, Entry, EntryKind, EntryRef, ListRequest, Location, LocationInfo, OpenRequest,
    PageRequest, PathSegment, SortDirection, SortKey, ViewOptions,
};
pub use operation::{
    ClipboardRequest, ClipboardState, Conflict, ConflictAction, DeleteRequest, DragEffect,
    DragEvent, DropRequest, EntryIdsRequest, EntryPosition, Failure, ItemDetails, LocateRequest,
    Operation, OperationEvent, OperationKind, OperationState, PasteRequest, RenameRequest,
    ResolveRequest, Selection, ShellAction, ShellRequest, TransferRequest, WatchRequest,
};
pub use places::{KnownFolder, KnownFolderKind, Opening, Places, Volume, VolumeKind};
pub use search::{
    Chip, ChipChoice, ChipKind, IndexChange, IndexRoot, IndexStatus, RootState, SearchPage,
    SearchRequest,
};
pub use storage::{
    CopiesRequest, DuplicatesChange, DuplicatesRequest, DuplicatesStatus, StorageItem,
    StorageReport,
};
pub use usage::SystemUsage;
