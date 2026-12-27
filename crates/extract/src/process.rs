use std::{
    io::{self, Read, Write},
    path::PathBuf,
    process::ChildStdout,
    time::Duration,
};

use nexus_platform_win::{Helper, NoAnswer, restrict_this_process, take_stdout};

use crate::{Extracted, Failure, Format, MAX_FILE, MAX_TEXT, extract};

/// Enough for a document of the largest size and what parsing it takes.
const MEMORY: usize = 768 * 1024 * 1024;

const DONE: u8 = 0;
const ENCRYPTED: u8 = 1;
const DAMAGED: u8 = 2;
const LIMIT_REACHED: u8 = 3;

type Answer = Result<Extracted, Failure>;

/// Reads documents in a process of its own, which is started when needed and
/// replaced when a document breaks it.
pub struct Extractor {
    program: PathBuf,
    argument: &'static str,
    timeout: Duration,
    background: bool,
    running: Option<Helper<Answer>>,
}

impl Extractor {
    /// `program` must call [`serve`] when it is started with `argument`.
    pub fn new(program: PathBuf, argument: &'static str, timeout: Duration) -> Self {
        Self {
            program,
            argument,
            timeout,
            background: false,
            running: None,
        }
    }

    /// Lets everything else on the computer go first.
    pub fn in_background(mut self) -> Self {
        self.background = true;
        self
    }

    /// Returns at most `limit` bytes of text.
    pub fn extract(&mut self, format: Format, bytes: &[u8], limit: usize) -> Answer {
        if bytes.len() as u64 > MAX_FILE {
            return Err(Failure::LimitReached);
        }
        let mut running = match self.running.take() {
            Some(running) => running,
            None => Helper::start(
                &self.program,
                self.argument,
                self.background,
                MEMORY,
                receive_answer,
            )
            .map_err(|_| Failure::Unavailable)?,
        };
        let send = |pipe: &mut _| send_request(pipe, format, bytes, limit);
        let answer = match running.ask(send, self.timeout) {
            Ok(answer) => answer,
            // It went over its memory limit, or crashed.
            Err(NoAnswer::Ended) => return Err(Failure::Damaged),
            Err(NoAnswer::TimedOut) => return Err(Failure::LimitReached),
        };
        self.running = Some(running);
        answer
    }

    /// Ends the process until it is needed again.
    pub fn rest(&mut self) {
        self.running = None;
    }
}

fn send_request(
    pipe: &mut impl Write,
    format: Format,
    bytes: &[u8],
    limit: usize,
) -> io::Result<()> {
    let limit = limit.min(MAX_TEXT) as u32;
    pipe.write_all(&[format.code()])?;
    pipe.write_all(&limit.to_le_bytes())?;
    pipe.write_all(&(bytes.len() as u32).to_le_bytes())?;
    pipe.write_all(bytes)?;
    pipe.flush()
}

pub fn number(pipe: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    pipe.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

pub fn block(pipe: &mut impl Read, length: u32, limit: u64) -> io::Result<Vec<u8>> {
    if u64::from(length) > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; length as usize];
    pipe.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// The other side parsed untrusted data, so its answer is checked as well.
fn receive_answer(pipe: &mut ChildStdout) -> io::Result<Answer> {
    let mut head = [0; 2];
    pipe.read_exact(&mut head)?;
    let length = number(pipe)?;
    let text = block(pipe, length, MAX_TEXT as u64)?;
    Ok(match head[0] {
        DONE => Ok(Extracted {
            text: String::from_utf8(text).map_err(|_| io::ErrorKind::InvalidData)?,
            truncated: head[1] != 0,
        }),
        code => Err(failure_of(code)),
    })
}

pub fn failure_of(code: u8) -> Failure {
    match code {
        ENCRYPTED => Failure::Encrypted,
        LIMIT_REACHED => Failure::LimitReached,
        _ => Failure::Damaged,
    }
}

pub fn failure_code(failure: Failure) -> u8 {
    match failure {
        Failure::Encrypted => ENCRYPTED,
        Failure::LimitReached => LIMIT_REACHED,
        Failure::Damaged | Failure::Unavailable => DAMAGED,
    }
}

/// The other end: answers until the pipe closes. Gives up what it does not
/// need before it reads the first document.
pub fn serve() -> io::Result<()> {
    // Libraries print to the standard output, which must only carry answers.
    let mut output = take_stdout()?;
    restrict_this_process()?;
    let mut input = io::stdin().lock();
    loop {
        let mut code = [0];
        if input.read(&mut code)? == 0 {
            return Ok(());
        }
        let limit = number(&mut input)? as usize;
        let length = number(&mut input)?;
        let bytes = block(&mut input, length, MAX_FILE)?;
        let answer = match Format::from_code(code[0]) {
            Some(format) => {
                // A panic says nothing about the next document.
                std::panic::catch_unwind(|| extract(format, &bytes, limit.min(MAX_TEXT)))
                    .unwrap_or(Err(Failure::Damaged))
            }
            None => Err(Failure::Damaged),
        };
        let (status, truncated, text) = match answer {
            Ok(done) => (DONE, done.truncated, done.text),
            Err(failure) => (failure_code(failure), false, String::new()),
        };
        output.write_all(&[status, truncated.into()])?;
        output.write_all(&(text.len() as u32).to_le_bytes())?;
        output.write_all(text.as_bytes())?;
        output.flush()?;
    }
}
