//! Safe wrappers around the Windows APIs Nexus needs.
//!
//! This is the only crate allowed to contain `unsafe` code.
#![cfg(windows)]

mod clipboard;
mod directory;
mod drag;
mod files;
mod helper;
mod journal;
mod known_folders;
mod pdf;
mod power;
mod process;
mod recycle;
mod shell;
mod thread;
mod thumbnail;
mod usage;
mod volumes;
mod watcher;
mod window_menu;

pub use clipboard::{FileClipboard, clear_files, clipboard_files, copy_files};
pub use directory::{DirectoryItem, read_directory};
pub use drag::{DragPoint, DropEffect, DropHandler, accept_drops, drag_files};
pub use files::{FileIdentity, copy_file, file_key, identity, rename, set_attributes, verbatim};
pub use helper::{Helper, NoAnswer};
pub use journal::{Journal, JournalPosition};
pub use known_folders::known_folders;
pub use pdf::PdfPages;
pub use power::on_battery;
pub use process::{ProcessLimits, prepare_command, restrict_this_process, take_stdout};
pub use recycle::{forget_recycled, recycle};
pub use shell::{
    announce_associations, open_with_default_app, reveal_in_explorer, show_open_with,
    show_properties,
};
pub use thread::lower_thread_priority;
pub use thumbnail::{Apartment, cached_thumbnail, make_thumbnail, media_duration_ms};
pub use usage::{Usage, UsageMeter};
pub use volumes::{can_watch, is_network, volumes};
pub use watcher::{WatchEvent, Watcher};
pub use window_menu::show_window_menu;
