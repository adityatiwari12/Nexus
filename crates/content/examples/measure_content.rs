//! Measures reading and searching the text of real documents in a folder.
//! The indexes go to a temporary folder and are deleted at the end.
//!
//! `cargo run --release -p nexus-content --example measure_content <folder> [word]...`

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        path::PathBuf,
        sync::Arc,
        thread,
        time::{Duration, Instant},
    };

    use nexus_content::Content;
    use nexus_filesystem::CancelFlag;
    use nexus_index::{Change, Index, Known, Options};
    use nexus_shared_types::ContentState;

    const EXTRACT: &str = "--extract-text";
    const RUNS: usize = 60;

    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().ok_or("name a folder")?;
    if folder == EXTRACT {
        return Ok(nexus_extract::serve()?);
    }
    let words: Vec<String> = arguments.collect();
    let data = tempfile::tempdir()?;
    let index = Arc::new(Index::open(Options {
        data: data.path().to_owned(),
        skipped: Vec::new(),
        programs: Vec::new(),
        places: Vec::new(),
    })?);
    index.change(Change::Include(PathBuf::from(folder)))?;
    thread::sleep(Duration::from_secs(3));
    let content = Content::open(
        data.path(),
        Arc::clone(&index),
        std::env::current_exe()?,
        EXTRACT,
    )?;
    let start = Instant::now();
    content.enable(true);
    loop {
        thread::sleep(Duration::from_millis(20));
        let status = content.status();
        if status.state == ContentState::Ready && status.documents > 0 {
            println!("{} documents in {:.1?}", status.documents, start.elapsed());
            println!("{:?}", status.unread);
            break;
        }
    }
    for word in &words {
        let mut times = Vec::new();
        let mut matches = 0;
        for _ in 0..RUNS {
            let start = Instant::now();
            let found = index.search_with(word, None, &CancelFlag::default(), |query| Known {
                texts: content.search(query),
                ..Known::default()
            })?;
            times.push(start.elapsed());
            matches = found.total;
        }
        times.sort();
        println!(
            "{word}: {matches} matches, p50 {:.1?}, p95 {:.1?}",
            times[RUNS / 2],
            times[RUNS * 95 / 100]
        );
    }
    Ok(())
}
