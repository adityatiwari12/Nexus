#![expect(unsafe_code, reason = "Windows known folder API")]

use nexus_shared_types::{KnownFolder, KnownFolderKind};
use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
            FOLDERID_Pictures, FOLDERID_Videos, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath,
        },
    },
    core::GUID,
};

const FOLDERS: [(KnownFolderKind, GUID); 6] = [
    (KnownFolderKind::Desktop, FOLDERID_Desktop),
    (KnownFolderKind::Documents, FOLDERID_Documents),
    (KnownFolderKind::Downloads, FOLDERID_Downloads),
    (KnownFolderKind::Pictures, FOLDERID_Pictures),
    (KnownFolderKind::Music, FOLDERID_Music),
    (KnownFolderKind::Videos, FOLDERID_Videos),
];

/// The current user's folders, including relocated ones. Folders that do not
/// exist are left out.
pub fn known_folders() -> Vec<KnownFolder> {
    FOLDERS
        .iter()
        .filter_map(|(kind, id)| {
            Some(KnownFolder {
                kind: *kind,
                path: path_of(id)?,
            })
        })
        .collect()
}

fn path_of(id: &GUID) -> Option<String> {
    // SAFETY: `id` is a valid GUID reference and the token is optional.
    let path = unsafe { SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None) }.ok()?;
    // SAFETY: on success the API returns a valid, NUL-terminated string.
    let text = unsafe { path.to_string() };
    // SAFETY: the caller owns the string, which was allocated by the COM
    // allocator and is not used after this point.
    unsafe { CoTaskMemFree(Some(path.0.cast_const().cast())) };
    text.ok()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use nexus_shared_types::KnownFolderKind;

    use super::*;

    #[test]
    fn finds_existing_folders_for_the_current_user() {
        let folders = known_folders();
        assert!(folders.iter().any(|f| f.kind == KnownFolderKind::Desktop));
        for folder in folders {
            assert!(Path::new(&folder.path).is_absolute(), "{:?}", folder.kind);
        }
    }
}
