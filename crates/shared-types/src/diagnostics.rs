use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Facts about Nexus itself that help to explain a problem.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Diagnostics {
    pub version: String,
    /// The build of Windows, or missing if Windows did not tell.
    pub windows: Option<String>,
    /// The version of WebView2.
    pub web_view: Option<String>,
    /// Where Nexus keeps everything it knows. Shown, but not in reports.
    pub data_folder: String,
    pub data: Vec<DataPart>,
}

/// Something Nexus keeps in its own folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DataPart {
    pub name: String,
    #[ts(type = "number")]
    pub bytes: u64,
}
