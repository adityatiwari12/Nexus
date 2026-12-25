#![expect(unsafe_code, reason = "Windows system menu API")]

use nexus_shared_types::{ErrorCode, NexusError};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    UI::WindowsAndMessaging::{
        EnableMenuItem, GetCursorPos, GetSystemMenu, GetWindowRect, IsZoomed, MF_BYCOMMAND,
        MF_ENABLED, MF_GRAYED, PostMessageW, SC_MAXIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE,
        TPM_RETURNCMD, TrackPopupMenu, WM_SYSCOMMAND,
    },
};

/// Shows the standard Restore/Move/Size/Close menu for a window that draws its
/// own title bar, and runs the chosen command.
///
/// Must be called on the thread that owns the window. Returns when the menu
/// closes. An invalid handle is reported as an error.
pub fn show_window_menu(window: isize, at_pointer: bool) -> Result<(), NexusError> {
    let window = HWND(window as *mut _);
    // SAFETY: Windows validates the handle and returns a null menu if invalid.
    let menu = unsafe { GetSystemMenu(window, false) };
    if menu.is_invalid() {
        return Err(NexusError::new(
            ErrorCode::Unsupported,
            "The window menu is not available.",
        ));
    }
    // SAFETY: Windows validates the handle.
    let maximized = unsafe { IsZoomed(window) }.as_bool();
    for (command, enabled) in [
        (SC_RESTORE, maximized),
        (SC_MAXIMIZE, !maximized),
        (SC_MOVE, !maximized),
        (SC_SIZE, !maximized),
    ] {
        let state = if enabled { MF_ENABLED } else { MF_GRAYED };
        // SAFETY: `menu` was checked above. A missing item is ignored.
        let _ = unsafe { EnableMenuItem(menu, command, MF_BYCOMMAND | state) };
    }

    let point = if at_pointer {
        let mut point = POINT::default();
        // SAFETY: `point` is valid for writes.
        unsafe { GetCursorPos(&mut point) }.map(|()| point)
    } else {
        let mut rect = RECT::default();
        // SAFETY: `rect` is valid for writes and Windows validates the handle.
        unsafe { GetWindowRect(window, &mut rect) }.map(|()| POINT {
            x: rect.left,
            y: rect.top,
        })
    }
    .map_err(|_| unavailable())?;

    // SAFETY: both handles were validated and the menu belongs to the window.
    let command =
        unsafe { TrackPopupMenu(menu, TPM_RETURNCMD, point.x, point.y, None, window, None) };
    if command.0 != 0 {
        // SAFETY: posts a plain integer command to the window's own queue.
        unsafe {
            PostMessageW(
                Some(window),
                WM_SYSCOMMAND,
                WPARAM(command.0 as usize),
                LPARAM(0),
            )
        }
        .map_err(|_| unavailable())?;
    }
    Ok(())
}

fn unavailable() -> NexusError {
    NexusError::new(
        ErrorCode::IoError,
        "Windows could not show the window menu.",
    )
}

// Showing a real menu blocks until someone uses it, so that is checked by hand.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_window_is_reported() {
        let error = show_window_menu(0, true).unwrap_err();
        assert_eq!(error.code, ErrorCode::Unsupported);
    }
}
