//! Measures the time to the first page of generated folders.
//!
//! ```text
//! cargo run --release -p nexus-filesystem --example measure_listing
//! ```
//! Files are created in a temporary directory and removed afterwards. Results
//! describe a warm filesystem cache because the files were just written.
#![expect(clippy::unwrap_used, reason = "a failed measurement should stop")]

use std::{fs::File, time::Instant};

use nexus_filesystem::Browser;
use nexus_shared_types::{ListRequest, Location, PageRequest, SortDirection, SortKey, ViewOptions};

const RUNS: usize = 40;

fn main() {
    println!("files | operation | p50 ms | p95 ms");
    for files in [100, 1_000, 10_000, 50_000] {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..files {
            File::create(dir.path().join(format!("document {i}.txt"))).unwrap();
        }
        measure(files, dir.path().to_str().unwrap());
    }
}

fn measure(files: usize, path: &str) {
    let view = |direction| ViewOptions {
        sort: SortKey::Name,
        direction,
        show_hidden: false,
        filter: String::new(),
    };
    let browser = Browser::default();
    let (mut first_page, mut resort) = (Vec::new(), Vec::new());
    for run in 0..RUNS {
        let start = Instant::now();
        let page = browser
            .list(&ListRequest {
                request_id: run.to_string(),
                location: Location::Path { path: path.into() },
                view: view(SortDirection::Ascending),
                page_size: 200,
            })
            .unwrap();
        first_page.push(start.elapsed().as_secs_f64() * 1e3);
        assert_eq!(page.total as usize, files);

        let start = Instant::now();
        browser
            .page(&PageRequest {
                listing_id: page.listing_id,
                view: view(SortDirection::Descending),
                offset: 0,
                page_size: 200,
            })
            .unwrap();
        resort.push(start.elapsed().as_secs_f64() * 1e3);
    }
    report(files, "first page", first_page);
    report(files, "re-sort", resort);
}

fn report(files: usize, operation: &str, mut samples: Vec<f64>) {
    samples.sort_by(f64::total_cmp);
    let at = |q: usize| samples[(samples.len() * q / 100).min(samples.len() - 1)];
    println!("{files} | {operation} | {:.2} | {:.2}", at(50), at(95));
}
