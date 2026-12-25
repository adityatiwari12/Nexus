//! Lets browsers start Nexus to report downloads. This is a setting of the
//! current user, and the extension has to be added by hand.

use std::{fs, io, path::Path};

use nexus_shared_types::{BrowserLink, ErrorCode, NexusError};
use windows_registry::CURRENT_USER;

use crate::host::EXTENSION;

const MANIFEST: &str = include_str!("../../../apps/browser-extension/manifest.json");
const SCRIPT: &str = include_str!("../../../apps/browser-extension/background.js");
const ICON: &[u8] = include_bytes!("../../../apps/browser-extension/icon128.png");
/// The name in the script of the extension.
const HOST: &str = "io.github.adityatiwari12.nexus";

const BROWSERS: [(&str, &str); 2] = [
    ("Chrome", r"Software\Google\Chrome"),
    ("Edge", r"Software\Microsoft\Edge"),
];

/// Where the files for browsers are, and by which name they know Nexus.
#[derive(Clone, Debug)]
pub struct Link {
    pub folder: std::path::PathBuf,
    pub program: std::path::PathBuf,
    /// A test version has another name, so that it never replaces this one.
    pub host: String,
}

fn failed<E>(_: E) -> NexusError {
    NexusError::new(
        ErrorCode::IoError,
        "Windows did not let Nexus change the settings of your browsers.",
    )
}

impl Link {
    pub fn extension(&self) -> std::path::PathBuf {
        self.folder.join("extension")
    }

    fn manifest(&self) -> std::path::PathBuf {
        self.folder.join("host.json")
    }

    fn key(&self, browser: &str) -> String {
        format!(r"{browser}\NativeMessagingHosts\{}", self.host)
    }

    fn write_files(&self) -> io::Result<()> {
        let extension = self.extension();
        fs::create_dir_all(&extension)?;
        fs::write(extension.join("manifest.json"), MANIFEST)?;
        fs::write(
            extension.join("background.js"),
            SCRIPT.replace(HOST, &self.host),
        )?;
        fs::write(extension.join("icon128.png"), ICON)?;
        let manifest = serde_json::json!({
            "name": self.host,
            "description": "Nexus",
            "path": self.program,
            "type": "stdio",
            "allowed_origins": [format!("chrome-extension://{EXTENSION}/")],
        });
        fs::write(self.manifest(), serde_json::to_vec_pretty(&manifest)?)
    }

    pub fn status(&self) -> Vec<BrowserLink> {
        let manifest = self.manifest();
        BROWSERS
            .iter()
            .map(|(name, key)| {
                let value = CURRENT_USER
                    .open(self.key(key))
                    .and_then(|key| key.get_string(""));
                BrowserLink {
                    name: (*name).to_owned(),
                    connected: value.is_ok_and(|value| Path::new(&value) == manifest),
                }
            })
            .collect()
    }

    pub fn is_connected(&self) -> bool {
        self.status().iter().any(|browser| browser.connected)
    }

    /// Brings the files up to date after Nexus moved or changed.
    pub fn refresh(&self) {
        if self.is_connected() {
            let _ = self.write_files();
        }
    }

    pub fn connect(&self) -> Result<(), NexusError> {
        self.write_files().map_err(failed)?;
        let manifest = self.manifest();
        let manifest = manifest.to_str().ok_or(()).map_err(failed)?;
        for (_, browser) in BROWSERS {
            CURRENT_USER
                .create(self.key(browser))
                .and_then(|key| key.set_string("", manifest))
                .map_err(failed)?;
        }
        Ok(())
    }

    pub fn disconnect(&self) -> Result<(), NexusError> {
        for (_, browser) in BROWSERS {
            let key = self.key(browser);
            if CURRENT_USER.open(&key).is_ok() {
                CURRENT_USER.remove_tree(&key).map_err(failed)?;
            }
        }
        // The browser may still show the extension, which then does nothing.
        match fs::remove_dir_all(&self.folder) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(failed(e)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connects_only_under_its_own_name() {
        let dir = tempfile::tempdir().unwrap();
        let link = Link {
            folder: dir.path().join("browser"),
            program: r"C:\Nexus\nexus.exe".into(),
            host: format!("io.github.adityatiwari12.nexus.test{}", std::process::id()),
        };
        assert!(!link.is_connected());
        link.connect().unwrap();
        assert!(link.status().iter().all(|browser| browser.connected));
        let script = fs::read_to_string(link.extension().join("background.js")).unwrap();
        assert!(script.contains(&format!("\"{}\"", link.host)));
        link.disconnect().unwrap();
        assert!(!link.is_connected());
        assert!(!link.folder.exists());
        link.disconnect().unwrap();
    }
}
