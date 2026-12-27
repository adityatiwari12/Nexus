//! Shows documents as they look. Like reading their text, this happens in a
//! process of its own. It keeps one document open and draws its parts when
//! they are asked for.

use std::{
    io::{self, Read, Write},
    path::PathBuf,
    process::ChildStdout,
    time::Duration,
};

use nexus_platform_win::{Helper, NoAnswer, PdfPages, restrict_this_process, take_stdout};
use nexus_shared_types::{DocumentLayout, PageSize};
use serde::{Deserialize, Serialize};

use crate::{
    Failure, Format, MAX_FILE,
    process::{block, failure_code, failure_of, number},
    unreadable_pdf,
};

/// Drawing a large page takes more than reading its text.
const MEMORY: usize = 1024 * 1024 * 1024;
/// More than a page of the largest size takes, unless it is noise.
const MAX_ANSWER: u64 = 48 * 1024 * 1024;
const MAX_PAGES: u32 = 2_000;
/// Wider than Quick Look on any common screen.
const MAX_WIDTH: u32 = 2_560;
/// A long page is drawn smaller instead of taking all memory.
const MAX_PIXELS: f32 = 24_000_000.0;

const DONE: u8 = 0;
const OPEN: u8 = 0;
const PIECE: u8 = 1;

/// A document in Quick Look.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shown {
    pub layout: DocumentLayout,
    /// There is more than is shown.
    pub truncated: bool,
}

type Answer = Result<Vec<u8>, Failure>;

/// Keeps one document open in a process of its own.
pub struct Viewer {
    program: PathBuf,
    argument: &'static str,
    timeout: Duration,
    running: Option<Helper<Answer>>,
}

impl Viewer {
    /// `program` must call [`serve_views`] when it is started with `argument`.
    pub fn new(program: PathBuf, argument: &'static str, timeout: Duration) -> Self {
        Self {
            program,
            argument,
            timeout,
            running: None,
        }
    }

    /// Opens a document in place of the one before.
    pub fn open(&mut self, format: Format, bytes: &[u8]) -> Result<Shown, Failure> {
        if bytes.len() as u64 > MAX_FILE {
            return Err(Failure::LimitReached);
        }
        if self.running.is_none() {
            let started =
                Helper::start(&self.program, self.argument, false, MEMORY, receive_answer);
            self.running = Some(started.map_err(|_| Failure::Unavailable)?);
        }
        let answer = self.ask(|pipe| {
            pipe.write_all(&[OPEN, format.code()])?;
            pipe.write_all(&(bytes.len() as u32).to_le_bytes())?;
            pipe.write_all(bytes)?;
            pipe.flush()
        })?;
        // The other side parsed untrusted data, so its answer is checked.
        serde_json::from_slice(&answer).map_err(|_| Failure::Damaged)
    }

    /// A picture in the open document, about `width` pixels wide.
    pub fn piece(&mut self, index: u32, width: u32) -> Result<Vec<u8>, Failure> {
        self.ask(|pipe| {
            pipe.write_all(&[PIECE])?;
            pipe.write_all(&index.to_le_bytes())?;
            pipe.write_all(&width.to_le_bytes())?;
            pipe.flush()
        })
    }

    fn ask(
        &mut self,
        send: impl FnOnce(&mut std::process::ChildStdin) -> io::Result<()>,
    ) -> Answer {
        let mut running = self.running.take().ok_or(Failure::Unavailable)?;
        let answer = match running.ask(send, self.timeout) {
            Ok(answer) => answer,
            // It went over its memory limit, or crashed.
            Err(NoAnswer::Ended) => return Err(Failure::Damaged),
            Err(NoAnswer::TimedOut) => return Err(Failure::LimitReached),
        };
        self.running = Some(running);
        answer
    }

    /// Whether the document is still open.
    pub fn is_open(&self) -> bool {
        self.running.is_some()
    }

    /// Ends the process until it is needed again.
    pub fn close(&mut self) {
        self.running = None;
    }
}

