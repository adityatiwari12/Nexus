//! Folders that Windows or another program asks Nexus to show.

use std::sync::{Mutex, PoisonError};

use nexus_shared_types::Opening;

use crate::folder_handler::OPEN;

type Listener = Box<dyn Fn(Opening) + Send>;

#[derive(Default)]
struct State {
    /// Asked for before the interface was ready.
    waiting: Vec<Opening>,
    listener: Option<Listener>,
}

#[derive(Default)]
pub struct Openings {
    state: Mutex<State>,
}

/// What a start of the program asks for. The interface checks the folder like
/// a path that the user typed.
pub fn requested(mut arguments: impl Iterator<Item = String>) -> Option<Opening> {
    if arguments.next()? != OPEN {
        return None;
    }
    let folder = arguments.next().map(|text| {
        // Windows writes a drive as `"D:\"`, where the backslash makes the
        // quotation mark a part of the text.
        let path = text.trim_end_matches('"');
        if path.ends_with(':') {
            format!("{path}\\")
        } else {
            path.to_owned()
        }
    });
    Some(Opening {
        folder: folder.filter(|path| !path.is_empty()),
    })
}

impl Openings {
    pub fn add(&self, opening: Opening) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match &state.listener {
            Some(listener) => listener(opening),
            None => state.waiting.push(opening),
        }
    }

    pub fn listen(&self, listener: Listener) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        for opening in state.waiting.drain(..) {
            listener(opening);
        }
        state.listener = Some(listener);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc::channel};

    use super::*;

    fn folder(arguments: &[&str]) -> Option<Option<String>> {
        let arguments = arguments.iter().map(|&text| text.to_owned());
        requested(arguments).map(|opening| opening.folder)
    }

    #[test]
    fn reads_what_windows_passes() {
        assert_eq!(folder(&[]), None);
        assert_eq!(folder(&["--other", "x"]), None);
        assert_eq!(folder(&["--open"]), Some(None));
        assert_eq!(folder(&["--open", ""]), Some(None));
        let known = |text: &str| Some(Some(text.to_owned()));
        assert_eq!(folder(&["--open", r"C:\My files"]), known(r"C:\My files"));
        assert_eq!(folder(&["--open", "D:\""]), known(r"D:\"));
        assert_eq!(folder(&["--open", r"D:\"]), known(r"D:\"));
    }

    #[test]
    fn requests_wait_for_the_interface() {
        let openings = Arc::new(Openings::default());
        let opening = |name: &str| Opening {
            folder: Some(name.to_owned()),
        };
        openings.add(opening("early"));
        let (sender, heard) = channel();
        openings.listen(Box::new(move |opening| sender.send(opening).unwrap()));
        openings.add(opening("late"));
        let heard: Vec<_> = heard.try_iter().collect();
        assert_eq!(heard, [opening("early"), opening("late")]);
    }
}
