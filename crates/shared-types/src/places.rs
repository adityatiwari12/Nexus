use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A folder that Windows or another program asks Nexus to show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Opening {
    /// Nothing for the first view.
    pub folder: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum KnownFolderKind {
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
}

impl KnownFolderKind {
    /// The name the interface shows and a search can mention.
    pub fn name(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Documents => "Documents",
            Self::Downloads => "Downloads",
            Self::Pictures => "Pictures",
            Self::Music => "Music",
            Self::Videos => "Videos",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct KnownFolder {
    pub kind: KnownFolderKind,
    pub path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum VolumeKind {
    Fixed,
    Removable,
    Network,
    Optical,
    Ram,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Volume {
    /// Root path such as `C:\`.
    pub path: String,
    pub label: String,
    pub kind: VolumeKind,
    pub file_system: String,
    /// `None` when the volume is not ready or was deliberately not queried.
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
    #[ts(type = "number | null")]
    pub free_bytes: Option<u64>,
    /// `None` when unknown: network drives are not probed because that can block.
    pub ready: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Places {
    pub known_folders: Vec<KnownFolder>,
    pub volumes: Vec<Volume>,
}
