//! Stands in for the application in tests: Nexus itself is the program that
//! makes thumbnails when it is started with a special argument.

fn main() {
    #[cfg(windows)]
    match std::env::args().nth(1).as_deref() {
        Some("--make-thumbnails") => {
            let _ = nexus_thumbnails::serve();
        }
        // Does the same while it tries to change a file, like a harmful image.
        Some("--write") => {
            let path = std::env::temp_dir().join("nexus-make-thumbnails.txt");
            std::thread::spawn(move || {
                for attempt in 0..=u32::MAX {
                    let _ = std::fs::write(&path, attempt.to_string());
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            });
            std::thread::sleep(std::time::Duration::from_millis(50));
            let _ = nexus_thumbnails::serve();
        }
        // Never answers, like a file that hangs its reader.
        Some("--hang") => std::thread::sleep(std::time::Duration::from_secs(60)),
        // Anything else ends at once, like a crash.
        _ => {}
    }
}
