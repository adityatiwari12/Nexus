//! Stands in for the application in tests: Nexus itself is the program that
//! makes thumbnails when it is started with a special argument.

fn main() {
    #[cfg(windows)]
    match std::env::args().nth(1).as_deref() {
        Some("--make-thumbnails") => {
            let _ = nexus_thumbnails::serve();
        }
        // Never answers, like a file that hangs its reader.
        Some("--hang") => std::thread::sleep(std::time::Duration::from_secs(60)),
        // Anything else ends at once, like a crash.
        _ => {}
    }
}
