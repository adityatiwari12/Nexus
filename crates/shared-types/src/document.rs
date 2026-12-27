use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How a document looks. It comes from an untrusted file: every text is shown
/// as text, and nothing in it is a link or a command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[ts(export)]
pub enum DocumentLayout {
    /// Each page is a picture with the index of the page.
    Pages { pages: Vec<PageSize> },
}

/// In units of 1/96 inch, the pixels of a style sheet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}
