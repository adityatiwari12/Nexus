use std::path::{Path, PathBuf};

use nexus_shared_types::NexusError;

/// Where recycled items go. Tests use a folder of their own.
pub trait RecycleBin: Send + Sync {
    /// Moves an item into the bin and returns its new location. Must fail
    /// rather than delete the item for good.
    fn recycle(&self, path: &Path) -> Result<PathBuf, NexusError>;

    /// Called after an item was moved back out of the bin.
    fn forget(&self, recycled: &Path);
}

pub struct WindowsRecycleBin;

impl RecycleBin for WindowsRecycleBin {
    fn recycle(&self, path: &Path) -> Result<PathBuf, NexusError> {
        nexus_platform_win::recycle(path)
    }

    fn forget(&self, recycled: &Path) {
        nexus_platform_win::forget_recycled(recycled);
    }
}
