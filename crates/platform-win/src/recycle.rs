#![expect(unsafe_code, reason = "Windows shell file operations")]

use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use nexus_shared_types::{ErrorCode, NexusError};
use windows::{
    Win32::{
        Foundation::E_ABORT,
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
            CoInitializeEx, CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            COPYENGINE_E_ACCESS_DENIED_DEST, COPYENGINE_E_ACCESS_DENIED_SRC,
            COPYENGINE_E_NET_DISCONNECT_SRC, COPYENGINE_E_PATH_NOT_FOUND_SRC,
            COPYENGINE_E_RECYCLE_BIN_NOT_FOUND, COPYENGINE_E_RECYCLE_FORCE_NUKE,
            COPYENGINE_E_RECYCLE_PATH_TOO_LONG, COPYENGINE_E_RECYCLE_SIZE_TOO_BIG,
            COPYENGINE_E_REQUIRES_ELEVATION, COPYENGINE_E_SHARING_VIOLATION_DEST,
            COPYENGINE_E_SHARING_VIOLATION_SRC, FOF_NO_UI, FOFX_RECYCLEONDELETE, FileOperation,
            IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
            IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
            TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
    core::{HRESULT, PCWSTR, Ref, Result as ComResult, implement},
};

use crate::shell::to_wide;

/// Longest path the shell's file operations reliably accept.
const MAX_SHELL_PATH: usize = 259;

/// Moves an item to the Recycle Bin and returns where it now lies inside it.
///
/// An item Windows would delete for good, for example on a network drive, is
/// left untouched and reported as `RecycleUnavailable`.
pub fn recycle(path: &Path) -> Result<PathBuf, NexusError> {
    if path.as_os_str().encode_wide().count() > MAX_SHELL_PATH {
        return Err(unavailable());
    }
    let path = path.to_path_buf();
    // The shell expects a single-threaded COM apartment, which must not leak
    // into the calling thread.
    thread::Builder::new()
        .name("nexus-recycle".into())
        .spawn(move || {
            // SAFETY: called once on a thread created for this purpose.
            let initialized =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            let outcome = on_shell_thread(&path);
            if initialized.is_ok() {
                // SAFETY: balances the initialization; no COM object is alive.
                unsafe { CoUninitialize() };
            }
            outcome
        })
        .map_err(|e| NexusError::from_io(&e))?
        .join()
        .unwrap_or_else(|_| {
            Err(NexusError::new(
                ErrorCode::IoError,
                "The Recycle Bin did not respond.",
            ))
        })
}

fn unavailable() -> NexusError {
    NexusError::new(
        ErrorCode::RecycleUnavailable,
        "Windows can’t move this item to the Recycle Bin.",
    )
}

#[derive(Default)]
struct Report {
    refused: bool,
    result: Option<HRESULT>,
    recycled: Option<PathBuf>,
}

fn on_shell_thread(path: &Path) -> Result<PathBuf, NexusError> {
    let report = Arc::new(Mutex::new(Report::default()));
    let performed = perform(path, &report);
    let report = std::mem::take(&mut *report.lock().unwrap_or_else(PoisonError::into_inner));
    if let Some(recycled) = report.recycled {
        return Ok(recycled);
    }
    let code = report
        .result
        .filter(|code| code.is_err())
        .or_else(|| performed.err().map(|e| e.code()));
    if report.refused
        || code.is_some_and(|code| {
            [
                COPYENGINE_E_RECYCLE_BIN_NOT_FOUND,
                COPYENGINE_E_RECYCLE_FORCE_NUKE,
                COPYENGINE_E_RECYCLE_PATH_TOO_LONG,
                COPYENGINE_E_RECYCLE_SIZE_TOO_BIG,
            ]
            .contains(&code)
        })
    {
        return Err(unavailable());
    }
    Err(match code {
        Some(code) => from_hresult(code),
        None => NexusError::new(
            ErrorCode::IoError,
            "Windows did not confirm that the item was recycled.",
        ),
    })
}

/// Shell errors wrap Win32 codes, or use the copy engine's own numbers.
fn from_hresult(code: HRESULT) -> NexusError {
    const FACILITY_WIN32: i32 = 0x8007_0000_u32 as i32;
    let raw = match code {
        COPYENGINE_E_ACCESS_DENIED_SRC
        | COPYENGINE_E_ACCESS_DENIED_DEST
        | COPYENGINE_E_REQUIRES_ELEVATION => 5,
        COPYENGINE_E_SHARING_VIOLATION_SRC | COPYENGINE_E_SHARING_VIOLATION_DEST => 32,
        COPYENGINE_E_PATH_NOT_FOUND_SRC => 3,
        COPYENGINE_E_NET_DISCONNECT_SRC => 64,
        _ if code.0 & !0xffff == FACILITY_WIN32 => code.0 & 0xffff,
        _ => code.0,
    };
    NexusError::from_io(&io::Error::from_raw_os_error(raw))
}

fn perform(path: &Path, report: &Arc<Mutex<Report>>) -> ComResult<()> {
    let path = to_wide(path.as_os_str()).map_err(|_| windows::core::Error::from(E_ABORT))?;
    let sink: IFileOperationProgressSink = Sink(Arc::clone(report)).into();
    // SAFETY: COM is initialized on this thread, the string is NUL-terminated
    // and outlives the calls, and all interfaces are released before returning.
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(FOF_NO_UI | FOFX_RECYCLEONDELETE)?;
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None)?;
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()
    }
}

