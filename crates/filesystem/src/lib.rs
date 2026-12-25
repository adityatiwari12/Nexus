//! Read-only directory browsing. Nothing in this crate modifies user files.

#![cfg(windows)]

mod browser;
mod natural;
mod path;
mod scan;
mod view;

pub use browser::{Browser, OpenTarget};
