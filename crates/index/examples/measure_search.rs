//! Measures loading and searching a synthetic index. No user files are read.
//!
//! `cargo run --release -p nexus-index --example measure_search [items] [folder]`
//!
//! With a folder, only creates the index there, to try it in the application.

use std::{
    error::Error,
    fs,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use nexus_filesystem::CancelFlag;
use nexus_index::{Index, Options};
use rusqlite::{Connection, params};

const RUNS: usize = 60;
const FILES_PER_FOLDER: u64 = 12;
const WORDS: &[&str] = &[
    "annual",
    "budget",
    "draft",
    "final",
    "holiday",
    "invoice",
    "meeting",
    "notes",
    "photo",
    "plan",
    "project",
    "receipt",
    "report",
    "resume",
    "scan",
    "summary",
    "team",
    "travel",
    "Übersicht",
    "報告",
    "backup",
    "client",
    "design",
    "export",
    "index",
    "module",
    "test",
];
const EXTENSIONS: &[&str] = &[
    "pdf", "docx", "xlsx", "jpg", "png", "mp4", "txt", "js", "ts", "rs", "json", "zip",
];
const QUERIES: &[&str] = &[
    "zebra",
    "quarterly zebra",
    "report",
    "invoice 2025",
    "e",
    "pdf",
    "images from last month",
    "documents larger than 40 MB modified in 2025",
    "budgte zebra",
    "no such name anywhere",
];

/// Repeatable pseudo-random numbers.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }

    fn pick<'a>(&mut self, words: &[&'a str]) -> &'a str {
        words[self.below(words.len() as u64) as usize]
    }
}

fn percentile(sorted: &[Duration], part: f64) -> f64 {
    let index = ((sorted.len() as f64 * part) as usize).min(sorted.len() - 1);
    sorted[index].as_secs_f64() * 1000.0
}

fn main() -> Result<(), Box<dyn Error>> {
    let items: u64 = std::env::args()
        .nth(1)
        .map_or(Ok(1_000_000), |n| n.parse())?;
    let temporary = tempfile::tempdir()?;
    let kept = std::env::args_os().nth(2).map(PathBuf::from);
    let data = kept.as_deref().unwrap_or(temporary.path());
    let open = || {
        Index::open(Options {
            data: data.to_owned(),
            skipped: Vec::new(),
            programs: Vec::new(),
            places: Vec::new(),
        })
    };
    // Creates the file with the current schema.
    drop(open()?);

    let mut random = Random(42);
    let mut db = Connection::open(data.join("index.db"))?;
    let transaction = db.transaction()?;
    {
        let mut insert =
            transaction.prepare("INSERT INTO items VALUES (?1, ?2, ?3, ?1, ?4, 0, ?5, ?6, ?6)")?;
        insert.execute(params![0, None::<u32>, r"Q:\", 0x10, 0, 0])?;
        for slot in 1..items {
            let folder = slot % (FILES_PER_FOLDER + 1) == 1;
            // Folders come first, so every parent already exists.
            let folders = slot.div_ceil(FILES_PER_FOLDER + 1);
            let parent = match random.below(folders + 1) {
                0 => 0,
                n if n * (FILES_PER_FOLDER + 1) < slot => (n - 1) * (FILES_PER_FOLDER + 1) + 1,
                _ => 0,
            };
            let (a, b) = (random.pick(WORDS), random.pick(WORDS));
            let rare = if random.below(20_000) == 0 {
                "zebra "
            } else {
                ""
            };
            let number = random.below(100_000);
            let name = if folder {
                format!("{a} {b} {number}")
            } else {
                format!("{a} {rare}{b}_{number}.{}", random.pick(EXTENSIONS))
            };
            // Between 2022 and the end of 2026.
            let time = 132_853_824_000_000_000 + random.below(1_577_000_000_000_000) as i64;
            let size = random.below(50_000_000) as i64;
            insert.execute(params![
                slot.cast_signed(),
                parent.cast_signed(),
                name,
                if folder { 0x10 } else { 0x20 },
                size,
                time
            ])?;
        }
        transaction.execute("INSERT INTO roots (slot, checked) VALUES (0, 0)", [])?;
    }
    transaction.commit()?;
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    drop(db);
    let bytes = fs::metadata(data.join("index.db"))?.len();
    println!(
        "{items} items, {:.0} bytes each on disk",
        bytes as f64 / items as f64
    );

    // Paused, so that the imaginary drive is not looked for.
    fs::write(
        data.join("search-locations.json"),
        r#"{"included": ["Q:\\"], "paused": true}"#,
    )?;
    if kept.is_some() {
        return Ok(());
    }
    let started = Instant::now();
    let index = open()?;
    while !index.status().loaded {
        thread::sleep(Duration::from_millis(1));
    }
    println!(
        "loaded in {:.0} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
    let command = format!(
        "$p = Get-Process -Id {}; '{{0:N0}} MB private memory' -f ($p.PrivateMemorySize64 / 1MB)",
        std::process::id()
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-Command", &command])
        .output()?;
    print!("{}", String::from_utf8_lossy(&output.stdout));

    println!("| Search | Matches | p50 ms | p95 ms | p99 ms |\n|---|---|---|---|---|");
    for query in QUERIES {
        let mut times = Vec::with_capacity(RUNS);
        let mut total = 0;
        for _ in 0..RUNS {
            let started = Instant::now();
            let outcome = index.search(query, None, &CancelFlag::default())?;
            times.push(started.elapsed());
            total = outcome.total;
        }
        times.sort();
        println!(
            "| {query} | {total} | {:.1} | {:.1} | {:.1} |",
            percentile(&times, 0.5),
            percentile(&times, 0.95),
            percentile(&times, 0.99)
        );
    }
    Ok(())
}
