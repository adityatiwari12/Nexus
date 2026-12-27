//! Thumbnails of images and videos, and how long videos are.
//!
//! Windows' own thumbnails are used where they exist. Everything that has to
//! read a file happens in a restricted process, see `docs/adr/0011-thumbnails.md`.
#![cfg(windows)]

mod cache;
mod process;
mod queue;

use std::path::{Path, PathBuf};

use nexus_search::Kind;

pub use process::{Maker, serve};
pub use queue::{Answer, Options, Thumbnails, Want};

/// The sizes that are made, by their longest side in pixels. Close to what the
/// views show at common display scales: larger images only cost time and memory.
const SIZES: [u32; 7] = [64, 96, 128, 192, 256, 320, 512];

/// One version of a file. A changed file is another one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub size: u64,
    pub modified_ms: Option<i64>,
}

impl File {
    /// Only images and videos have thumbnails.
    fn kind(&self) -> Option<Kind> {
        let name = self.path.file_name()?.to_string_lossy().to_lowercase();
        Some(Kind::of_file(&name)).filter(|kind| matches!(kind, Kind::Image | Kind::Video))
    }
}

/// What Windows may be able to make a picture of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictured {
    Image,
    Video,
}

/// Goes by the name alone.
pub fn pictured(path: &Path) -> Option<Pictured> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    match Kind::of_file(&name) {
        Kind::Image => Some(Pictured::Image),
        Kind::Video => Some(Pictured::Video),
        _ => None,
    }
}

/// The smallest size that is not blurred at `pixels`.
fn size_for(pixels: u32) -> u32 {
    let fits = SIZES.into_iter().find(|&size| size >= pixels);
    fits.unwrap_or(SIZES[SIZES.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_shared() {
        assert_eq!(
            [1, 96, 97, 256, 260, 5000].map(size_for),
            [64, 96, 128, 256, 320, 512]
        );
    }
}