#[implement(IFileOperationProgressSink)]
struct Sink(Arc<Mutex<Report>>);

impl Sink {
    fn update(&self, change: impl FnOnce(&mut Report)) {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

fn file_system_path(item: &IShellItem) -> Option<PathBuf> {
    // SAFETY: the interface is valid for the duration of the callback.
    let text = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    // SAFETY: on success the shell returns a valid, NUL-terminated string.
    let path = OsString::from_wide(unsafe { text.as_wide() });
    // SAFETY: the caller owns the string and it is not used after this point.
    unsafe { CoTaskMemFree(Some(text.0.cast_const().cast())) };
    Some(path.into())
}

impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _item: Ref<IShellItem>) -> ComResult<()> {
        // Without this flag Windows is about to delete the item for good.
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.update(|report| report.refused = true);
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    fn PostDeleteItem(
        &self,
        _flags: u32,
        _item: Ref<IShellItem>,
        result: HRESULT,
        recycled: Ref<IShellItem>,
    ) -> ComResult<()> {
        self.update(|report| {
            report.result = Some(result);
            if result.is_ok() {
                report.recycled = recycled.as_ref().and_then(file_system_path);
            }
        });
        Ok(())
    }

    fn StartOperations(&self) -> ComResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> ComResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> ComResult<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> ComResult<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> ComResult<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> ComResult<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> ComResult<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> ComResult<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> ComResult<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> ComResult<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> ComResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> ComResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> ComResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> ComResult<()> {
        Ok(())
    }
}

/// Removes the Recycle Bin's record of an item that was moved back out.
///
/// The bin stores content as `$R…` next to a record named `$I…`. A leftover
/// record is harmless, so a failure is ignored.
pub fn forget_recycled(recycled: &Path) {
    let Some(name) = recycled.file_name() else {
        return;
    };
    let mut units: Vec<u16> = name.encode_wide().collect();
    let in_bin = recycled
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"));
    if in_bin && units.starts_with(&[u16::from(b'$'), u16::from(b'R')]) {
        units[1] = u16::from(b'I');
        let _ = std::fs::remove_file(recycled.with_file_name(OsString::from_wide(&units)));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::files::{identity, rename};

    /// Recycles only files this test creates, then moves them back out.
    #[test]
    fn recycled_items_can_be_moved_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("数据 nexus-test.txt");
        let folder = dir.path().join("nexus-test-folder");
        fs::write(&file, "keep me").unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("inner.txt"), "inner").unwrap();
        let before = identity(&file).unwrap();

        for path in [&file, &folder] {
            let recycled = recycle(path).unwrap();
            assert!(!path.exists());
            if path == &file {
                assert_eq!(identity(&recycled).unwrap(), before);
            }
            rename(&recycled, path).unwrap();
            forget_recycled(&recycled);
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), "keep me");
        assert_eq!(
            fs::read_to_string(folder.join("inner.txt")).unwrap(),
            "inner"
        );
    }

    #[test]
    fn a_locked_file_is_reported_and_kept() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("locked.txt");
        fs::write(&file, "x").unwrap();
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        let error = recycle(&file).unwrap_err();
        assert_eq!(error.code, ErrorCode::InUse, "{}", error.message);
        assert!(file.exists());
    }

    #[test]
    fn missing_and_overlong_paths_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let code = |path: &Path| recycle(path).unwrap_err().code;
        assert_eq!(code(&dir.path().join("missing")), ErrorCode::NotFound);
        assert_eq!(
            code(&dir.path().join("a".repeat(250))),
            ErrorCode::RecycleUnavailable
        );
    }

    #[test]
    fn permanent_deletion_is_refused() {
        let report = Arc::new(Mutex::new(Report::default()));
        let sink: IFileOperationProgressSink = Sink(Arc::clone(&report)).into();
        // SAFETY: calls the sink the way Windows does for an item that cannot
        // be recycled; the item argument is not used.
        let answer = unsafe { sink.PreDeleteItem(0, None) };
        assert!(answer.is_err());
        assert!(report.lock().unwrap().refused);
    }
}
