use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{DocumentLayout, EntryRef};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ContentState {
    /// Nothing is left to read.
    #[default]
    Ready,
    Reading,
    /// Waits until the computer is plugged in.
    Battery,
    /// The space set aside for text is used up.
    Full,
    /// Another running Nexus uses it, or the disk refuses it.
    Unavailable,
}

/// Documents whose text could not be read, by reason.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UnreadCounts {
    pub encrypted: u32,
    pub damaged: u32,
    pub too_large: u32,
    /// Such as scanned pages.
    pub no_text: u32,
}

/// The search for text in documents.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContentStatus {
    pub enabled: bool,
    pub state: ContentState,
    /// Documents that were looked at, including those without text.
    pub documents: u32,
    pub pending: u32,
    pub unread: UnreadCounts,
    /// Changes whenever results could differ.
    pub generation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ContentChange {
    Enable,
    /// Deletes everything that was read.
    Disable,
    /// Reads every document again.
    Rebuild,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ExcerptsRequest {
    #[ts(type = "number")]
    pub listing_id: u64,
    pub entry_ids: Vec<u32>,
    /// From the search the entries came from.
    pub terms: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PreviewRequest {
    pub entry: EntryRef,
}

/// The files one side of the window shows as pictures. Replaces what it asked
/// for before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ThumbnailsRequest {
    /// 0 or 1.
    pub pane: u8,
    /// Requests can overtake each other; the highest number counts.
    #[ts(type = "number")]
    pub sequence: u64,
    #[ts(type = "number")]
    pub listing_id: u64,
    /// Most urgent first. Empty: nothing is needed any more.
    pub entry_ids: Vec<u32>,
    /// The longest side on the screen, in physical pixels.
    pub pixels: u32,
}

/// A part of a [`Preview::Document`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PreviewPieceRequest {
    pub entry: EntryRef,
    pub index: u32,
    /// How wide it is on the screen, in physical pixels.
    pub width: u32,
}

/// What Quick Look shows of a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[ts(export)]
pub enum Preview {
    Text {
        text: String,
        /// Only the beginning is shown.
        truncated: bool,
        /// The layout of the document is missing.
        plain: bool,
    },
    /// To be fetched separately. The type is one a browser displays.
    Image {
        #[serde(rename = "type")]
        #[ts(rename = "type")]
        media_type: String,
        /// One picture of a video.
        still: bool,
    },
    /// A document as it looks. Its pictures are fetched one by one.
    Document {
        layout: DocumentLayout,
        /// Only the beginning is shown.
        truncated: bool,
    },
    /// Why there is nothing to show.
    None { reason: String },
}
