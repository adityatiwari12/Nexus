use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{DirectoryPage, Location, ViewOptions};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SearchRequest {
    /// Chosen by the caller so the request can be cancelled.
    pub request_id: String,
    /// What the user typed. It alone decides the filters.
    pub text: String,
    /// Searches only inside this folder.
    pub scope: Option<String>,
    pub view: ViewOptions,
    pub page_size: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ChipKind {
    Type,
    Date,
    Size,
    Place,
    Source,
    /// Names containing this text are left out.
    Exclude,
    /// Files of programs are listed like all others.
    Tools,
    /// A connecting word that was not searched for.
    Ignored,
}

/// Another reading of the same words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChipChoice {
    pub label: String,
    /// Replaces the words of the chip.
    pub text: String,
}

/// How Nexus understood part of the search text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Chip {
    pub kind: ChipKind,
    pub label: String,
    /// The words it came from, in UTF-16 units as JavaScript counts them.
    pub start: u32,
    pub end: u32,
    /// A limit of this filter the user should know about.
    pub note: Option<String>,
    pub choices: Vec<ChipChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SearchPage {
    /// The best matches, which can be paged and acted on like a folder.
    pub page: DirectoryPage,
    pub chips: Vec<Chip>,
    /// Lowercase text that matching names contain, to point it out.
    pub terms: Vec<String>,
    /// Every match, including any beyond the ones that can be paged.
    pub matches: u32,
    /// Further matches that belong to programs and are left out, because
    /// nothing in the search names them.
    pub tool_files: u32,
    /// Nothing matched exactly; these names are spelled similarly.
    pub similar: bool,
    /// Whether the requested scope is part of a searchable location.
    pub scope_covered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RootState {
    /// Being read for the first time, so results are incomplete.
    Scanning,
    /// Searchable, while changes made in the meantime are looked for.
    Checking,
    Ready,
    /// Searchable, except for folders that could not be read.
    Partial,
    /// Disconnected or missing. Its files are left out of results.
    Offline,
    Paused,
}

/// A folder the user made searchable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct IndexRoot {
    pub path: String,
    pub name: String,
    pub state: RootState,
    pub items: u32,
    /// Folders Windows did not let Nexus read.
    pub unreadable: u32,
    /// Changes are noticed as they happen, not only by regular checks.
    pub watched: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct IndexStatus {
    /// False until the saved index has been loaded.
    pub loaded: bool,
    pub paused: bool,
    pub roots: Vec<IndexRoot>,
    /// Folders inside the roots that are left out.
    pub excluded: Vec<String>,
    /// Changes whenever results could differ.
    pub generation: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[ts(export)]
pub enum IndexChange {
    /// Makes a folder searchable.
    Include {
        location: Location,
    },
    /// Leaves out a folder inside a searchable one.
    Exclude {
        location: Location,
    },
    /// Forgets an included or excluded folder.
    Remove {
        path: String,
    },
    Pause,
    Resume,
    /// Reads everything again.
    Rescan,
}
