use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{Selection, ViewOptions};

/// How sure Nexus is about where a file came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Confidence {
    /// The browser reported this very download.
    Confirmed,
    /// Judged by the mark Windows keeps with downloaded files, or by the name.
    /// Both can be missing or wrong.
    Inferred,
    /// The user said so.
    Assigned,
}

/// Where a file came from: an app, or the name of a site.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FileSource {
    pub label: String,
    pub confidence: Confidence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FileType {
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Image,
    Video,
    Audio,
    Archive,
    Application,
}

/// What a rule does with a download it applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RuleMode {
    /// Suggests the folder and waits for the user.
    Review,
    /// Moves a download by itself, if the browser reported it as complete.
    /// Otherwise the same as `Review`.
    Move,
    /// Keeps later rules away from it.
    Leave,
}

/// Rules are tried in order, and only the first that applies counts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct DownloadRule {
    /// Zero for a new rule.
    pub id: u32,
    pub enabled: bool,
    /// Any source if missing, even an unknown one.
    pub source: Option<String>,
    /// Ignores sources that are only inferred.
    pub confirmed_only: bool,
    /// Any type if this and `extensions` are empty.
    pub types: Vec<FileType>,
    /// Lowercase, without the dot.
    pub extensions: Vec<String>,
    pub mode: RuleMode,
    /// Below the downloads folder. `{source}`, `{type}`, `{year}` and
    /// `{month}` are filled in.
    pub folder: String,
}

/// A download that waits for the user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Proposal {
    pub id: u32,
    pub name: String,
    pub source: Option<FileSource>,
    /// Below the downloads folder.
    pub folder: String,
    /// Why it was not moved by itself, if a rule wanted that.
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SourceCount {
    /// Missing for files of unknown origin.
    pub label: Option<String>,
    pub files: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BrowserLink {
    pub name: String,
    /// Allowed to start Nexus. Says nothing about the extension in it.
    pub connected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadsStatus {
    pub enabled: bool,
    /// The followed folder, or the one Windows uses for downloads.
    pub folder: Option<String>,
    /// Why the folder can't be followed at the moment.
    pub problem: Option<String>,
    pub total: u32,
    /// Most files first; files of unknown origin last.
    pub sources: Vec<SourceCount>,
    /// The oldest ones; `waiting` counts them all.
    pub proposals: Vec<Proposal>,
    pub waiting: u32,
    pub rules: Vec<DownloadRule>,
    pub browsers: Vec<BrowserLink>,
    /// Where the browser extension is, once a browser is connected.
    pub extension_folder: Option<String>,
    /// When a browser last reported a download.
    #[ts(type = "number | null")]
    pub last_report_ms: Option<i64>,
    /// Changes whenever the list of downloads could differ.
    pub generation: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum DownloadsChange {
    /// Starts to follow a folder, or the one Windows uses for downloads.
    Enable {
        folder: Option<String>,
    },
    /// Forgets everything except the rules.
    Disable,
    Connect,
    Disconnect,
    SaveRule {
        rule: DownloadRule,
    },
    DeleteRule {
        id: u32,
    },
    /// Tries a rule one step earlier.
    RaiseRule {
        id: u32,
    },
    /// Suggests what a rule would do with files that are already there.
    Propose {
        rule_id: u32,
    },
    Accept {
        ids: Vec<u32>,
    },
    Dismiss {
        ids: Vec<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct DownloadsRequest {
    pub request_id: String,
    /// All files if missing. Empty for files of unknown origin.
    pub source: Option<String>,
    pub view: ViewOptions,
    pub page_size: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AssignRequest {
    pub selection: Selection,
    /// Unknown if missing.
    pub source: Option<String>,
}

/// What a rule would do with the files that are there now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RulePreview {
    pub matches: u32,
    /// The newest few.
    pub examples: Vec<Proposal>,
}
