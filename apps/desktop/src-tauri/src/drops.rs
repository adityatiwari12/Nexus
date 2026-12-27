//! Files that the user drags to the window, and what happens to them there.

use std::{
    path::{Component, Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use nexus_filesystem::is_same_or_inside;
use nexus_operations::TransferMode;
use nexus_platform_win::{DragPoint, DropEffect, DropHandler};
use nexus_shared_types::{DragEffect, DragEvent, ErrorCode, NexusError};

type Listener = Box<dyn Fn(DragEvent) + Send>;

#[derive(Default)]
struct State {
    /// Tells drags apart.
    drag: u32,
    files: Vec<PathBuf>,
    /// Where the interface says the pointer is.
    folder: Option<PathBuf>,
    last: Option<DragPoint>,
    problem: Option<NexusError>,
    listener: Option<Listener>,
}

/// Knows which files are dragged. The interface knows which folder is under
/// the pointer, and never learns the paths of files from other programs.
#[derive(Default)]
pub struct Drops {
    state: Mutex<State>,
}

fn volume(path: &Path) -> Option<Component<'_>> {
    path.components().next()
}

/// What dropping files on a folder does, by the rules of Explorer: moving on
/// the same drive, copying to another, or what the keys say.
fn effect(files: &[PathBuf], folder: &Path, at: DragPoint) -> DropEffect {
    if files.is_empty() || files.iter().any(|file| is_same_or_inside(folder, file)) {
        return DropEffect::None;
    }
    let same_drive = files.iter().all(|file| volume(file) == volume(folder));
    let moves = at.can_move && !at.control && (at.shift || same_drive);
    if !moves {
        return DropEffect::Copy;
    }
    if files.iter().all(|file| file.parent() == Some(folder)) {
        return DropEffect::None;
    }
    DropEffect::Move
}

fn shown(effect: DropEffect) -> DragEffect {
    match effect {
        DropEffect::None => DragEffect::None,
        DropEffect::Copy => DragEffect::Copy,
        DropEffect::Move => DragEffect::Move,
    }
}

impl State {
    fn effect(&self, at: DragPoint) -> DropEffect {
        let folder = self.folder.as_deref();
        folder.map_or(DropEffect::None, |to| effect(&self.files, to, at))
    }
}

impl Drops {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Remembers why the window can't take files.
    pub fn fail(&self, problem: NexusError) {
        self.state().problem = Some(problem);
    }

    pub fn listen(&self, listener: Listener) -> Result<(), NexusError> {
        let mut state = self.state();
        state.listener = Some(listener);
        state.problem.clone().map_or(Ok(()), Err)
    }

    /// Follows the pointer. Returns what a drop would do there.
    pub fn point_at(&self, folder: Option<PathBuf>) -> DragEffect {
        let mut state = self.state();
        state.folder = folder;
        shown(state.last.map_or(DropEffect::None, |at| state.effect(at)))
    }

    /// The files of a drag and how to transfer them to a folder.
    pub fn take(
        &self,
        drag: u32,
        folder: &Path,
    ) -> Result<(Vec<PathBuf>, TransferMode), NexusError> {
        let state = self.state();
        let nothing = || NexusError::new(ErrorCode::Unsupported, "There is nothing to drop here.");
        let at = state
            .last
            .filter(|_| state.drag == drag)
            .ok_or_else(nothing)?;
        let mode = match effect(&state.files, folder, at) {
            DropEffect::None => return Err(nothing()),
            DropEffect::Copy => TransferMode::Copy,
            DropEffect::Move => TransferMode::Move,
        };
        Ok((state.files.clone(), mode))
    }

    /// `drag` is set when the user let go.
    fn follow(&self, point: DragPoint, drag: Option<u32>) -> DropEffect {
        let mut state = self.state();
        let moved = state.last.replace(point) != Some(point);
        let effect = state.effect(point);
        let DragPoint { x, y, .. } = point;
        // Windows repeats itself while the pointer rests.
        if (moved || drag.is_some())
            && let Some(listener) = &state.listener
        {
            listener(match drag {
                Some(drag) => DragEvent::Dropped { x, y, drag },
                None => DragEvent::Over {
                    x,
                    y,
                    count: u32::try_from(state.files.len()).unwrap_or(u32::MAX),
                    effect: shown(effect),
                },
            });
        }
        effect
    }
}

impl DropHandler for Drops {
    fn enter(&self, files: Vec<PathBuf>) {
        let mut state = self.state();
        state.drag += 1;
        state.files = files;
        state.folder = None;
        state.last = None;
    }

    fn over(&self, point: DragPoint) -> DropEffect {
        self.follow(point, None)
    }

    fn leave(&self) {
        let mut state = self.state();
        state.files.clear();
        state.last = None;
        if let Some(listener) = &state.listener {
            listener(DragEvent::Leave);
        }
    }

    fn dropped(&self, point: DragPoint) -> DropEffect {
        let drag = self.state().drag;
        self.follow(point, Some(drag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: DragPoint = DragPoint {
        x: 0,
        y: 0,
        control: false,
        shift: false,
        can_move: true,
    };

    #[test]
    fn drops_follow_the_rules_of_explorer() {
        let files = [PathBuf::from(r"C:\a\x.txt"), PathBuf::from(r"C:\a\Sub")];
        let control = DragPoint {
            control: true,
            ..HERE
        };
        let shift = DragPoint {
            shift: true,
            ..HERE
        };
        let guarded = DragPoint {
            can_move: false,
            ..HERE
        };
        let on = |folder: &str, at| effect(&files, Path::new(folder), at);
        assert_eq!(on(r"C:\b", HERE), DropEffect::Move);
        assert_eq!(on(r"C:\b", control), DropEffect::Copy);
        assert_eq!(on(r"C:\b", guarded), DropEffect::Copy);
        assert_eq!(on(r"D:\b", HERE), DropEffect::Copy);
        assert_eq!(on(r"D:\b", shift), DropEffect::Move);
        assert_eq!(on(r"C:\a", HERE), DropEffect::None);
        assert_eq!(on(r"C:\a", control), DropEffect::Copy);
        for inside in [r"C:\a\Sub", r"C:\a\Sub\deep"] {
            assert_eq!(on(inside, control), DropEffect::None);
        }
    }

    #[test]
    fn the_interface_hears_what_a_drop_would_do() {
        let drops = Drops::default();
        let heard = std::sync::Arc::new(Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&heard);
        let listener = Box::new(move |event| log.lock().unwrap().push(event));
        drops.listen(listener).unwrap();
        let folder = || Some(PathBuf::from(r"C:\b"));
        assert_eq!(drops.point_at(folder()), DragEffect::None);
        drops.enter(vec![PathBuf::from(r"C:\a\x.txt")]);
        drops.over(HERE);
        assert_eq!(drops.point_at(folder()), DragEffect::Move);
        // Resting says nothing new, but pressing a key does.
        drops.over(HERE);
        let control = DragPoint {
            control: true,
            ..HERE
        };
        drops.over(control);
        let over = |effect| DragEvent::Over {
            x: 0,
            y: 0,
            count: 1,
            effect,
        };
        let expected = [over(DragEffect::None), over(DragEffect::Copy)];
        assert_eq!(*heard.lock().unwrap(), expected);
    }

    #[test]
    fn only_files_that_were_dropped_can_be_taken() {
        let drops = Drops::default();
        let folder = Path::new(r"C:\b");
        assert!(drops.take(0, folder).is_err());
        drops.enter(vec![PathBuf::from(r"C:\a\x.txt")]);
        assert_eq!(drops.over(HERE), DropEffect::None);
        drops.point_at(Some(folder.into()));
        assert_eq!(drops.dropped(HERE), DropEffect::Move);
        let (files, mode) = drops.take(1, folder).unwrap();
        assert_eq!((files.len(), mode), (1, TransferMode::Move));
        drops.enter(vec![PathBuf::from(r"C:\a\y.txt")]);
        drops.over(HERE);
        assert!(drops.take(1, folder).is_err());
        drops.leave();
        assert!(drops.take(2, folder).is_err());
    }
}
