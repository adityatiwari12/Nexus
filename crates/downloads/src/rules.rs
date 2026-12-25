//! What to do with a download. Pure decisions; nothing here touches files.

use nexus_filesystem::validate_name;
use nexus_search::Kind;
use nexus_shared_types::{DownloadRule, ErrorCode, FileType, NexusError, RuleMode};

use crate::evidence::How;

const MAX_RULES: usize = 100;
const MAX_DEPTH: usize = 5;
const MAX_FOLDER_LENGTH: usize = 200;
const MAX_EXTENSIONS: usize = 50;
pub const MAX_SOURCE_LENGTH: usize = 60;
const PLACEHOLDERS: [&str; 4] = ["{source}", "{type}", "{year}", "{month}"];

/// Everything about a file that rules look at.
pub struct Facts<'a> {
    /// Lowercase.
    pub name: &'a str,
    pub source: Option<&'a str>,
    pub how: How,
    /// A browser said that the download is finished.
    pub complete: bool,
    pub year: i16,
    pub month: i8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Nothing,
    /// Folders below the downloads folder, and why this is not moved at once
    /// although the rule says so.
    Propose(Vec<String>, Option<&'static str>),
    Move(Vec<String>),
}

fn refuse<T>(message: impl Into<String>) -> Result<T, NexusError> {
    Err(NexusError::new(ErrorCode::InvalidPath, message))
}

fn kind_of(file_type: FileType) -> Kind {
    match file_type {
        FileType::Pdf => Kind::Pdf,
        FileType::Document => Kind::Text,
        FileType::Spreadsheet => Kind::Spreadsheet,
        FileType::Presentation => Kind::Presentation,
        FileType::Image => Kind::Image,
        FileType::Video => Kind::Video,
        FileType::Audio => Kind::Audio,
        FileType::Archive => Kind::Archive,
        FileType::Application => Kind::Application,
    }
}

fn folder_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Pdf => "PDFs",
        Kind::Text => "Documents",
        Kind::Spreadsheet => "Spreadsheets",
        Kind::Presentation => "Presentations",
        Kind::Image => "Images",
        Kind::Video => "Videos",
        Kind::Audio => "Audio",
        Kind::Archive => "Archives",
        Kind::Application => "Applications",
        Kind::Folder | Kind::Other => "Other",
    }
}

fn parts(folder: &str) -> Vec<&str> {
    folder.split(['\\', '/']).map(str::trim).collect()
}

/// Checks a source the user typed, which may become the name of a folder.
pub fn check_source(source: &str) -> Result<String, NexusError> {
    let source = source.trim();
    if source.chars().count() > MAX_SOURCE_LENGTH {
        return refuse("This source is too long.");
    }
    validate_name(source)?;
    let mut known = nexus_search::SOURCES.iter().map(|known| known.label);
    let known = known.find(|label| label.eq_ignore_ascii_case(source));
    Ok(known.unwrap_or(source).to_owned())
}

/// Checks a rule the user made and tidies it up.
pub fn check(mut rule: DownloadRule) -> Result<DownloadRule, NexusError> {
    rule.source = rule
        .source
        .filter(|source| !source.trim().is_empty())
        .map(|source| check_source(&source))
        .transpose()?;
    if rule.extensions.len() > MAX_EXTENSIONS {
        return refuse("These are too many extensions.");
    }
    for extension in &mut rule.extensions {
        *extension = extension.trim().trim_start_matches('.').to_lowercase();
        if extension.is_empty() || !extension.chars().all(char::is_alphanumeric) {
            return refuse("Write extensions like this: pdf, docx");
        }
    }
    rule.types.dedup();
    if rule.mode == RuleMode::Leave {
        rule.folder.clear();
        return Ok(rule);
    }
    let folder = rule.folder.trim();
    if folder.len() > MAX_FOLDER_LENGTH {
        return refuse("This folder is too long.");
    }
    let parts = parts(folder);
    if parts.len() > MAX_DEPTH {
        return refuse("Use at most five folders inside each other.");
    }
    for part in &parts {
        let mut filled = (*part).to_owned();
        for placeholder in PLACEHOLDERS {
            filled = filled.replace(placeholder, "x");
        }
        if filled.contains(['{', '}']) {
            return refuse("In braces, only source, type, year and month have a meaning.");
        }
        validate_name(&filled)?;
    }
    rule.folder = parts.join("\\");
    Ok(rule)
}

/// Puts a checked rule in its place.
pub fn save(rules: &mut Vec<DownloadRule>, mut rule: DownloadRule) -> Result<(), NexusError> {
    if let Some(existing) = rules.iter_mut().find(|r| r.id == rule.id && r.id != 0) {
        *existing = rule;
        return Ok(());
    }
    if rules.len() >= MAX_RULES {
        return refuse("There are too many rules.");
    }
    rule.id = rules.iter().map(|rule| rule.id).max().unwrap_or(0) + 1;
    rules.push(rule);
    Ok(())
}

fn applies(rule: &DownloadRule, facts: &Facts<'_>) -> bool {
    if !rule.enabled {
        return false;
    }
    if let Some(wanted) = &rule.source
        && !facts
            .source
            .is_some_and(|source| source.eq_ignore_ascii_case(wanted))
    {
        return false;
    }
    if rule.confirmed_only && facts.how < How::Browser {
        return false;
    }
    let extension = facts.name.rsplit_once('.').map_or("", |(_, end)| end);
    let kind = Kind::of_file(facts.name);
    (rule.types.is_empty() && rule.extensions.is_empty())
        || rule.types.iter().any(|t| kind_of(*t) == kind)
        || rule.extensions.iter().any(|known| known == extension)
}

