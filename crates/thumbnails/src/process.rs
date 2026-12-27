//! The process that reads files, and how Nexus talks to it.

use std::{
    ffi::OsString,
    io::{self, Read, Write},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    process::{ChildStdin, ChildStdout},
    time::Duration,
};

use nexus_platform_win::{
    Apartment, Helper, lower_thread_priority, make_thumbnail, media_duration_ms,
    restrict_this_process, take_stdout,
};

use crate::cache::Part;

/// Enough to read an image of 100 megapixels.
const MEMORY: usize = 1024 * 1024 * 1024;
/// Far more than a thumbnail of the largest size takes.
const MAX_ANSWER: u32 = 8 * 1024 * 1024;
/// The longest path Windows accepts, in UTF-16 units.
const MAX_PATH: u32 = 32_768;

/// Nothing if the file has no thumbnail.
type Made = Option<Vec<u8>>;

/// Makes thumbnails in a process that is started when needed and replaced
/// when a file breaks it.
pub struct Maker {
    program: PathBuf,
    argument: &'static str,
    timeout: Duration,
    running: Option<Helper<Made>>,
}

impl Maker {
    /// `program` must call [`serve`] when it is started with `argument`.
    pub fn new(program: PathBuf, argument: &'static str, timeout: Duration) -> Self {
        Self {
            program,
            argument,
            timeout,
            running: None,
        }
    }

    /// A large picture of an image or a video, as a JPEG or PNG file.
    /// `size` is its longest side in pixels.
    pub fn picture(&mut self, path: &Path, size: u32) -> Option<Vec<u8>> {
        self.make(path, Part::Image(size.max(1)))
    }

    pub(crate) fn make(&mut self, path: &Path, part: Part) -> Made {
        let mut running = match self.running.take() {
            Some(running) => running,
            None => {
                Helper::start(&self.program, self.argument, false, MEMORY, receive_answer).ok()?
            }
        };
        let answer = running
            .ask(|pipe| send_request(pipe, path, part), self.timeout)
            .ok()?;
        self.running = Some(running);
        answer
    }

    /// Ends the process until it is needed again.
    pub fn rest(&mut self) {
        self.running = None;
    }
}

fn send_request(pipe: &mut ChildStdin, path: &Path, part: Part) -> io::Result<()> {
    let path: Vec<u8> = path
        .as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect();
    let size = match part {
        Part::Image(size) => size,
        Part::Duration => 0,
    };
    let mut request = size.to_le_bytes().to_vec();
    request.extend((path.len() as u32 / 2).to_le_bytes());
    request.extend(path);
    pipe.write_all(&request)?;
    pipe.flush()
}

fn number(pipe: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    pipe.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn block(pipe: &mut impl Read, length: u32) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; length as usize];
    pipe.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// The other side read untrusted files, so its answer is checked as well.
fn receive_answer(pipe: &mut ChildStdout) -> io::Result<Made> {
    let length = number(pipe)?;
    if length > MAX_ANSWER {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let bytes = block(pipe, length)?;
    Ok((!bytes.is_empty()).then_some(bytes))
}

/// The other end: answers until the pipe closes. Gives up what it does not
/// need before it opens the first file.
pub fn serve() -> io::Result<()> {
    // Code of other programs may print, and only answers belong here.
    let mut output = take_stdout()?;
    restrict_this_process()?;
    lower_thread_priority();
    let apartment = Apartment::enter();
    let mut input = io::stdin().lock();
    loop {
        let mut size = [0; 4];
        if input.read(&mut size[..1])? == 0 {
            return Ok(());
        }
        input.read_exact(&mut size[1..])?;
        let length = number(&mut input)?;
        if length > MAX_PATH {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let units: Vec<u16> = block(&mut input, length * 2)?
            .as_chunks()
            .0
            .iter()
            .map(|&unit| u16::from_le_bytes(unit))
            .collect();
        let path = PathBuf::from(OsString::from_wide(&units));
        let made = match u32::from_le_bytes(size) {
            0 => media_duration_ms(&apartment, &path).map(|ms| ms.to_le_bytes().to_vec()),
            size => make_thumbnail(&apartment, &path, size),
        };
        let bytes = made.unwrap_or_default();
        output.write_all(&(bytes.len() as u32).to_le_bytes())?;
        output.write_all(&bytes)?;
        output.flush()?;
    }
}
