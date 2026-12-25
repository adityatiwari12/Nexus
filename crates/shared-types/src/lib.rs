//! Contracts that cross the boundary between the Rust engine and the UI.
//!
//! TypeScript definitions are generated from these types by `cargo test`
//! into `apps/desktop/src/ipc/bindings`. CI fails if they are out of date.

mod error;
mod listing;
mod places;

pub use error::{ErrorCode, NexusError};
pub use listing::{
    DirectoryPage, Entry, EntryKind, EntryRef, ListRequest, Location, LocationInfo, OpenRequest,
    PageRequest, PathSegment, SortDirection, SortKey, ViewOptions,
};
pub use places::{KnownFolder, KnownFolderKind, Places, Volume, VolumeKind};
