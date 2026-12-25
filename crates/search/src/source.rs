/// An app or site files are known to come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub label: &'static str,
    /// Lowercase text in the name of the file, or of a folder it is in.
    pub hint: &'static str,
    /// These hosts and everything below them.
    hosts: &'static [&'static str],
    /// The word alone means the source, even without "from".
    distinct: bool,
}

const fn source(label: &'static str, hint: &'static str, hosts: &'static [&'static str]) -> Source {
    Source {
        label,
        hint,
        hosts,
        distinct: false,
    }
}

const fn distinct(source: Source) -> Source {
    Source {
        distinct: true,
        ..source
    }
}

pub const SOURCES: &[Source] = &[
    source("Canva", "canva", &["canva.com"]),
    distinct(source(
        "ChatGPT",
        "chatgpt",
        &["chatgpt.com", "chat.openai.com", "oaiusercontent.com"],
    )),
    source("Claude", "claude", &["claude.ai", "claudeusercontent.com"]),
    source(
        "Discord",
        "discord",
        &["discord.com", "discordapp.com", "discordapp.net"],
    ),
    source(
        "Dropbox",
        "dropbox",
        &["dropbox.com", "dropboxusercontent.com"],
    ),
    source("Figma", "figma", &["figma.com"]),
    source("Gemini", "gemini", &["gemini.google.com"]),
    source("GitHub", "github", &["github.com", "githubusercontent.com"]),
    source(
        "Gmail",
        "gmail",
        &["mail.google.com", "mail-attachment.googleusercontent.com"],
    ),
    source(
        "Google Drive",
        "google drive",
        &[
            "drive.google.com",
            "drive.usercontent.google.com",
            "docs.google.com",
        ],
    ),
    source(
        "Outlook",
        "outlook",
        &[
            "outlook.live.com",
            "outlook.office.com",
            "outlook.office365.com",
            "attachments.office.net",
        ],
    ),
    source("Slack", "slack", &["slack.com", "slack-files.com"]),
    source("Teams", "teams", &["teams.microsoft.com", "teams.live.com"]),
    distinct(source(
        "Telegram",
        "telegram",
        &["telegram.org", "telegram.me", "t.me"],
    )),
    distinct(source(
        "WhatsApp",
        "whatsapp",
        &["whatsapp.com", "whatsapp.net"],
    )),
];

impl Source {
    /// `host` must be lowercase. Looks at whole labels, so that
    /// `chatgpt.com.example.net` is not ChatGPT.
    pub fn of_host(host: &str) -> Option<&'static Self> {
        SOURCES.iter().find(|source| {
            source.hosts.iter().any(|known| {
                host.strip_suffix(known)
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
            })
        })
    }

    pub(crate) fn named(word: &str, explicit: bool) -> Option<&'static Self> {
        SOURCES
            .iter()
            .find(|source| source.hint == word && (explicit || source.distinct))
    }
}

/// Whether text is a host name such as `example.com`, and not a number, date
/// or file name with a space.
pub fn is_host(text: &str) -> bool {
    let labels: Vec<&str> = text.split('.').collect();
    let valid = |label: &&str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    text.len() <= 253
        && labels.len() > 1
        && labels.iter().all(valid)
        && labels
            .last()
            .is_some_and(|last| last.len() > 1 && last.chars().any(|c| c.is_ascii_alphabetic()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_compared_by_whole_labels() {
        let label = |host| Source::of_host(host).map(|source| source.label);
        assert_eq!(label("chatgpt.com"), Some("ChatGPT"));
        assert_eq!(label("files.oaiusercontent.com"), Some("ChatGPT"));
        assert_eq!(label("mail.google.com"), Some("Gmail"));
        assert_eq!(label("google.com"), None);
        assert_eq!(label("notchatgpt.com"), None);
        assert_eq!(label("chatgpt.com.example.net"), None);
        assert_eq!(label(""), None);
    }

    #[test]
    fn recognizes_host_names() {
        for host in ["example.com", "a-b.example.co.uk", "xn--bcher-kva.de"] {
            assert!(is_host(host), "{host}");
        }
        for text in [
            "example", "24.12", "a..b", "-a.com", "a b.com", "1.5", ".com", "a/b.com",
        ] {
            assert!(!is_host(text), "{text}");
        }
    }
}
