//! Safe wrappers around the Windows APIs Nexus needs.
//!
//! This is the only crate allowed to contain `unsafe` code.
#![cfg(windows)]

mod clipboard;
mod files;
mod known_folders;
mod recycle;
mod shell;
mod volumes;
mod window_menu;

pub use clipboard::{FileClipboard, clear_files, clipboard_files, copy_files};
pub use files::{FileIdentity, copy_file, identity, rename, set_attributes, verbatim};
pub use known_folders::known_folders;
pub use recycle::{RecycleOutcome, forget_recycled, recycle};
pub use shell::open_with_default_app;
pub use volumes::volumes;
pub use window_menu::show_window_menu;
