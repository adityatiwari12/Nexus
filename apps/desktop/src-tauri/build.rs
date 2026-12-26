/// Commands not listed here, or not granted in `capabilities/`, are rejected.
const COMMANDS: &[&str] = &[
    "list_directory",
    "list_page",
    "cancel_request",
    "open_entry",
    "places",
    "show_window_menu",
    "entry_ids",
    "locate_entries",
    "clipboard_state",
    "write_clipboard",
    "clear_clipboard",
    "paste",
    "delete_entries",
    "rename_entry",
    "create_folder",
    "watch_operations",
    "resolve_conflict",
    "cancel_operation",
    "undo_operation",
    "operation_history",
    "clear_operation_history",
    "close_window",
    "search",
    "watch_index",
    "change_index",
    "watch_content",
    "change_content",
    "excerpts",
    "thumbnails",
    "preview",
    "preview_image",
    "watch_downloads",
    "change_downloads",
    "list_downloads",
    "assign_source",
    "preview_rule",
    "watch_folder",
    "transfer_entries",
    "drag_entries",
    "watch_drags",
    "drag_target",
    "drop_files",
    "storage",
    "watch_duplicates",
    "change_duplicates",
    "list_duplicates",
    "extra_copies",
    "whole_groups",
    "diagnostics",
    "system_usage",
    "shell_action",
];

fn main() {
    // The linker writes a hash of the program where it would write the time.
    println!("cargo::rustc-link-arg-bins=/Brepro");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("the Tauri configuration must be valid");
}
