use std::path::{Path, PathBuf};

use nexus_shared_types::{ErrorCode, LocationInfo, NexusError, PathSegment};

/// Longest path Windows supports, in UTF-16 units.
const MAX_PATH_UNITS: usize = 32_767;
const MAX_NAME_UNITS: usize = 255;

/// Turns user-entered text into an absolute path without touching the disk.
///
/// Accepts `X:\...` and `\\server\share\...` only. Device paths, alternate data
/// streams and names Win32 would rewrite are refused rather than interpreted.
pub fn parse_user_path(input: &str) -> Result<PathBuf, NexusError> {
    let text = input.trim();
    let text = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(text)
        .replace('/', "\\");
    if text.is_empty() {
        return Err(invalid("Enter a folder path."));
    }
    if text.encode_utf16().count() > MAX_PATH_UNITS {
        return Err(invalid("This path is longer than Windows supports."));
    }
    if text
        .chars()
        .any(|c| c.is_control() || matches!(c, '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Err(invalid(
            "This path contains characters Windows does not allow.",
        ));
    }

    let (root, rest) = split_root(&text)
        .ok_or_else(|| invalid("Enter a full path, such as C:\\Users or \\\\server\\share."))?;
    if rest.contains(':') {
        return Err(invalid("A colon is only allowed after the drive letter."));
    }
    let mut names: Vec<&str> = Vec::new();
    for name in rest.split('\\') {
        match name {
            "" | "." => {}
            ".." => {
                names.pop();
            }
            _ if is_ambiguous_name(name) => {
                return Err(invalid("Windows reserves a name used in this path."));
            }
            _ => names.push(name),
        }
    }
    Ok(PathBuf::from(root + &names.join("\\")))
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidPath, message)
}

/// Splits into a root ending with a backslash and the remaining text.
fn split_root(text: &str) -> Option<(String, &str)> {
    if let Some(share) = text.strip_prefix("\\\\") {
        let mut parts = share.splitn(3, '\\');
        let valid =
            |name: &&str| !name.is_empty() && !name.contains(':') && *name != "." && *name != "..";
        let server = parts.next().filter(valid)?;
        let name = parts.next().filter(valid)?;
        return Some((
            format!("\\\\{server}\\{name}\\"),
            parts.next().unwrap_or(""),
        ));
    }
    let letter = text.chars().next().filter(char::is_ascii_alphabetic)?;
    let rest = text[1..].strip_prefix(':')?;
    if !rest.is_empty() && !rest.starts_with('\\') {
        return None;
    }
    Some((format!("{}:\\", letter.to_ascii_uppercase()), rest))
}

