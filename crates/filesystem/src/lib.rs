//! Read-only directory browsing. Nothing in this crate modifies user files.

#![cfg(windows)]

mod browser;
mod natural;
mod path;
mod scan;
mod view;

pub use browser::{Browser, OpenTarget, Target};
pub use path::validate_name;
pub use scan::{is_cloud_only, is_directory, modified_ms};
