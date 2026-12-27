//! Lets Windows open folders with Nexus. These are settings of the current
//! user, which Windows reads before those of the computer. What was set
//! before is kept next to them and comes back.

use std::path::Path;

use windows_registry::{CURRENT_USER, Key, Result};

/// Starts Nexus with a folder to show, or with its first view.
pub const OPEN: &str = "--open";
/// Gives folders back to Explorer. The uninstaller asks for it.
pub const RELEASE: &str = "--release-folders";

/// Folders and drives that are double-clicked.
const CLASSES: [&str; 2] = ["Directory", "Drive"];
/// What Windows runs for Win+E.
const NEW_WINDOW: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow";
/// Makes Windows ask Explorer instead of running a command, unless it is empty.
const DELEGATE: &str = "DelegateExecute";
const BEFORE: &str = "Before";

pub struct FolderHandler {
    /// Where Windows looks up what opens what.
    root: String,
    /// Names Nexus. A test version has another name.
    verb: String,
    program: String,
}

fn text(key: &Key, name: &str) -> Option<String> {
    key.get_string(name).ok().filter(|text| !text.is_empty())
}

impl FolderHandler {
    pub fn new(identifier: &str, program: &Path) -> Self {
        Self::at(r"Software\Classes", identifier, program)
    }

    fn at(root: &str, identifier: &str, program: &Path) -> Self {
        let name = identifier.split_once(".nexus").map_or("", |(_, rest)| rest);
        Self {
            root: root.to_owned(),
            verb: format!("nexus{}", name.replace('.', "-")),
            program: program.display().to_string(),
        }
    }

    fn shell(&self, class: &str) -> String {
        format!(r"{}\{class}\shell", self.root)
    }

