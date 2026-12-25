use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ViewOptions;

/// How much the searchable files in one folder take up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StorageReport {
    /// Missing for the overview of all searchable places.
    pub path: Option<String>,
    /// The folder around it, or missing if that is the overview.
    pub parent: Option<String>,
    #[ts(type = "number")]
    pub bytes: u64,
    pub files: u32,
    /// Largest first. Small ones may be left out.
    pub items: Vec<StorageItem>,
    pub left_out: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StorageItem {
    pub name: String,
    pub path: String,
    pub directory: bool,
    /// Files that are stored online only count as nothing.
    #[ts(type = "number")]
    pub bytes: u64,
    pub files: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum DuplicatesChange {
    /// Compares the files in a folder, or in all searchable places.
    Start {
        folder: Option<String>,
    },
    Stop,
}

/// The latest comparison of files.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DuplicatesStatus {
    pub running: bool,
    /// The user stopped it early, so there may be more.
    pub stopped: bool,
    /// Missing if nothing was compared yet.
    #[ts(type = "number | null")]
    pub finished_ms: Option<i64>,
    pub folder: Option<String>,
    /// Smaller files are not compared.
    #[ts(type = "number")]
    pub least_bytes: u64,
    #[ts(type = "number")]
    pub checked_bytes: u64,
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// Files that have at least one copy.
    pub groups: u32,
    /// What all copies but one take up.
    #[ts(type = "number")]
    pub extra_bytes: u64,
    /// Files that could not be read or changed meanwhile.
    pub skipped: u32,
    /// Changes whenever the list could differ.
    pub generation: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct DuplicatesRequest {
    pub request_id: String,
    pub view: ViewOptions,
    pub page_size: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CopiesRequest {
    #[ts(type = "number")]
    pub listing_id: u64,
    pub view: ViewOptions,
}
