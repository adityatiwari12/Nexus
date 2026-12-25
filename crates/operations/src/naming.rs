use std::{
    ffi::{OsStr, OsString},
    path::Path,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Numbering {
    /// `report (2).pdf`, when another item has the name.
    Another,
    /// `report - Copy.pdf`, when duplicating within a folder.
    Duplicate,
}

/// The `attempt`th alternative name, starting at 1. Keeps the extension of
/// files, and all of a folder's name.
pub fn alternative(name: &OsStr, directory: bool, numbering: Numbering, attempt: u32) -> OsString {
    let path = Path::new(name);
    let (stem, extension) = if directory {
        (name, None)
    } else {
        (path.file_stem().unwrap_or(name), path.extension())
    };
    let mut result = stem.to_os_string();
    match (numbering, attempt) {
        (Numbering::Another, n) => result.push(format!(" ({})", n + 1)),
        (Numbering::Duplicate, 1) => result.push(" - Copy"),
        (Numbering::Duplicate, n) => result.push(format!(" - Copy ({n})")),
    }
    if let Some(extension) = extension {
        result.push(".");
        result.push(extension);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(name: &str, directory: bool, numbering: Numbering, attempt: u32) -> String {
        alternative(OsStr::new(name), directory, numbering, attempt)
            .into_string()
            .unwrap()
    }

    #[test]
    fn numbers_before_the_extension() {
        use Numbering::{Another, Duplicate};
        assert_eq!(name("a.tar.gz", false, Another, 1), "a.tar (2).gz");
        assert_eq!(name("report.pdf", false, Another, 2), "report (3).pdf");
        assert_eq!(name("report.pdf", false, Duplicate, 1), "report - Copy.pdf");
        assert_eq!(
            name("report.pdf", false, Duplicate, 2),
            "report - Copy (2).pdf"
        );
        assert_eq!(name(".gitignore", false, Another, 1), ".gitignore (2)");
        assert_eq!(name("v1.2", true, Another, 1), "v1.2 (2)");
    }
}
