use std::{
    fs, io,
    path::{Path, PathBuf},
};

use nexus_filesystem::is_same_or_inside;
use nexus_shared_types::{ErrorCode, NexusError};
use serde::{Deserialize, Serialize};

const FILE: &str = "search-locations.json";

/// What the user chose. Kept apart from the index, which may be rebuilt.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Locations {
    pub included: Vec<PathBuf>,
    pub excluded: Vec<PathBuf>,
    pub paused: bool,
}

fn refuse<T>(message: &str) -> Result<T, NexusError> {
    Err(NexusError::new(ErrorCode::Unsupported, message))
}

fn same(a: &Path, b: &Path) -> bool {
    is_same_or_inside(a, b) && is_same_or_inside(b, a)
}

impl Locations {
    pub fn load(folder: &Path) -> Self {
        fs::read(folder.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Replaces the file in one step, so that it is never half written.
    pub fn save(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        let temporary = folder.join(format!("{FILE}.new"));
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, folder.join(FILE))
    }

    pub fn include(&mut self, path: PathBuf) -> Result<(), NexusError> {
        if path.to_str().is_none() {
            return refuse("Nexus cannot save the name of this folder.");
        }
        if let Some(index) = self.excluded.iter().position(|known| same(known, &path)) {
            self.excluded.remove(index);
            return Ok(());
        }
        if self
            .included
            .iter()
            .any(|root| is_same_or_inside(&path, root))
        {
            return refuse("This folder is already searchable.");
        }
        // The new folder covers the ones inside it.
        self.included.retain(|root| !is_same_or_inside(root, &path));
        self.included.push(path);
        Ok(())
    }

    pub fn exclude(&mut self, path: PathBuf) -> Result<(), NexusError> {
        if path.to_str().is_none() {
            return refuse("Nexus cannot save the name of this folder.");
        }
        if self.included.iter().any(|root| same(root, &path)) {
            return refuse("Remove this location instead.");
        }
        if !self
            .included
            .iter()
            .any(|root| is_same_or_inside(&path, root))
        {
            return refuse("This folder is not searchable.");
        }
        if !self.excluded.iter().any(|known| same(known, &path)) {
            self.excluded.push(path);
        }
        Ok(())
    }

    pub fn remove(&mut self, path: &Path) {
        self.included.retain(|known| !same(known, path));
        self.excluded.retain(|known| !same(known, path));
        let included = &self.included;
        self.excluded
            .retain(|known| included.iter().any(|root| is_same_or_inside(known, root)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_never_overlap() {
        let mut locations = Locations::default();
        locations.include(r"C:\Work\A".into()).unwrap();
        assert!(locations.include(r"c:\work\a\B".into()).is_err());
        locations.include(r"C:\Work".into()).unwrap();
        assert_eq!(locations.included, [PathBuf::from(r"C:\Work")]);
        assert!(locations.exclude(r"D:\x".into()).is_err());
        assert!(locations.exclude(r"C:\Work".into()).is_err());
        locations.exclude(r"C:\Work\A".into()).unwrap();
        // Including an excluded folder takes the exclusion back.
        locations.include(r"C:\Work\a".into()).unwrap();
        assert!(locations.excluded.is_empty());
        locations.exclude(r"C:\Work\A".into()).unwrap();
        locations.remove(Path::new(r"C:\WORK"));
        assert_eq!(locations, Locations::default());
    }

    #[test]
    fn choices_survive_a_restart_and_damage_is_not_fatal() {
        let dir = tempfile::tempdir().unwrap();
        let mut locations = Locations::default();
        locations.include(r"C:\Été 😀".into()).unwrap();
        locations.paused = true;
        locations.save(dir.path()).unwrap();
        locations.save(dir.path()).unwrap();
        assert_eq!(Locations::load(dir.path()), locations);
        fs::write(dir.path().join(FILE), "{").unwrap();
        assert_eq!(Locations::load(dir.path()), Locations::default());
    }
}
