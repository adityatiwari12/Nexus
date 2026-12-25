#![expect(unsafe_code, reason = "Windows drag and drop API")]

use std::{
    ffi::{OsString, c_void},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use windows::{
    Win32::{
        Foundation::{HGLOBAL, HWND, LPARAM, POINT, POINTL},
        Graphics::Gdi::ScreenToClient,
        System::{
            Com::{CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE,
                DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop,
                ReleaseStgMedium, RevokeDragDrop,
            },
            SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Shell::{
                IShellItemArray, SHCreateShellItemArrayFromDataObject, SHDoDragDrop,
                SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::EnumChildWindows,
        },
    },
    core::{BOOL, Ref, Result, implement},
};

use crate::{clipboard::decode, shell::data_object};
use nexus_shared_types::{ErrorCode, NexusError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropEffect {
    None,
    Copy,
    Move,
}

/// Where the pointer is, in pixels of the window, and what the user holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragPoint {
    pub x: i32,
    pub y: i32,
    pub control: bool,
    pub shift: bool,
    /// The program that offers the files lets others move them.
    pub can_move: bool,
}

/// Hears about files that are dragged over a window. Called on the thread that
/// owns the window, which must not wait.
pub trait DropHandler: Send + Sync {
    fn enter(&self, files: Vec<PathBuf>);
    /// Returns what would happen here, for the pointer.
    fn over(&self, point: DragPoint) -> DropEffect;
    fn leave(&self);
    fn dropped(&self, point: DragPoint) -> DropEffect;
}

/// Lets files be dropped on a window and everything in it, in place of what
/// was registered before. Call on the thread that owns the window.
pub fn accept_drops(
    window: isize,
    handler: &Arc<dyn DropHandler>,
) -> std::result::Result<(), NexusError> {
    unsafe extern "system" fn collect(child: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which outlives the enumeration.
        let children = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        children.push(child);
        true.into()
    }
    // Never undone: the thread shows windows until the program ends. Dragging
    // files out needs it as well.
    // SAFETY: a plain call for this thread.
    let mut result = unsafe { OleInitialize(None) };
    let window = HWND(window as *mut c_void);
    let mut windows = vec![window];
    // SAFETY: the callback only uses the vector, during this call.
    let _ = unsafe {
        EnumChildWindows(
            Some(window),
            Some(collect),
            LPARAM(&raw mut windows as isize),
        )
    };
    for target in windows {
        let zone: IDropTarget = DropZone {
            window: target.0 as isize,
            handler: Arc::clone(handler),
            active: false.into(),
        }
        .into();
        // SAFETY: an invalid window only makes the calls fail. Windows keeps
        // its own reference to the target.
        unsafe {
            let _ = RevokeDragDrop(target);
            let registered = RegisterDragDrop(target, &zone);
            // Parts of the interface may refuse; the window itself must not.
            if target == window {
                result = result.and(registered);
            }
        }
    }
    result.map_err(|_| {
        NexusError::new(
            ErrorCode::Unsupported,
            "Windows does not let Nexus take part in dragging files.",
        )
    })
}

/// Lets the user drag files until they let go of the button. Call on the
/// thread that owns the window, while the button is held.
pub fn drag_files(window: isize, paths: &[PathBuf]) -> std::result::Result<(), NexusError> {
    let data = data_object(paths)?;
    let effects = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
    // SAFETY: the object is valid during the call. The result is not used: a
    // target that moves files does so itself, and Nexus never deletes any.
    unsafe { SHDoDragDrop(Some(HWND(window as *mut _)), &data, None, effects) }
        .map(drop)
        .map_err(|_| NexusError::new(ErrorCode::IoError, "Windows could not drag these files."))
}

fn files_in(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    };
    // SAFETY: the format asks for global memory, so the answer holds a block
    // of it. The block is read within its size while locked, then released.
    unsafe {
        let Ok(mut medium) = data.GetData(&raw const format) else {
            return shell_items(data);
        };
        let memory = HGLOBAL(medium.u.hGlobal.0);
        let source = GlobalLock(memory).cast::<u8>();
        let files = if source.is_null() {
            Vec::new()
        } else {
            let files = decode(std::slice::from_raw_parts(source, GlobalSize(memory)));
            let _ = GlobalUnlock(memory);
            files
        };
        ReleaseStgMedium(&raw mut medium);
        files
    }
}

/// Explorer offers no plain paths when one has 260 or more characters.
fn shell_items(data: &IDataObject) -> Vec<PathBuf> {
    // SAFETY: the object is valid; each name is freed after it was copied.
    unsafe {
        let Ok(items) = SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) else {
            return Vec::new();
        };
        (0..items.GetCount().unwrap_or(0))
            .filter_map(|index| {
                // Fails for items that are not files.
                let name = items.GetItemAt(index).ok()?;
                let name = name.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let path = PathBuf::from(OsString::from_wide(name.as_wide()));
                CoTaskMemFree(Some(name.0.cast_const().cast()));
                Some(path)
            })
            .collect()
    }
}

#[implement(IDropTarget)]
struct DropZone {
    window: isize,
    handler: Arc<dyn DropHandler>,
    /// Files are over the window. Not every drag carries files.
    active: AtomicBool,
}

