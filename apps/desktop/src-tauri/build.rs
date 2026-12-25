/// Commands not listed here, or not granted in `capabilities/`, are rejected.
const COMMANDS: &[&str] = &[
    "list_directory",
    "list_page",
    "cancel_request",
    "open_entry",
    "places",
    "show_window_menu",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("the Tauri configuration must be valid");
}
