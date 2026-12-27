//! Reads the text of documents, and how they look. Files are untrusted, so formats with a
//! structure are only ever parsed in a separate process that cannot write to
//! the user's files, start programs or use much memory.

#![cfg(windows)]

mod format;
mod office;
mod plain;
mod process;
mod viewer;

pub use format::Format;
pub use process::{Extractor, serve};
pub use viewer::{Shown, Viewer, serve_views};

/// Documents beyond this size are not read.
pub const MAX_FILE: u64 = 50 * 1024 * 1024;
/// Text kept of one document, in bytes.
pub const MAX_TEXT: usize = 2 * 1024 * 1024;
/// Changes when documents should be read again by a better version.
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extracted {
    pub text: String,
    /// There is more text than was asked for.
    pub truncated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Protected with a password.
    Encrypted,
    /// Not what its name says, or damaged.
    Damaged,
    /// Took too long or too much memory.
    LimitReached,
    /// The separate process could not be started.
    Unavailable,
}

/// Collects text up to a limit, without blank runs.
struct Text {
    text: String,
    limit: usize,
    truncated: bool,
}

impl Text {
    fn new(limit: usize) -> Self {
        Self {
            text: String::new(),
            limit,
            truncated: false,
        }
    }

    /// Returns whether there is room for more.
    fn push(&mut self, part: &str) -> bool {
        if self.truncated {
            return false;
        }
        let room = self.limit - self.text.len();
        if part.len() <= room {
            self.text.push_str(part);
            return true;
        }
        self.text.push_str(&part[..part.floor_char_boundary(room)]);
        self.truncated = true;
        false
    }

    fn line(&mut self) -> bool {
        self.text.is_empty() || self.text.ends_with('\n') || self.push("\n")
    }

    fn finish(self) -> Extracted {
        Extracted {
            text: self.text,
            truncated: self.truncated,
        }
    }
}

fn extract(format: Format, bytes: &[u8], limit: usize) -> Result<Extracted, Failure> {
    let mut text = Text::new(limit);
    match format {
        Format::Plain => plain::read(bytes, &mut text)?,
        Format::Pdf => read_pdf(bytes, &mut text)?,
        Format::Word => office::read_word(bytes, &mut text)?,
        Format::Excel => office::read_excel(bytes, &mut text)?,
        Format::PowerPoint => office::read_powerpoint(bytes, &mut text)?,
    }
    Ok(text.finish())
}

/// Why a PDF could not be opened.
fn unreadable_pdf(bytes: &[u8]) -> Failure {
    if bytes.windows(8).any(|part| part == b"/Encrypt") {
        Failure::Encrypted
    } else {
        Failure::Damaged
    }
}

fn read_pdf(bytes: &[u8], text: &mut Text) -> Result<(), Failure> {
    let pages = pdf_extract::extract_text_from_mem_by_pages(bytes);
    let pages = pages.map_err(|_| unreadable_pdf(bytes))?;
    for page in pages {
        for line in page.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if !(text.push(line) && text.push("\n")) {
                return Ok(());
            }
        }
    }
    Ok(())
}
