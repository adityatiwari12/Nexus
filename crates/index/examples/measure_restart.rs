//! Measures the first scan of real folders and what a restart costs, with and
//! without the change journal. Creates and deletes its own temporary files.
//!
//! `cargo run --release -p nexus-index --example measure_restart [files]`

use std::{
    error::Error,
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use nexus_filesystem::CancelFlag;
use nexus_index::{Change, Index, Options};
use nexus_shared_types::RootState;
use rusqlite::Connection;

const FILES_PER_FOLDER: usize = 50;
const CHANGED: usize = 20;
const RUNS: usize = 5;

fn create(root: &Path, files: usize) -> std::io::Result<()> {
    let folders = files / FILES_PER_FOLDER;
    thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|worker| {
                scope.spawn(move || {
                    for folder in (worker..folders).step_by(8) {
                        let path = root
                            .join(format!("{}", folder % 40))
                            .join(folder.to_string());
                        fs::create_dir_all(&path)?;
                        for file in 0..FILES_PER_FOLDER {
                            fs::File::create(path.join(format!("file {file}.txt")))?;
                        }
                    }
                    Ok(())
                })
            })
            .collect();
        workers
            .into_iter()
            .try_for_each(|worker| worker.join().unwrap_or(Ok(())))
    })
}

fn open(data: &Path) -> std::io::Result<Index> {
    Index::open(Options {
        data: data.to_path_buf(),
        skipped: Vec::new(),
        programs: Vec::new(),
        places: Vec::new(),
    })
}

/// For a new location: it is ready only once it was read completely.
fn wait_until_ready(index: &Index) {
    let ready = || {
        let status = index.status();
        status.loaded
            && status
                .roots
                .iter()
                .all(|root| root.state == RootState::Ready)
    };
    while !ready() {
        thread::sleep(Duration::from_micros(500));
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let files = match std::env::args().nth(1) {
        Some(text) => text.parse()?,
        None => 100_000,
    };
    let dir = tempfile::tempdir()?;
    let (root, data) = (dir.path().join("files"), dir.path().join("data"));
    let started = Instant::now();
    create(&root, files)?;
    println!("created {files} files in {:.1?}", started.elapsed());

    let index = open(&data)?;
    let started = Instant::now();
    index.change(Change::Include(root.clone()))?;
    wait_until_ready(&index);
    println!(
        "first scan: {:.0?}, {} folders",
        started.elapsed(),
        index.folders_read()
    );
    drop(index);

    for journal in [false, true] {
        let mut times = Vec::new();
        let mut read = 0;
        for run in 0..RUNS {
            for folder in 0..CHANGED {
                let folder = root
                    .join((folder % 40).to_string())
                    .join(folder.to_string());
                fs::write(folder.join(format!("new {journal} {run}.txt")), "x")?;
            }
            if !journal {
                Connection::open(data.join("index.db"))?
                    .execute("UPDATE roots SET journal = NULL", [])?;
            }
            let started = Instant::now();
            let index = open(&data)?;
            // Until every change made in the meantime can be found.
            let name = format!("\"new {journal} {run}\"");
            while index.search(&name, None, &CancelFlag::default())?.total < CHANGED {
                thread::sleep(Duration::from_micros(500));
            }
            times.push(started.elapsed());
            // Work that is still going on belongs to this restart as well.
            thread::sleep(Duration::from_secs(1));
            read = index.folders_read();
        }
        times.sort();
        println!(
            "restart, journal {journal}, until {CHANGED} new files are found: median {:.0?}, longest {:.0?}, {read} folders",
            times[RUNS / 2],
            times[RUNS - 1]
        );
    }
    Ok(())
}