fn receive_answer(pipe: &mut ChildStdout) -> io::Result<Answer> {
    let mut status = [0];
    pipe.read_exact(&mut status)?;
    let length = number(pipe)?;
    let bytes = block(pipe, length, MAX_ANSWER)?;
    Ok(if status[0] == DONE {
        Ok(bytes)
    } else {
        Err(failure_of(status[0]))
    })
}

/// What the process keeps between requests.
enum Open {
    Pdf(PdfPages),
}

fn open(format: Format, bytes: &[u8]) -> Result<(Open, Shown), Failure> {
    match format {
        Format::Pdf => {
            let pages = PdfPages::open(bytes).map_err(|_| unreadable_pdf(bytes))?;
            let count = pages.count();
            let sizes = (0..count.min(MAX_PAGES)).map(|index| {
                let (width, height) = pages.size(index).map_err(|_| Failure::Damaged)?;
                Ok(PageSize { width, height })
            });
            let layout = DocumentLayout::Pages {
                pages: sizes.collect::<Result<_, Failure>>()?,
            };
            let truncated = count > MAX_PAGES;
            Ok((Open::Pdf(pages), Shown { layout, truncated }))
        }
        _ => Err(Failure::Damaged),
    }
}

/// The width at which a page stays within the limits.
fn fitting_width(page: (f32, f32), width: u32) -> u32 {
    let width = width.clamp(1, MAX_WIDTH) as f32;
    let shape = (page.1 / page.0.max(1.0)).max(0.001);
    width.min((MAX_PIXELS / shape).sqrt()).max(1.0) as u32
}

fn piece(open: &Open, index: u32, width: u32) -> Answer {
    match open {
        Open::Pdf(pages) => {
            let size = pages.size(index).map_err(|_| Failure::Damaged)?;
            pages
                .draw(index, fitting_width(size, width))
                .map_err(|_| Failure::Damaged)
        }
    }
}

/// The other end: answers until the pipe closes. Gives up what it does not
/// need before it reads the first document.
pub fn serve_views() -> io::Result<()> {
    let mut output = take_stdout()?;
    restrict_this_process()?;
    let mut input = io::stdin().lock();
    let mut current: Option<Open> = None;
    loop {
        let mut code = [0];
        if input.read(&mut code)? == 0 {
            return Ok(());
        }
        let answer = if code[0] == OPEN {
            let mut format = [0];
            input.read_exact(&mut format)?;
            let length = number(&mut input)?;
            let bytes = block(&mut input, length, MAX_FILE)?;
            current = None;
            let opened = Format::from_code(format[0])
                .ok_or(Failure::Damaged)
                .and_then(|format| {
                    std::panic::catch_unwind(|| open(format, &bytes))
                        .unwrap_or(Err(Failure::Damaged))
                });
            opened.and_then(|(document, shown)| {
                current = Some(document);
                serde_json::to_vec(&shown).map_err(|_| Failure::Damaged)
            })
        } else {
            let index = number(&mut input)?;
            let width = number(&mut input)?;
            match &current {
                Some(document) => piece(document, index, width),
                None => Err(Failure::Damaged),
            }
        };
        let (status, bytes) = match answer {
            Ok(bytes) if bytes.len() as u64 <= MAX_ANSWER => (DONE, bytes),
            Ok(_) => (failure_code(Failure::LimitReached), Vec::new()),
            Err(failure) => (failure_code(failure), Vec::new()),
        };
        output.write_all(&[status])?;
        output.write_all(&(bytes.len() as u32).to_le_bytes())?;
        output.write_all(&bytes)?;
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_pages_are_drawn_smaller() {
        assert_eq!(fitting_width((600.0, 800.0), 1200), 1200);
        assert_eq!(fitting_width((600.0, 800.0), 90_000), MAX_WIDTH);
        assert!(fitting_width((100.0, 100_000.0), 1200) < 200);
        assert_eq!(fitting_width((0.0, f32::MAX), 0), 1);
    }
}
