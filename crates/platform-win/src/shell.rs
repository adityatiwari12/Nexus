#![expect(unsafe_code, reason = "Windows shell API")]

use std::{ffi::OsStr, io, os::windows::ffi::OsStrExt, path::Path, thread};

use nexus_shared_types::{ErrorCode, NexusError};
use windows::{
    Win32::{
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{
            Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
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
    // Shell extensions expect a single-threaded COM apartment, which must not
    // leak into a pooled thread.
    thread::Builder::new()
        .name("nexus-shell-open".into())
        .spawn(move || execute(&file, &directory))
        .map_err(|e| NexusError::from_io(&e))?
        .join()
        .unwrap_or_else(|_| {
            Err(NexusError::new(
                ErrorCode::IoError,
                "Windows could not open this file.",
            ))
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
    // SAFETY: called once on a thread created for this purpose.
    let initialized =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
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
    if initialized.is_ok() {
        // SAFETY: balances the successful initialization above.
        unsafe { CoUninitialize() };
    }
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
    fn embedded_nul_cannot_truncate_the_path() {
        let error = open_with_default_app(Path::new("C:\\Windows\0.txt")).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidPath);
    }
}
