/// Folders that programs fill, by their lowercase names.
const TOOL_FOLDERS: [&str; 4] = [
    "node_modules",
    "bower_components",
    "site-packages",
    "__pycache__",
];

/// Whether a lowercase name says that a file or folder belongs to a program
/// and not to the user. Programs from other systems begin names with a dot to
/// hide them, which Windows does not know about.
pub fn is_tool_name(name: &str, directory: bool) -> bool {
    name.starts_with('.') || (directory && TOOL_FOLDERS.contains(&name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_tools_by_whole_names() {
        assert!(is_tool_name(".cargo", true));
        assert!(is_tool_name(".gitignore", false));
        assert!(is_tool_name("node_modules", true));
        assert!(!is_tool_name("node_modules", false));
        assert!(!is_tool_name("my node_modules", true));
        assert!(!is_tool_name("report.pdf", false));
    }
}
