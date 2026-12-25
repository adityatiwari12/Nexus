//! Safe wrappers around the Windows APIs Nexus needs.
//!
//! This is the only crate allowed to contain `unsafe` code.
#![cfg(windows)]

mod known_folders;
mod shell;
mod volumes;

pub use known_folders::known_folders;
pub use shell::open_with_default_app;
pub use volumes::volumes;