    fn command(&self) -> String {
        format!(r#""{}" {OPEN}"#, self.program)
    }

    pub fn is_on(&self) -> bool {
        CLASSES.iter().all(|class| {
            let shell = self.shell(class);
            let command = CURRENT_USER.open(format!(r"{shell}\{}\command", self.verb));
            CURRENT_USER
                .open(&shell)
                .is_ok_and(|key| text(&key, "").as_ref() == Some(&self.verb))
                && command.is_ok_and(|key| {
                    text(&key, "").is_some_and(|known| known.starts_with(&self.command()))
                })
        })
    }

    pub fn set(&self, on: bool) -> Result<()> {
        if on {
            // Half of it would be confusing.
            self.take().inspect_err(|_| {
                let _ = self.release();
            })
        } else {
            self.release()
        }
    }

    fn take(&self) -> Result<()> {
        for class in CLASSES {
            let shell = CURRENT_USER.create(self.shell(class))?;
            let own = shell.create(&self.verb)?;
            own.set_string("", "Open in Nexus")?;
            own.set_string("Icon", &self.program)?;
            let command = own.create("command")?;
            command.set_string("", format!(r#"{} "%1""#, self.command()))?;
            if let Some(before) = text(&shell, "").filter(|before| *before != self.verb) {
                own.set_string(BEFORE, before)?;
            }
            // Last: from now on Windows uses it.
            shell.set_string("", &self.verb)?;
        }
        let window = CURRENT_USER.create(format!(r"{}\{NEW_WINDOW}\command", self.root))?;
        if let Some(before) = text(&window, "").filter(|before| *before != self.command()) {
            window.set_string(BEFORE, before)?;
        }
        window.set_string("", self.command())?;
        window.set_string(DELEGATE, "")
    }

    /// Changes nothing that another program has set since.
    fn release(&self) -> Result<()> {
        for class in CLASSES {
            let Ok(shell) = CURRENT_USER
                .options()
                .read()
                .write()
                .open(self.shell(class))
            else {
                continue;
            };
            if text(&shell, "").as_ref() == Some(&self.verb) {
                let before = shell.open(&self.verb).ok();
                match before.and_then(|own| text(&own, BEFORE)) {
                    Some(before) => shell.set_string("", before)?,
                    None => shell.remove_value("")?,
                }
            }
            if shell.open(&self.verb).is_ok() {
                shell.remove_tree(&self.verb)?;
            }
            self.tidy(&format!(r"{class}\shell"));
        }
        let path = format!(r"{}\{NEW_WINDOW}\command", self.root);
        let Ok(window) = CURRENT_USER.options().read().write().open(&path) else {
            return Ok(());
        };
        let ours = text(&window, "").is_some_and(|known| known == self.command());
        match text(&window, BEFORE) {
            Some(before) if ours => {
                window.set_string("", before)?;
                window.remove_value(BEFORE)
            }
            None if ours => {
                CURRENT_USER.remove_tree(&path)?;
                self.tidy(NEW_WINDOW);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Removes a key and those above it, as long as nothing is in them.
    fn tidy(&self, path: &str) {
        let mut path = path;
        loop {
            let full = format!(r"{}\{path}", self.root);
            let empty = CURRENT_USER.open(&full).is_ok_and(|key| {
                key.keys().is_ok_and(|mut keys| keys.next().is_none())
                    && key.values().is_ok_and(|mut values| values.next().is_none())
            });
            // An empty key that stays does no harm.
            if !empty || CURRENT_USER.remove_tree(&full).is_err() {
                return;
            }
            match path.rsplit_once('\\') {
                Some((above, _)) => path = above,
                None => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place of its own, away from what Windows uses.
    struct Place(String);

    impl Place {
        fn new(name: &str) -> Self {
            Self(format!(
                r"Software\NexusTests\{name}-{}",
                std::process::id()
            ))
        }

        fn handler(&self, program: &str) -> FolderHandler {
            FolderHandler::at(&self.0, "io.github.x.nexus", Path::new(program))
        }

        fn value(&self, path: &str, name: &str) -> Option<String> {
            let key = CURRENT_USER.open(format!(r"{}\{path}", self.0)).ok()?;
            key.get_string(name).ok()
        }

        fn put(&self, path: &str, value: &str) {
            let key = CURRENT_USER.create(format!(r"{}\{path}", self.0)).unwrap();
            key.set_string("", value).unwrap();
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = CURRENT_USER.remove_tree(&self.0);
        }
    }

    const WINDOW: &str =
        r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command";

    #[test]
    fn folders_and_win_e_open_nexus_until_it_lets_go() {
        let place = Place::new("switch");
        let nexus = place.handler(r"C:\My Apps\nexus.exe");
        assert!(!nexus.is_on());
        nexus.set(false).unwrap();
        for _ in 0..2 {
            nexus.set(true).unwrap();
            assert!(nexus.is_on());
        }
        let command = place.value(r"Drive\shell\nexus\command", "").unwrap();
        assert_eq!(command, r#""C:\My Apps\nexus.exe" --open "%1""#);
        let window = place.value(WINDOW, "").unwrap();
        assert_eq!(window, r#""C:\My Apps\nexus.exe" --open"#);
        assert_eq!(place.value(WINDOW, DELEGATE).as_deref(), Some(""));
        // Another copy of Nexus does not claim to be the one.
        assert!(!place.handler(r"D:\nexus.exe").is_on());
        nexus.set(false).unwrap();
        assert!(!nexus.is_on());
        assert_eq!(place.value(r"Directory\shell", ""), None);
        assert_eq!(place.value(r"Directory\shell\nexus", ""), None);
        assert_eq!(place.value(WINDOW, DELEGATE), None);
        // Nothing is left behind.
        let root = CURRENT_USER.open(&place.0).unwrap();
        assert_eq!(root.keys().unwrap().count(), 0);
    }

    #[test]
    fn what_was_set_before_comes_back() {
        let place = Place::new("before");
        place.put(r"Directory\shell", "other");
        place.put(WINDOW, "other.exe");
        let nexus = place.handler("nexus.exe");
        nexus.set(true).unwrap();
        nexus.set(true).unwrap();
        nexus.set(false).unwrap();
        let other = |path| place.value(path, "").unwrap();
        assert_eq!(other(r"Directory\shell"), "other");
        assert_eq!(other(WINDOW), "other.exe");
        assert_eq!(place.value(WINDOW, BEFORE), None);
        // Someone else took over in the meantime.
        nexus.set(true).unwrap();
        place.put(r"Directory\shell", "newer");
        place.put(WINDOW, "newer.exe");
        nexus.set(false).unwrap();
        assert_eq!(other(r"Directory\shell"), "newer");
        assert_eq!(other(WINDOW), "newer.exe");
    }

    #[test]
    fn a_test_version_has_another_name() {
        let verb = |identifier| FolderHandler::new(identifier, Path::new("x")).verb;
        assert_eq!(verb("io.github.x.nexus"), "nexus");
        assert_eq!(verb("io.github.x.nexus.apptest"), "nexus-apptest");
    }
}
