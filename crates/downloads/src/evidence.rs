//! Signs of where a file came from. All of them were written by others.

use std::{fs::File, io::Read, path::Path};

use nexus_platform_win::verbatim;
use nexus_search::{Source, is_host};
use nexus_shared_types::Confidence;
use url::Url;

/// The mark is a few lines. Anything longer is something else.
const MAX_MARK: u64 = 16 * 1024;

/// How the source of a file is known, from weak to strong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum How {
    Unknown,
    Name,
    Mark,
    Browser,
    User,
}

impl How {
    const ALL: [Self; 5] = [
        Self::Unknown,
        Self::Name,
        Self::Mark,
        Self::Browser,
        Self::User,
    ];

    pub fn code(self) -> i64 {
        self as i64
    }

    pub fn from_code(code: i64) -> Self {
        let found = Self::ALL.into_iter().find(|how| how.code() == code);
        found.unwrap_or(Self::Unknown)
    }

    pub fn confidence(self) -> Option<Confidence> {
        match self {
            Self::Unknown => None,
            Self::Name | Self::Mark => Some(Confidence::Inferred),
            Self::Browser => Some(Confidence::Confirmed),
            Self::User => Some(Confidence::Assigned),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    /// The name of an app, or a site.
    pub source: Option<String>,
    pub how: How,
}

/// The site in an address. Everything else in it is private and is dropped.
fn site(address: &str) -> Option<String> {
    let address = address.strip_prefix("blob:").unwrap_or(address);
    let url = Url::parse(address).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    clean_host(url.host_str()?)
}

/// A lowercase host name, or nothing for local addresses and nonsense.
pub fn clean_host(host: &str) -> Option<String> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    is_host(&host).then_some(host)
}

/// The source two hosts stand for. The page says more than the server the
/// file was stored on, which is often shared by many sites.
pub fn source_of(page: Option<&str>, file: Option<&str>) -> Option<String> {
    let known = |host: Option<&str>| host.and_then(Source::of_host).map(|s| s.label.to_owned());
    known(page).or_else(|| known(file)).or_else(|| {
        let host = page.or(file)?;
        Some(host.strip_prefix("www.").unwrap_or(host).to_owned())
    })
}

/// The addresses in the mark browsers and other programs leave with a file.
fn from_mark(text: &str) -> Option<String> {
    let value = |key: &str| {
        text.lines()
            .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
            .and_then(site)
    };
    source_of(value("ReferrerUrl").as_deref(), value("HostUrl").as_deref())
}

/// Names that apps give to files by themselves.
fn from_name(name: &str) -> Option<String> {
    const STARTS: &[(&str, &str)] = &[
        ("whatsapp ", "WhatsApp"),
        ("chatgpt image", "ChatGPT"),
        ("gemini_generated_image", "Gemini"),
    ];
    let name = name.to_lowercase();
    let known = STARTS.iter().find(|(start, _)| name.starts_with(start));
    known.map(|(_, label)| (*label).to_owned())
}

/// What the file itself tells. Does not read its content.
pub fn examine(path: &Path, name: &str) -> Evidence {
    let mut stream = verbatim(path).into_os_string();
    stream.push(":Zone.Identifier");
    let mut mark = Vec::new();
    let read = File::open(stream).and_then(|file| file.take(MAX_MARK).read_to_end(&mut mark));
    let marked = read
        .ok()
        .and_then(|_| from_mark(&String::from_utf8_lossy(&mark)));
    let (source, how) = match (marked, from_name(name)) {
        (Some(source), _) => (Some(source), How::Mark),
        (None, Some(source)) => (Some(source), How::Name),
        (None, None) => (None, How::Unknown),
    };
    Evidence { source, how }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_mark_of_the_web() {
        let mark = "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://chatgpt.com/c/secret?x=1\r\n\
                    HostUrl=https://files.oaiusercontent.com/file?token=abc\r\n";
        assert_eq!(from_mark(mark).as_deref(), Some("ChatGPT"));
        assert_eq!(
            from_mark("HostUrl=https://user:pw@www.example.com:8443/a?b#c").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            from_mark("HostUrl=blob:https://web.whatsapp.com/1-2").as_deref(),
            Some("WhatsApp")
        );
        for nothing in [
            "",
            "HostUrl=about:internet",
            "HostUrl=http://localhost:3000/x",
            "HostUrl=http://192.168.1.4/x",
            "HostUrl=file:///C:/x",
            "XHostUrl=https://example.com",
        ] {
            assert_eq!(from_mark(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn the_page_decides_unless_only_the_server_is_known() {
        let source = |page, file| source_of(page, file);
        let drive = Some("drive.usercontent.google.com");
        assert_eq!(
            source(Some("example.com"), drive).as_deref(),
            Some("Google Drive")
        );
        assert_eq!(
            source(Some("www.example.com"), Some("cdn.example.net")).as_deref(),
            Some("example.com")
        );
        assert_eq!(source(None, None), None);
    }

    #[test]
    fn names_are_the_weakest_sign() {
        assert_eq!(
            from_name("WhatsApp Image 2026-12-24.jpeg").as_deref(),
            Some("WhatsApp")
        );
        assert_eq!(from_name("my whatsapp backup.txt"), None);
    }

    #[test]
    fn examines_a_real_stream() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.pdf");
        std::fs::write(&path, "x").unwrap();
        assert_eq!(examine(&path, "a.pdf").how, How::Unknown);
        let mut stream = path.clone().into_os_string();
        stream.push(":Zone.Identifier");
        std::fs::write(stream, "HostUrl=https://claude.ai/x").unwrap();
        let found = examine(&path, "a.pdf");
        assert_eq!(
            (found.source.as_deref(), found.how),
            (Some("Claude"), How::Mark)
        );
    }
}
