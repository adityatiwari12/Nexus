//! Runs the separate process for real.
#![cfg(windows)]

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use nexus_extract::{Extractor, Failure, Format, MAX_FILE, Viewer};
use nexus_platform_win::{ProcessLimits, prepare_command};
use nexus_shared_types::{DocumentLayout, PageSize};

fn extractor(argument: &'static str, seconds: u64) -> Extractor {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_extract-text"));
    Extractor::new(program, argument, Duration::from_secs(seconds))
}

/// A page with one line of text.
fn pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R\
         /Resources<</Font<</F1 5 0 R>>>>>>"
            .to_owned(),
        format!("<</Length {}>>stream\n{stream}\nendstream", stream.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_owned(),
    ];
    let mut file = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (number, object) in (1..).zip(&objects) {
        offsets.push(file.len());
        file.push_str(&format!("{number} 0 obj\n{object}\nendobj\n"));
    }
    let start = file.len();
    file.push_str("xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        file.push_str(&format!("{offset:010} 00000 n \n"));
    }
    file.push_str(&format!(
        "trailer<</Size 6/Root 1 0 R>>\nstartxref\n{start}\n%%EOF"
    ));
    file.into_bytes()
}

#[test]
fn reads_one_document_after_another() {
    let mut extractor = extractor("--extract-text", 20);
    for text in ["first line", "second"] {
        let found = extractor
            .extract(Format::Plain, text.as_bytes(), 100)
            .unwrap();
        assert_eq!(found.text, text);
    }
    let found = extractor
        .extract(Format::Pdf, &pdf("Quarterly budget"), 100)
        .unwrap();
    assert!(found.text.contains("Quarterly budget"), "{found:?}");
}

#[test]
fn damaged_documents_do_not_stop_the_next_ones() {
    let mut extractor = extractor("--extract-text", 20);
    let mut cut = pdf("x");
    cut.truncate(cut.len() / 2);
    for (format, bytes) in [
        (Format::Pdf, cut.as_slice()),
        (Format::Pdf, b"%PDF-1.4 nonsense"),
        (Format::Word, b"PK nonsense"),
        (Format::Plain, b"MZ\0\0"),
    ] {
        assert_eq!(
            extractor.extract(format, bytes, 100),
            Err(Failure::Damaged),
            "{format:?}"
        );
        assert!(extractor.extract(Format::Plain, b"still here", 100).is_ok());
    }
}

#[test]
fn a_document_that_never_ends_is_given_up() {
    let mut extractor = extractor("--hang", 1);
    let started = Instant::now();
    let answer = extractor.extract(Format::Plain, b"x", 100);
    assert_eq!(answer, Err(Failure::LimitReached));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn large_documents_and_missing_programs_are_reported() {
    let mut large = extractor("--extract-text", 20);
    let bytes = vec![b'a'; MAX_FILE as usize + 1];
    assert_eq!(
        large.extract(Format::Plain, &bytes, 100),
        Err(Failure::LimitReached)
    );
    let found = large.extract(Format::Plain, &bytes[1..], 100).unwrap();
    assert_eq!((found.text.len(), found.truncated), (100, true));
    let mut missing = Extractor::new("missing.exe".into(), "", Duration::from_secs(1));
    assert_eq!(
        missing.extract(Format::Plain, b"x", 100),
        Err(Failure::Unavailable)
    );
}

#[test]
fn the_process_cannot_write_files_start_programs_or_take_much_memory() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file.txt");
    let mut command = Command::new(env!("CARGO_BIN_EXE_extract-text"));
    command
        .arg("--probe")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    prepare_command(&mut command, false);
    let mut child = command.spawn().unwrap();
    let _limits = ProcessLimits::apply(&child, 32 * 1024 * 1024).unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, "{}", file.display()).unwrap();
    let output = child.wait_with_output().unwrap();
    let answer = String::from_utf8(output.stdout).unwrap();
    // Could write before, was restricted, and then nothing worked any more.
    assert_eq!(answer.trim(), "true true false false false");
    assert_eq!(std::fs::read_to_string(file).unwrap(), "before");
}

fn viewer() -> Viewer {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_extract-text"));
    Viewer::new(program, "--view-document", Duration::from_secs(20))
}

/// Width and height of a PNG file.
fn png_size(file: &[u8]) -> [u32; 2] {
    assert_eq!(&file[..8], b"\x89PNG\r\n\x1a\n");
    [16, 20].map(|at| {
        let bytes = &file[at..at + 4];
        bytes
            .iter()
            .fold(0, |sum, &byte| sum << 8 | u32::from(byte))
    })
}

#[test]
fn pdf_pages_are_drawn_as_pictures() {
    let mut viewer = viewer();
    let shown = viewer.open(Format::Pdf, &pdf("Quarterly budget")).unwrap();
    // US Letter: 8.5 by 11 inches.
    let letter = PageSize {
        width: 816.0,
        height: 1056.0,
    };
    let pages = vec![letter];
    assert_eq!(shown.layout, DocumentLayout::Pages { pages });
    let drawn = viewer.piece(0, 612).unwrap();
    assert_eq!(png_size(&drawn), [612, 792]);
    let blank = viewer
        .open(Format::Pdf, &pdf(""))
        .and_then(|_| viewer.piece(0, 612));
    assert_ne!(blank.unwrap(), drawn);
    assert_eq!(viewer.piece(1, 612), Err(Failure::Damaged));
}

#[test]
fn a_damaged_pdf_leaves_nothing_open() {
    let mut viewer = viewer();
    viewer.open(Format::Pdf, &pdf("x")).unwrap();
    let nonsense = viewer.open(Format::Pdf, b"%PDF-1.4 nonsense");
    assert_eq!(nonsense, Err(Failure::Damaged));
    let protected = viewer.open(Format::Pdf, b"%PDF-1.4 trailer<</Encrypt 9 0 R>>");
    assert_eq!(protected, Err(Failure::Encrypted));
    assert_eq!(viewer.piece(0, 100), Err(Failure::Damaged));
    assert!(viewer.open(Format::Pdf, &pdf("y")).is_ok());
    viewer.close();
    assert_eq!(viewer.piece(0, 100), Err(Failure::Unavailable));
}
