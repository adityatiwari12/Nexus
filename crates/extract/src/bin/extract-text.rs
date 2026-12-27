//! Stands in for the application in tests: Nexus itself is the program that
//! reads documents when it is started with a special argument.

fn main() {
    #[cfg(windows)]
    match std::env::args().nth(1).as_deref() {
        Some("--extract-text") => {
            let _ = nexus_extract::serve();
        }
        Some("--view-document") => {
            let _ = nexus_extract::serve_views();
        }
        // Never answers, like a parser that hangs.
        Some("--hang") => std::thread::sleep(std::time::Duration::from_secs(60)),
        // Tries what a document that takes over the process might try.
        Some("--probe") => probe(),
        _ => {}
    }
}

#[cfg(windows)]
fn probe() {
    use std::{fs, process::Command};

    // Waits until the limits are in place, as the real one does.
    let mut start = String::new();
    let _ = std::io::stdin().read_line(&mut start);
    let path = start.trim();
    let before = fs::write(path, "before").is_ok();
    let restricted = nexus_platform_win::restrict_this_process().is_ok();
    let write = fs::write(path, "after").is_ok();
    let start = Command::new("cmd").args(["/c", "exit"]).status().is_ok();
    let mut memory: Vec<u8> = Vec::new();
    let allocate = memory.try_reserve_exact(64 * 1024 * 1024).is_ok();
    println!("{before} {restricted} {write} {start} {allocate}");
}
