//! Every change Nexus makes to user files goes through this crate.
//!
//! An operation is recorded in a durable journal before it touches anything.
//! Existing items are never overwritten: a replaced item goes to the Recycle
//! Bin first. Copies are built under a temporary name and appear under their
//! final name only when they are complete.
#![cfg(windows)]

mod bin;
mod copy;
mod execute;
mod job;
mod journal;
mod manager;
mod naming;

pub use bin::{RecycleBin, WindowsRecycleBin};
pub use manager::{Operations, TransferMode};
