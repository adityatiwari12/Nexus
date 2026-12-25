#![expect(unsafe_code, reason = "Windows clipboard API")]

use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE},
        },
    },
    core::w,
};

/// Files another program, or Nexus, placed on the clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileClipboard {
    pub paths: Vec<PathBuf>,
    /// The files were cut: pasting moves them.
    pub cut: bool,
    /// Changes whenever any program changes the clipboard.
    pub sequence: u32,
}

/// Offset of the names, the pointer position (unused) and the wide flag.
const DROPFILES_SIZE: usize = 20;

struct Clipboard;

impl Clipboard {
    fn open(window: isize) -> io::Result<Self> {
        // Another program may hold the clipboard for a moment.
        for attempt in 0..10 {
            if attempt > 0 {
                thread::sleep(Duration::from_millis(10));
            }
            // SAFETY: an invalid window only makes the call fail.
            if unsafe { OpenClipboard(Some(HWND(window as *mut _))) }.is_ok() {
                return Ok(Self);
            }
        }
        Err(io::Error::last_os_error())
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: this value exists only while the clipboard is open.
        let _ = unsafe { CloseClipboard() };
    }
}

fn effect_format() -> u32 {
    // SAFETY: the name is a valid constant string.
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

fn sequence() -> u32 {
    // SAFETY: has no preconditions.
    unsafe { GetClipboardSequenceNumber() }
}

/// Puts files on the clipboard in the form Explorer and other programs use.
/// Returns the new clipboard sequence number.
pub fn copy_files(window: isize, paths: &[PathBuf], cut: bool) -> io::Result<u32> {
    let effect = if cut {
        DROPEFFECT_MOVE.0
    } else {
        DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0
    };
    {
        let clipboard = Clipboard::open(window)?;
        // SAFETY: the clipboard is open.
        unsafe { EmptyClipboard() }.map_err(|_| io::Error::last_os_error())?;
        set_data(&clipboard, u32::from(CF_HDROP.0), &encode(paths))?;
        set_data(&clipboard, effect_format(), &effect.to_le_bytes())?;
    }
    Ok(sequence())
}

fn set_data(_open: &Clipboard, format: u32, bytes: &[u8]) -> io::Result<()> {
    // SAFETY: a plain allocation of a known size.
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }?;
    // SAFETY: the block was just allocated with `bytes.len()` bytes and is
    // locked while it is written.
    let written = unsafe {
        let target = GlobalLock(memory).cast::<u8>();
        if !target.is_null() {
            target.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let _ = GlobalUnlock(memory);
        }
        !target.is_null()
    };
    // SAFETY: the clipboard is open; it takes ownership only on success.
    if written && unsafe { SetClipboardData(format, Some(HANDLE(memory.0))) }.is_ok() {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    // SAFETY: the clipboard did not take ownership, so the block is still ours.
    let _ = unsafe { GlobalFree(Some(memory)) };
    Err(error)
}

/// The files on the clipboard, or `None` if it holds something else.
pub fn clipboard_files(window: isize) -> io::Result<Option<FileClipboard>> {
    // SAFETY: has no preconditions. Checked first so that the clipboard is
    // not opened, and other programs are not held up, without need.
    if unsafe { IsClipboardFormatAvailable(u32::from(CF_HDROP.0)) }.is_err() {
        return Ok(None);
    }
    let clipboard = Clipboard::open(window)?;
    let Some(drop) = data(&clipboard, u32::from(CF_HDROP.0)) else {
        return Ok(None);
    };
    let effect = data(&clipboard, effect_format())
        .and_then(|bytes| Some(u32::from_le_bytes(*bytes.first_chunk()?)))
        .unwrap_or(DROPEFFECT_COPY.0);
    let paths = decode(&drop);
    Ok((!paths.is_empty()).then(|| FileClipboard {
        paths,
        cut: effect & DROPEFFECT_MOVE.0 != 0 && effect & DROPEFFECT_COPY.0 == 0,
        sequence: sequence(),
    }))
}

fn data(_open: &Clipboard, format: u32) -> Option<Vec<u8>> {
    // SAFETY: the clipboard is open. The block belongs to the clipboard, so it
    // is only read, within its reported size, while it is locked.
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let source = GlobalLock(memory).cast::<u8>();
        if source.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(source, GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

/// Empties the clipboard after a cut was pasted, unless it changed since.
pub fn clear_files(window: isize, expected_sequence: u32) -> io::Result<()> {
    let _clipboard = Clipboard::open(window)?;
    if sequence() == expected_sequence {
        // SAFETY: the clipboard is open.
        unsafe { EmptyClipboard() }.map_err(|_| io::Error::last_os_error())?;
    }
    Ok(())
}

/// Builds a `DROPFILES` block with a double-NUL-terminated list of names.
fn encode(paths: &[PathBuf]) -> Vec<u8> {
    let mut bytes = vec![0; DROPFILES_SIZE];
    bytes[0] = DROPFILES_SIZE as u8;
    bytes[16] = 1;
    for path in paths {
        for unit in path.as_os_str().encode_wide().chain([0]) {
            bytes.extend(unit.to_le_bytes());
        }
    }
    bytes.extend([0, 0]);
    bytes
}

/// Reads a `DROPFILES` block from any program, so nothing in it is trusted.
pub(crate) fn decode(bytes: &[u8]) -> Vec<PathBuf> {
    let read = |at: usize| Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
    let (Some(offset), Some(wide)) = (read(0), read(16)) else {
        return Vec::new();
    };
    // Only programs from before Windows 2000 use the narrow form.
    if wide == 0 {
        return Vec::new();
    }
    let units: Vec<u16> = bytes
        .get(offset as usize..)
        .unwrap_or_default()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    units
        .split(|&unit| unit == 0)
        .take_while(|name| !name.is_empty())
        .map(|name| OsString::from_wide(name).into())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_survive_exactly() {
        let odd = OsString::from_wide(&[0x43, 0x3a, 0x5c, 0xd800]);
        let paths = vec![PathBuf::from(r"C:\Résumé 数据.pdf"), odd.into()];
        assert_eq!(decode(&encode(&paths)), paths);
    }

    #[test]
    fn malformed_blocks_are_ignored() {
        let mut wild = encode(&[PathBuf::from(r"C:\a")]);
        wild[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        for bytes in [&[][..], &[1, 2, 3], &wild, &[0; 20]] {
            assert!(decode(bytes).is_empty(), "{bytes:?}");
        }
    }
}
