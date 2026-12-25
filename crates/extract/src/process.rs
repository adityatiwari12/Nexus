use std::{
    io::{self, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::Duration,
};

use nexus_platform_win::{ProcessLimits, prepare_command, restrict_this_process, take_stdout};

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
    running: Option<Running>,
}

struct Running {
    child: Child,
    requests: ChildStdin,
    answers: Receiver<io::Result<Answer>>,
    /// Ends the process when dropped.
    _limits: ProcessLimits,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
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
        let running = match self.running.take() {
            Some(running) => running,
            None => self.start().map_err(|_| Failure::Unavailable)?,
        };
        let mut running = running;
        let sent = send_request(&mut running.requests, format, bytes, limit);
        let answer = match running.answers.recv_timeout(self.timeout) {
            Ok(Ok(answer)) if sent.is_ok() => answer,
            // It went over its memory limit, or crashed.
            Ok(_) | Err(RecvTimeoutError::Disconnected) => return Err(Failure::Damaged),
            Err(RecvTimeoutError::Timeout) => return Err(Failure::LimitReached),
        };
        self.running = Some(running);
        answer
    }

    /// Ends the process until it is needed again.
    pub fn rest(&mut self) {
        self.running = None;
    }

    fn start(&self) -> io::Result<Running> {
        let mut command = Command::new(&self.program);
        command
            .arg(self.argument)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        prepare_command(&mut command, self.background);
        let mut child = command.spawn()?;
        // It waits for a document, so nothing untrusted was read before this.
        let limits = match ProcessLimits::apply(&child, MEMORY) {
            Ok(limits) => limits,
            Err(error) => {
                let _ = child.kill();
                return Err(error);
            }
        };
        let (Some(requests), Some(mut output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let (sender, answers) = mpsc::channel();
        thread::Builder::new()
            .name("extract".into())
            .spawn(move || {
                loop {
                    let answer = receive_answer(&mut output);
                    let ended = answer.is_err();
                    if sender.send(answer).is_err() || ended {
                        return;
                    }
                }
            })?;
        Ok(Running {
            child,
            requests,
            answers,
            _limits: limits,
        })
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

fn number(pipe: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    pipe.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn block(pipe: &mut impl Read, length: u32, limit: u64) -> io::Result<Vec<u8>> {
    if u64::from(length) > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; length as usize];
    pipe.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// The other side parsed untrusted data, so its answer is checked as well.
fn receive_answer(pipe: &mut impl Read) -> io::Result<Answer> {
    let mut head = [0; 2];
    pipe.read_exact(&mut head)?;
    let length = number(pipe)?;
    let text = block(pipe, length, MAX_TEXT as u64)?;
    Ok(match head[0] {
        DONE => Ok(Extracted {
            text: String::from_utf8(text).map_err(|_| io::ErrorKind::InvalidData)?,
            truncated: head[1] != 0,
        }),
        ENCRYPTED => Err(Failure::Encrypted),
        LIMIT_REACHED => Err(Failure::LimitReached),
        _ => Err(Failure::Damaged),
    })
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
            Err(Failure::Encrypted) => (ENCRYPTED, false, String::new()),
            Err(Failure::LimitReached) => (LIMIT_REACHED, false, String::new()),
            Err(_) => (DAMAGED, false, String::new()),
        };
        output.write_all(&[status, truncated.into()])?;
        output.write_all(&(text.len() as u32).to_le_bytes())?;
        output.write_all(text.as_bytes())?;
        output.flush()?;
    }
}
