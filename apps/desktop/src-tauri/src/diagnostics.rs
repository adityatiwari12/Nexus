//! Facts about Nexus itself. Nothing about the user's files.

use std::{fs, path::Path};

use nexus_shared_types::{DataPart, Diagnostics};
use windows_registry::LOCAL_MACHINE;

fn windows_build() -> Option<String> {
    let key = LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let build = key.get_string("CurrentBuildNumber").ok()?;
    Some(match key.get_u32("UBR") {
        Ok(update) => format!("{build}.{update}"),
        Err(_) => build,
    })
}

/// Bytes in a folder of Nexus. Files that come and go meanwhile are skipped.
fn size(path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !metadata.is_dir() {
        return metadata.len();
    }
    let entries = fs::read_dir(path).into_iter().flatten().flatten();
    entries.map(|entry| size(&entry.path())).sum()
}

pub fn collect(version: String, data: &Path) -> Diagnostics {
    let entries = fs::read_dir(data).into_iter().flatten().flatten();
    let mut parts: Vec<DataPart> = entries
        .map(|entry| DataPart {
            name: entry.file_name().to_string_lossy().into_owned(),
            bytes: size(&entry.path()),
        })
        .collect();
    parts.sort_by_key(|part| std::cmp::Reverse(part.bytes));
    Diagnostics {
        version,
        windows: windows_build(),
        web_view: tauri::webview_version().ok(),
        data_folder: data.display().to_string(),
        data: parts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_what_nexus_keeps() {
        let dir = std::env::temp_dir().join(format!("nexus-diagnostics-{}", std::process::id()));
        fs::create_dir_all(dir.join("text").join("deep")).unwrap();
        fs::write(dir.join("index.db"), [0; 10]).unwrap();
        fs::write(dir.join("text").join("deep").join("x"), [0; 30]).unwrap();
        let report = collect("1".into(), &dir);
        fs::remove_dir_all(&dir).unwrap();
        let parts: Vec<_> = report
            .data
            .iter()
            .map(|part| (part.name.as_str(), part.bytes))
            .collect();
        assert_eq!(parts, [("text", 30), ("index.db", 10)]);
        assert!(
            report
                .windows
                .is_some_and(|build| build.starts_with(char::is_numeric))
        );
    }
}