fn fill(folder: &str, facts: &Facts<'_>) -> Vec<String> {
    let source = facts.source.unwrap_or("Unknown source");
    let kind = folder_name(Kind::of_file(facts.name));
    parts(folder)
        .into_iter()
        .map(|part| {
            let name = part
                .replace("{type}", kind)
                .replace("{year}", &facts.year.to_string())
                .replace("{month}", &format!("{:02}", facts.month))
                // Last, so that nothing in it is taken for a placeholder.
                .replace("{source}", source);
            // Every source is a valid name, but its combination with other
            // text, or a rule file edited by hand, may not be.
            if validate_name(&name).is_ok() {
                name
            } else {
                "Other".to_owned()
            }
        })
        .collect()
}

/// The first rule that applies, and what it says.
pub fn decide<'a>(
    rules: &'a [DownloadRule],
    facts: &Facts<'_>,
) -> (Option<&'a DownloadRule>, Decision) {
    let Some(rule) = rules.iter().find(|rule| applies(rule, facts)) else {
        return (None, Decision::Nothing);
    };
    let decision = match rule.mode {
        RuleMode::Leave => Decision::Nothing,
        RuleMode::Review => Decision::Propose(fill(&rule.folder, facts), None),
        // A file that stopped growing may still be incomplete.
        RuleMode::Move if !facts.complete => Decision::Propose(
            fill(&rule.folder, facts),
            Some("No browser reported that this download is complete."),
        ),
        RuleMode::Move => Decision::Move(fill(&rule.folder, facts)),
    };
    (Some(rule), decision)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(source: Option<&str>, folder: &str, mode: RuleMode) -> DownloadRule {
        DownloadRule {
            id: 0,
            enabled: true,
            source: source.map(str::to_owned),
            confirmed_only: false,
            types: Vec::new(),
            extensions: Vec::new(),
            mode,
            folder: folder.to_owned(),
        }
    }

    fn facts<'a>(name: &'a str, source: Option<&'a str>, how: How) -> Facts<'a> {
        Facts {
            name,
            source,
            how,
            complete: how == How::Browser,
            year: 2026,
            month: 3,
        }
    }

    fn folder(folder: &str) -> Vec<String> {
        folder.split('/').map(str::to_owned).collect()
    }

    #[test]
    fn the_first_rule_that_applies_decides() {
        let mut leave = rule(None, "", RuleMode::Leave);
        leave.extensions = vec!["torrent".into()];
        let mut pdfs = rule(Some("ChatGPT"), "ChatGPT/PDFs", RuleMode::Move);
        pdfs.types = vec![FileType::Pdf];
        let rest = rule(None, "{source}/{type}/{year}-{month}", RuleMode::Review);
        let mut rules = Vec::new();
        for rule in [leave, pdfs, rest] {
            save(&mut rules, check(rule).unwrap()).unwrap();
        }
        let decide = |name, source, how| decide(&rules, &facts(name, source, how)).1;
        assert_eq!(decide("a.torrent", None, How::Unknown), Decision::Nothing);
        assert_eq!(
            decide("a.pdf", Some("ChatGPT"), How::Browser),
            Decision::Move(folder("ChatGPT/PDFs"))
        );
        assert!(matches!(
            decide("a.pdf", Some("ChatGPT"), How::Mark),
            Decision::Propose(_, Some(_))
        ));
        assert_eq!(
            decide("a.png", Some("example.com"), How::Mark),
            Decision::Propose(folder("example.com/Images/2026-03"), None)
        );
        assert_eq!(
            decide("a", None, How::Unknown),
            Decision::Propose(folder("Unknown source/Other/2026-03"), None)
        );
        rules[1].confirmed_only = true;
        let (found, _) = super::decide(&rules, &facts("a.pdf", Some("ChatGPT"), How::Mark));
        assert_eq!(found.unwrap().id, 3);
        rules[2].enabled = false;
        let (found, _) = super::decide(&rules, &facts("a.pdf", Some("ChatGPT"), How::Mark));
        assert_eq!(found, None);
    }

    #[test]
    fn destinations_cannot_leave_the_downloads_folder() {
        for bad in [
            "",
            "..",
            r"a\..\..\b",
            r"C:\Windows",
            r"\\server\share",
            "/etc",
            "a//b",
            "CON",
            "a.",
            "a:b",
            "{user}",
            "a/b/c/d/e/f",
        ] {
            let checked = check(rule(None, bad, RuleMode::Review));
            assert!(checked.is_err(), "{bad}: {checked:?}");
        }
        let good = check(rule(None, " Work / {source} files ", RuleMode::Review)).unwrap();
        assert_eq!(good.folder, r"Work\{source} files");
    }

    #[test]
    fn a_source_cannot_smuggle_in_folders() {
        for bad in [r"..\x", "a/b", "..", "nul", " "] {
            assert!(check_source(bad).is_err(), "{bad}");
        }
        assert_eq!(check_source(" chatgpt ").unwrap(), "ChatGPT");
        let rules = [rule(None, "{source}", RuleMode::Review)];
        let (_, decision) = decide(&rules, &facts("a", Some(r"..\..\x"), How::Mark));
        assert_eq!(decision, Decision::Propose(folder("Other"), None));
        let (_, decision) = decide(&rules, &facts("a", Some("{type}"), How::Mark));
        assert_eq!(decision, Decision::Propose(folder("{type}"), None));
    }
}
