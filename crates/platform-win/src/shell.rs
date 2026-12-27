#![expect(unsafe_code, reason = "Windows shell API")]

use std::{
    ffi::OsStr,
    io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    thread,
};

use nexus_shared_types::{ErrorCode, NexusError};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
            IDataObject,
        },
        UI::{
            Shell::{
                BHID_DataObject, Common::ITEMIDLIST, ILFindLastID, ILFree, OAIF_EXEC, OPENASINFO,
                SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
                SHChangeNotify, SHCreateShellItemArrayFromIDLists, SHELLEXECUTEINFOW,
                SHMultiFileProperties, SHOpenFolderAndSelectItems, SHOpenWithDialog,
                SHParseDisplayName, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::PCWSTR,
};

const ERROR_CANCELLED: i32 = 1223;
const ERROR_NO_ASSOCIATION: i32 = 1155;

/// Opens a file the way double-clicking it in Explorer does.
///
/// The default verb is used and no arguments are passed, so Windows applies its
/// usual checks for downloaded files. Blocks until the shell has responded.
pub fn open_with_default_app(path: &Path) -> Result<(), NexusError> {
    let file = to_wide(path.as_os_str())?;
    let directory = to_wide(path.parent().unwrap_or(path).as_os_str())?;
    in_apartment(move || execute(&file, &directory))
}

/// Tells Windows to look again at what opens what.
pub fn announce_associations() {
    // SAFETY: this event takes no items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Shell extensions expect a single-threaded COM apartment, which must not
/// leak into a pooled thread.
fn in_apartment<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, NexusError> + Send + 'static,
) -> Result<T, NexusError> {
    let run = move || {
        // SAFETY: called once on a thread created for this purpose.
        let initialized =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let result = work();
        if initialized.is_ok() {
            // SAFETY: balances the successful initialization above.
            unsafe { CoUninitialize() };
        }
        result
    };
    thread::Builder::new()
        .name("nexus-shell".into())
        .spawn(run)
        .map_err(|e| NexusError::from_io(&e))?
        .join()
        .unwrap_or_else(|_| Err(refused("Windows could not do this.")))
}

fn refused(message: &str) -> NexusError {
    NexusError::new(ErrorCode::IoError, message)
}

/// An item as the shell names it. Freed when dropped.
struct ShellItem(*mut ITEMIDLIST);

impl ShellItem {
    fn new(path: &Path) -> Result<Self, NexusError> {
        let path = to_wide(path.as_os_str())?;
        let mut item = std::ptr::null_mut();
        // SAFETY: the string is NUL-terminated and outlives the call; the
        // result is owned by the new value.
        unsafe { SHParseDisplayName(PCWSTR(path.as_ptr()), None, &raw mut item, 0, None) }
            .map_err(|_| {
                NexusError::new(
                    ErrorCode::NotFound,
                    "Windows can’t find this item any more.",
                )
            })?;
        Ok(Self(item))
    }

    /// The part below its folder. Valid as long as `self`.
    fn name(&self) -> *const ITEMIDLIST {
        // SAFETY: the list is valid and complete.
        unsafe { ILFindLastID(self.0) }
    }
}

impl Drop for ShellItem {
    fn drop(&mut self) {
        // SAFETY: allocated by the shell and freed once.
        unsafe { ILFree(Some(self.0)) };
    }
}

/// What Explorer hands around for a selection. Items may be in many folders.
pub(crate) fn data_object(paths: &[PathBuf]) -> Result<IDataObject, NexusError> {
    let failed = || refused("Windows could not prepare these items.");
    let items = paths
        .iter()
        .map(|path| ShellItem::new(path))
        .collect::<Result<Vec<_>, _>>()?;
    let lists: Vec<*const ITEMIDLIST> = items.iter().map(|item| item.0.cast_const()).collect();
    // Unlike `SHCreateDataObject`, this also offers plain paths, which most
    // programs need.
    // SAFETY: the lists are valid and absolute; the call copies them.
    unsafe {
        let array = SHCreateShellItemArrayFromIDLists(&lists).map_err(|_| failed())?;
        array
            .BindToHandler(None, &BHID_DataObject)
            .map_err(|_| failed())
    }
}

/// Opens the properties window of Windows. Needs a thread that handles
/// messages and has initialized COM, such as the one that owns the window.
pub fn show_properties(paths: &[PathBuf]) -> Result<(), NexusError> {
    let data = data_object(paths)?;
    // SAFETY: the object is valid; the shell keeps its own reference.
    unsafe { SHMultiFileProperties(&data, 0) }
        .map_err(|_| refused("Windows could not show the properties."))
}

/// Lets the user choose a program for a file. Returns when they are done.
pub fn show_open_with(window: isize, path: &Path) -> Result<(), NexusError> {
    let file = to_wide(path.as_os_str())?;
    in_apartment(move || {
        let info = OPENASINFO {
            pcszFile: PCWSTR(file.as_ptr()),
            oaifInFlags: OAIF_EXEC,
            ..Default::default()
        };
        let window = HWND(window as *mut _);
        // SAFETY: the string outlives the call. A window that is gone by now
        // only leaves the dialog without an owner.
        match unsafe { SHOpenWithDialog(Some(window), &raw const info) } {
            Err(e) if e.code().0 & 0xffff != ERROR_CANCELLED => {
                Err(refused("Windows could not offer programs for this file."))
            }
            _ => Ok(()),
        }
    })
}

/// Opens an Explorer window with these items of one folder selected.
pub fn reveal_in_explorer(paths: Vec<PathBuf>) -> Result<(), NexusError> {
    in_apartment(move || {
        let folder = paths.first().and_then(|path| path.parent());
        let folder = folder.ok_or_else(|| refused("This item has no folder."))?;
        let inside = paths.iter().filter(|path| path.parent() == Some(folder));
        let items = inside
            .map(|path| ShellItem::new(path))
            .collect::<Result<Vec<_>, _>>()?;
        let folder = ShellItem::new(folder)?;
        let names: Vec<*const ITEMIDLIST> = items.iter().map(ShellItem::name).collect();
        // SAFETY: all lists are valid during the call.
        unsafe { SHOpenFolderAndSelectItems(folder.0, Some(&names), 0) }
            .map_err(|_| refused("Windows could not open Explorer."))
    })
}

/// Converts without loss and refuses NUL, which would truncate the path.
pub(crate) fn to_wide(text: &OsStr) -> Result<Vec<u16>, NexusError> {
    let mut wide: Vec<u16> = text.encode_wide().collect();
    if wide.contains(&0) {
        return Err(NexusError::new(
            ErrorCode::InvalidPath,
            "Windows does not accept this path.",
        ));
    }
    wide.push(0);
    Ok(wide)
}

fn execute(file: &[u16], directory: &[u16]) -> Result<(), NexusError> {
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // NOASYNC is required because this thread ends right after the call.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(directory.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` is fully initialized, and both strings are NUL-terminated
    // and outlive the call.
    let result = unsafe { ShellExecuteExW(&mut info) };
    // The thread's last error must be read before any other call replaces it.
    let error = result.is_err().then(io::Error::last_os_error);
    match error {
        None => Ok(()),
        Some(error) => match error.raw_os_error() {
            // The user declined a Windows prompt; nothing went wrong.
            Some(ERROR_CANCELLED) => Ok(()),
            Some(ERROR_NO_ASSOCIATION) => Err(NexusError::new(
                ErrorCode::Unsupported,
                "No app is set up to open this type of file.",
            )),
            _ => Err(NexusError::from_io(&error)),
        },
    }
}

// Successful launches are verified by hand: a test would start real programs.
#[cfg(test)]
mod tests {
    use nexus_shared_types::ErrorCode;

    use super::*;

    #[test]
    fn missing_file_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let error = open_with_default_app(&dir.path().join("missing.txt")).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
    }

    #[test]
    fn items_of_several_folders_make_one_selection() {
        let dir = tempfile::tempdir().unwrap();
        let paths = [
            dir.path().join("a ü.txt"),
            dir.path().join("sub").join("b.txt"),
        ];
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        for path in &paths {
            std::fs::write(path, "").unwrap();
        }
        let missing = dir.path().join("missing");
        in_apartment(move || {
            assert!(data_object(&paths).is_ok());
            assert_eq!(
                data_object(&[missing]).unwrap_err().code,
                ErrorCode::NotFound
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn embedded_nul_cannot_truncate_the_path() {
        let error = open_with_default_app(Path::new("C:\\Windows\0.txt")).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidPath);
    }
}
