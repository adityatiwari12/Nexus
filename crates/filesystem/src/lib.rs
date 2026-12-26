//! Read-only directory browsing. Nothing in this crate modifies user files.

#![cfg(windows)]

mod browser;
mod natural;
mod path;
mod scan;
mod view;

pub use browser::{Browser, Found, LocalFile, OpenTarget, Target};
pub use path::{is_same_or_inside, parse_user_path, validate_name};
pub use scan::{
    CancelFlag, filetime_from_ms, is_cloud_only, is_directory, is_hidden, modified_ms,
    ms_from_filetime,
};