impl DropZone {
    fn point(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, allowed: DROPEFFECT) -> DragPoint {
        let mut point = POINT { x: at.x, y: at.y };
        // SAFETY: `point` is valid; a failure leaves it as it is.
        let _ = unsafe { ScreenToClient(HWND(self.window as *mut _), &raw mut point) };
        DragPoint {
            x: point.x,
            y: point.y,
            control: keys.contains(MK_CONTROL),
            shift: keys.contains(MK_SHIFT),
            can_move: allowed.contains(DROPEFFECT_MOVE),
        }
    }
}

fn answer(effect: DropEffect, allowed: DROPEFFECT) -> DROPEFFECT {
    allowed
        & match effect {
            DropEffect::None => DROPEFFECT_NONE,
            DropEffect::Copy => DROPEFFECT_COPY,
            DropEffect::Move => DROPEFFECT_MOVE,
        }
}

#[allow(non_snake_case, reason = "names of the interface")]
impl IDropTarget_Impl for DropZone_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let files = data.as_ref().map(files_in).unwrap_or_default();
        self.active.store(!files.is_empty(), Relaxed);
        if !files.is_empty() {
            self.handler.enter(files);
        }
        self.DragOver(keys, at, effect)
    }

    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: Windows passes a valid place for the effect, which holds the
        // allowed ones.
        let allowed = unsafe { *effect };
        let shown = if self.active.load(Relaxed) {
            self.handler.over(self.point(keys, at, allowed))
        } else {
            DropEffect::None
        };
        // SAFETY: as above.
        unsafe { *effect = answer(shown, allowed) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.active.swap(false, Relaxed) {
            self.handler.leave();
        }
        Ok(())
    }

    fn Drop(
        &self,
        _data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: as in `DragOver`.
        let allowed = unsafe { *effect };
        let done = if self.active.swap(false, Relaxed) {
            self.handler.dropped(self.point(keys, at, allowed))
        } else {
            DropEffect::None
        };
        // Nexus moves the files itself. If it said "move", the program they
        // come from would delete them.
        let told = match done {
            DropEffect::Copy => answer(DropEffect::Copy, allowed),
            _ => DROPEFFECT_NONE,
        };
        // SAFETY: as above.
        unsafe { *effect = told };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
        },
        core::w,
    };

    use super::*;

    #[derive(Default)]
    struct Log(Mutex<Vec<String>>);

    impl DropHandler for Log {
        fn enter(&self, files: Vec<PathBuf>) {
            self.0
                .lock()
                .unwrap()
                .push(format!("enter {}", files.len()));
        }
        fn over(&self, point: DragPoint) -> DropEffect {
            self.0
                .lock()
                .unwrap()
                .push(format!("over {}", point.control));
            if point.control {
                DropEffect::Copy
            } else {
                DropEffect::Move
            }
        }
        fn leave(&self) {
            self.0.lock().unwrap().push("leave".into());
        }
        fn dropped(&self, _: DragPoint) -> DropEffect {
            self.0.lock().unwrap().push("dropped".into());
            DropEffect::Move
        }
    }

    #[test]
    fn a_window_takes_files_once_it_accepts_them() {
        // SAFETY: a window of this thread that is never shown.
        let window = unsafe {
            let (class, style) = (w!("STATIC"), WINDOW_EX_STYLE::default());
            CreateWindowExW(
                style, class, None, WS_POPUP, 0, 0, 9, 9, None, None, None, None,
            )
        }
        .unwrap();
        let handler: Arc<dyn DropHandler> = Arc::new(Log::default());
        accept_drops(window.0 as isize, &handler).unwrap();
        // SAFETY: the window belongs to this thread.
        unsafe {
            RevokeDragDrop(window).unwrap();
            DestroyWindow(window).unwrap();
        }
        assert_eq!(Arc::strong_count(&handler), 1);
        assert!(accept_drops(window.0 as isize, &handler).is_err());
    }

    #[test]
    fn a_move_is_never_reported_to_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a ü.txt");
        std::fs::write(&file, "").unwrap();
        // SAFETY: this thread belongs to the test.
        unsafe { OleInitialize(None) }.unwrap();
        let data = data_object(&[file]).unwrap();
        let log = Arc::new(Log::default());
        let handler: Arc<dyn DropHandler> = Arc::clone(&log) as _;
        let zone: IDropTarget = DropZone {
            window: 0,
            handler,
            active: false.into(),
        }
        .into();
        let at = POINTL { x: 1, y: 1 };
        let mut effect = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        let mut copy_only = DROPEFFECT_COPY;
        // SAFETY: plays the part of Windows with valid arguments.
        unsafe {
            zone.DragEnter(&data, MODIFIERKEYS_FLAGS(0), at, &raw mut effect)
                .unwrap();
            assert_eq!(effect, DROPEFFECT_MOVE);
            zone.DragOver(MK_CONTROL, at, &raw mut copy_only).unwrap();
            assert_eq!(copy_only, DROPEFFECT_COPY);
            effect = DROPEFFECT_COPY | DROPEFFECT_MOVE;
            zone.Drop(&data, MODIFIERKEYS_FLAGS(0), at, &raw mut effect)
                .unwrap();
            assert_eq!(effect, DROPEFFECT_NONE);
            zone.DragLeave().unwrap();
        }
        assert_eq!(
            *log.0.lock().unwrap(),
            ["enter 1", "over false", "over true", "dropped"]
        );
    }
}