/// Checks a name the user chose for a file or folder.
pub fn validate_name(name: &str) -> Result<(), NexusError> {
    if name.trim().is_empty() {
        return Err(invalid("Enter a name."));
    }
    if name.encode_utf16().count() > MAX_NAME_UNITS {
        return Err(invalid("This name is longer than Windows supports."));
    }
    if name.chars().any(|c| {
        c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return Err(invalid(
            "A name can’t contain any of these characters: \\ / : * ? \" < > |",
        ));
    }
    if name.ends_with(['.', ' ']) {
        return Err(invalid("A name can’t end with a dot or a space."));
    }
    if is_ambiguous_name(name) {
        return Err(invalid("Windows reserves this name."));
    }
    Ok(())
}

/// Whether Win32 would silently resolve this name to something else, such as
/// `report.` to `report` or `CON` to the console device.
pub fn is_ambiguous_name(name: &str) -> bool {
    if name.ends_with(['.', ' ']) {
        return true;
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    stem.strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|port| {
            let mut chars = port.chars();
            matches!(chars.next(), Some('1'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
        })
}

pub fn describe(path: &Path) -> LocationInfo {
    let mut segments: Vec<PathSegment> = path
        .ancestors()
        .map(|ancestor| {
            let path = ancestor.display().to_string();
            let label = match ancestor.file_name() {
                Some(name) => name.to_string_lossy().into_owned(),
                None => path.trim_end_matches('\\').to_owned(),
            };
            PathSegment { label, path }
        })
        .collect();
    segments.reverse();
    LocationInfo {
        path: path.display().to_string(),
        name: segments
            .last()
            .map_or_else(String::new, |s| s.label.clone()),
        segments,
    }
}

/// Whether `path` is `folder` or lies below it, ignoring case as Windows does.
/// Compares the text only; links are not resolved.
pub fn is_same_or_inside(path: &Path, folder: &Path) -> bool {
    let lower = |part: std::path::Component| part.as_os_str().to_string_lossy().to_lowercase();
    let mut parts = path.components();
    folder.components().all(|expected| {
        parts
            .next()
            .is_some_and(|part| lower(part) == lower(expected))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(input: &str) -> String {
        parse_user_path(input).unwrap().display().to_string()
    }

    fn rejected(input: &str) -> ErrorCode {
        parse_user_path(input).unwrap_err().code
    }

    #[test]
    fn accepts_absolute_drive_and_share_paths() {
        assert_eq!(parsed(r"C:\Users"), r"C:\Users");
        assert_eq!(parsed(r"\\server\share\docs"), r"\\server\share\docs");
        assert_eq!(parsed(r"C:\données\数据"), r"C:\données\数据");
    }

    #[test]
    fn accepts_common_ways_of_writing_a_path() {
        assert_eq!(parsed(r#"  "C:\Program Files"  "#), r"C:\Program Files");
        assert_eq!(parsed("C:/Users/Public"), r"C:\Users\Public");
        assert_eq!(parsed("d:"), r"D:\");
        assert_eq!(parsed(r"C:\Users\..\Windows"), r"C:\Windows");
        assert_eq!(parsed(r"C:\Users\"), r"C:\Users");
    }

    #[test]
    fn rejects_paths_that_depend_on_the_process_directory() {
        for input in ["", "   ", "Users", r"..\x", r"C:Users", r"\Users"] {
            assert_eq!(rejected(input), ErrorCode::InvalidPath, "{input:?}");
        }
    }

    #[test]
    fn rejects_device_and_verbatim_namespaces() {
        for input in [
            r"\\.\PhysicalDrive0",
            r"\\?\C:\Windows",
            "//./pipe/x",
            r"\??\C:\Windows",
            r"C:\Users\CON",
            r"C:\NUL.txt\x",
        ] {
            assert_eq!(rejected(input), ErrorCode::InvalidPath, "{input:?}");
        }
    }

    #[test]
    fn rejects_alternate_data_streams_and_illegal_characters() {
        for input in [
            r"C:\a.txt:Zone.Identifier",
            r"C:\a::$DATA",
            "C:\\a\0b",
            r"C:\a*",
            r"C:\a|b",
            "C:\\a\nb",
        ] {
            assert_eq!(rejected(input), ErrorCode::InvalidPath, "{input:?}");
        }
    }

    #[test]
    fn rejects_input_longer_than_windows_supports() {
        assert_eq!(
            rejected(&format!(r"C:\{}", "a".repeat(40_000))),
            ErrorCode::InvalidPath
        );
    }

    #[test]
    fn identifies_names_win32_would_rewrite() {
        for name in [
            "report.", "report ", "con", "NUL.txt", "com1", "LPT9.log", "CONIN$",
        ] {
            assert!(is_ambiguous_name(name), "{name:?}");
        }
        for name in ["report.txt", "console", "com10", ".gitignore", " lead"] {
            assert!(!is_ambiguous_name(name), "{name:?}");
        }
    }

    #[test]
    fn new_names_must_be_plain_file_names() {
        for name in [".gitignore", "a.b.c", " lead", "données 数据", "COM10"] {
            assert!(validate_name(name).is_ok(), "{name:?}");
        }
        let long = "a".repeat(256);
        for name in [
            "", "  ", "..", ".", "a.", "a ", r"..\a", "a/b", "a:b", "nul.txt", "a\n", &long,
        ] {
            assert_eq!(
                validate_name(name).unwrap_err().code,
                ErrorCode::InvalidPath,
                "{name:?}"
            );
        }
    }

    #[test]
    fn describes_breadcrumbs_from_root_to_leaf() {
        let info = describe(Path::new(r"C:\Users\Public"));
        assert_eq!(info.name, "Public");
        let segments: Vec<_> = info
            .segments
            .iter()
            .map(|s| (s.label.as_str(), s.path.as_str()))
            .collect();
        assert_eq!(
            segments,
            [
                ("C:", r"C:\"),
                ("Users", r"C:\Users"),
                ("Public", r"C:\Users\Public")
            ]
        );
    }

    #[test]
    fn describes_drive_and_share_roots() {
        assert_eq!(describe(Path::new(r"D:\")).name, "D:");
        let share = describe(Path::new(r"\\server\share\docs"));
        assert_eq!(share.segments[0].label, r"\\server\share");
        assert_eq!(share.segments.len(), 2);
    }

    #[test]
    fn containment_compares_whole_names_and_ignores_case() {
        let inside = |a: &str, b: &str| is_same_or_inside(Path::new(a), Path::new(b));
        assert!(inside(r"C:\Users\Ana\Été", r"c:\users\ANA"));
        assert!(inside(r"D:\x", r"D:\"));
        assert!(inside(r"D:\x", r"D:\x"));
        assert!(!inside(r"D:\xy", r"D:\x"));
        assert!(!inside(r"D:\", r"D:\x"));
    }
}
