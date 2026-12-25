use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::FileSource;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum EntryKind {
    Directory,
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum SortKey {
    /// Best match first. Only search results have such an order.
    Relevance,
    Name,
    Modified,
    Type,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// How a listing is presented. Changing it never touches the disk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ViewOptions {
    pub sort: SortKey,
    pub direction: SortDirection,
    pub show_hidden: bool,
    /// Shows only names containing this text, ignoring case. Empty shows all.
    pub filter: String,
}

/// Refers to one entry of a listing the engine has already produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct EntryRef {
    #[ts(type = "number")]
    pub listing_id: u64,
    pub entry_id: u32,
}

/// Where to navigate: a path typed by the user, or an entry they activated.
/// Entries resolve to the exact native name, which text cannot always express.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[ts(export)]
pub enum Location {
    Path { path: String },
    Entry { entry: EntryRef },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ListRequest {
    /// Chosen by the caller so the request can be cancelled.
    pub request_id: String,
    pub location: Location,
    pub view: ViewOptions,
    pub page_size: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PageRequest {
    #[ts(type = "number")]
    pub listing_id: u64,
    pub view: ViewOptions,
    pub offset: u32,
    pub page_size: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct OpenRequest {
    pub entry: EntryRef,
    /// The user agreed to download a cloud-only file.
    pub allow_hydration: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Entry {
    /// Unique within its listing and unaffected by sorting.
    pub id: u32,
    /// For display only; unpaired surrogates are replaced.
    pub name: String,
    /// The folder a search result is in, for display.
    pub folder: Option<String>,
    pub kind: EntryKind,
    /// Lowercase, without the dot. Empty for folders and extensionless files.
    pub extension: String,
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    /// Milliseconds since the Unix epoch.
    #[ts(type = "number | null")]
    pub modified_ms: Option<i64>,
    pub hidden: bool,
    /// A symbolic link, junction or other name surrogate.
    pub link: bool,
    /// Contents are not stored on this device.
    pub cloud_only: bool,
    /// Found by its text, not by its name.
    pub in_text: bool,
    /// Where it was downloaded from. Only set in the list of downloads.
    pub source: Option<FileSource>,
    /// Files of one group have the same content. Only set in the list of
    /// duplicates.
    pub group: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PathSegment {
    pub label: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocationInfo {
    pub path: String,
    pub name: String,
    /// Root first; the last segment is this location.
    pub segments: Vec<PathSegment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DirectoryPage {
    #[ts(type = "number")]
    pub listing_id: u64,
    /// Search results have no path and no segments.
    pub location: LocationInfo,
    pub offset: u32,
    /// Entries visible with the requested options.
    pub total: u32,
    /// Entries left out because hidden items are not shown.
    pub hidden_count: u32,
    /// Entries the system reported but whose metadata could not be read.
    pub unreadable_count: u32,
    pub entries: Vec<Entry>,
}
