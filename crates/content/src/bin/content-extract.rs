//! Stands in for the application in tests, which reads documents in a
//! process of its own.

fn main() {
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--extract-text") {
        let _ = nexus_extract::serve();
    }
}
