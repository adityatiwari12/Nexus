//! The side that browsers talk to. A browser starts Nexus with the address of
//! its extension and exchanges messages over standard input and output. This
//! process only checks messages and leaves them for the application, which may
//! not be running.

use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process,
};

use serde::{Deserialize, Serialize};

use crate::evidence::clean_host;

/// Follows from the key in the manifest of the extension.
pub const EXTENSION: &str = "aafbbncnbcnnbbkkiookgjmggfljkpnn";
const VERSION: u32 = 1;
const MAX_MESSAGE: u32 = 64 * 1024;
/// More than anyone downloads while Nexus is closed.
const MAX_WAITING: usize = 1000;
/// The longest path Windows supports.
const MAX_PATH_UNITS: usize = 32_767;

/// A download that a browser says is complete.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Report {
    pub version: u32,
    pub path: String,
    /// The site the download was started from.
    pub page: Option<String>,
    /// The site that sent the file.
    pub host: Option<String>,
    pub size: Option<u64>,
    pub finished_ms: i64,
}

impl Report {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut report: Self = serde_json::from_slice(bytes).ok()?;
        if report.version != VERSION
            || report.path.is_empty()
            || report.path.encode_utf16().count() > MAX_PATH_UNITS
        {
            return None;
        }
        report.page = report.page.and_then(|host| clean_host(&host));
        report.host = report.host.and_then(|host| clean_host(&host));
        Some(report)
    }
}

pub fn inbox(data: &Path) -> PathBuf {
    data.join("downloads").join("inbox")
}

fn waiting(inbox: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(inbox)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Appears in the inbox in one step, so that nobody reads half of it.
fn deliver(inbox: &Path, report: &Report, number: u32) -> io::Result<()> {
    if waiting(inbox)?.len() >= MAX_WAITING {
        return Err(io::ErrorKind::QuotaExceeded.into());
    }
    let name = format!("{}-{}-{number}", report.finished_ms, process::id());
    let partial = inbox.join(&name);
    fs::write(&partial, serde_json::to_vec(report)?)?;
    fs::rename(&partial, partial.with_extension("json"))
}

/// Takes all reports out of the inbox, oldest first.
pub fn collect(inbox: &Path) -> Vec<Report> {
    let read = |path: PathBuf| {
        let mut bytes = Vec::new();
        let file = fs::File::open(&path).ok()?;
        file.take(MAX_MESSAGE.into()).read_to_end(&mut bytes).ok()?;
        let _ = fs::remove_file(&path);
        Report::parse(&bytes)
    };
    let files = waiting(inbox).unwrap_or_default();
    files.into_iter().filter_map(read).collect()
}

/// Whether the first argument of this process says a browser started it.
pub fn is_browser(argument: &str) -> bool {
    argument.starts_with("chrome-extension://")
}

/// Answers messages until the browser closes the connection.
pub fn serve(
    data: &Path,
    origin: &str,
    mut input: impl Read,
    mut output: impl Write,
) -> io::Result<()> {
    if origin != format!("chrome-extension://{EXTENSION}/") {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let inbox = inbox(data);
    for number in 0.. {
        let mut length = [0; 4];
        match input.read_exact(&mut length) {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            other => other?,
        }
        let length = u32::from_le_bytes(length);
        if length > MAX_MESSAGE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = vec![0; length as usize];
        input.read_exact(&mut bytes)?;
        let done = Report::parse(&bytes).is_some_and(|report| {
            // There is no inbox unless the user turned this on.
            deliver(&inbox, &report, number).is_ok()
        });
        let answer = serde_json::to_vec(&serde_json::json!({ "ok": done }))?;
        output.write_all(&(answer.len() as u32).to_le_bytes())?;
        output.write_all(&answer)?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"version":1,"path":"C:\\a.pdf","page":"ChatGPT.com","host":"evil/../x","size":3,"finishedMs":5}"#;

    fn framed(messages: &[&str]) -> Vec<u8> {
        let frame = |text: &&str| {
            let mut bytes = (text.len() as u32).to_le_bytes().to_vec();
            bytes.extend(text.as_bytes());
            bytes
        };
        messages.iter().flat_map(frame).collect()
    }

    fn origin() -> String {
        format!("chrome-extension://{EXTENSION}/")
    }

    #[test]
    fn delivers_checked_reports() {
        let data = tempfile::tempdir().unwrap();
        let run = |messages: &[&str]| {
            let mut output = Vec::new();
            serve(data.path(), &origin(), &*framed(messages), &mut output).unwrap();
            String::from_utf8_lossy(&output).into_owned()
        };
        // Not turned on.
        assert!(run(&[GOOD]).contains("false"));
        let inbox = inbox(data.path());
        assert!(!inbox.exists());
        fs::create_dir_all(&inbox).unwrap();
        let bad = [
            "{}",
            "[]",
            r#"{"version":2,"path":"C:\\a","page":null,"host":null,"size":null,"finishedMs":5}"#,
            r#"{"version":1,"path":"C:\\a","page":null,"host":null,"size":null,"finishedMs":5,"run":1}"#,
        ];
        assert_eq!(run(&bad).matches("false").count(), 4);
        assert!(run(&[GOOD, GOOD]).contains("true"));
        let reports = collect(&inbox);
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].page.as_deref(), Some("chatgpt.com"));
        assert_eq!(reports[0].host, None);
        assert!(collect(&inbox).is_empty());
    }

    #[test]
    fn refuses_other_extensions_and_oversized_messages() {
        let data = tempfile::tempdir().unwrap();
        let other = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/";
        assert!(serve(data.path(), other, io::empty(), io::sink()).is_err());
        let huge: &[u8] = &u32::MAX.to_le_bytes();
        assert!(serve(data.path(), &origin(), huge, io::sink()).is_err());
        let cut: &[u8] = &[9, 0, 0, 0, b'{'];
        assert!(serve(data.path(), &origin(), cut, io::sink()).is_err());
    }
}
