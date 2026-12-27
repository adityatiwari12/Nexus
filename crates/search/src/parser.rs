use jiff::{civil::Date, tz::TimeZone};
use nexus_shared_types::{Chip, ChipChoice, ChipKind};

use crate::{
    Range, Source,
    date::{self, Field},
    is_host, kind, size,
};

/// Longer than any useful search; keeps matching cheap.
pub const MAX_QUERY_LENGTH: usize = 512;

/// A folder the user can name, as in "in Downloads".
#[derive(Clone, Debug)]
pub struct Place {
    pub name: String,
    pub path: String,
}

/// Everything outside the text that its meaning depends on.
#[derive(Clone, Debug)]
pub struct Context<'a> {
    pub today: Date,
    pub zone: TimeZone,
    pub places: &'a [Place],
}

/// Where files should come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct From {
    /// A [`Source`] label, or a host name.
    pub label: String,
    /// Lowercase text in the name of the file, or of a folder it is in.
    pub hint: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Lowercase text the name must contain.
    pub terms: Vec<String>,
    /// Lowercase text the name must not contain.
    pub excluded: Vec<String>,
    /// `Kind::bit`s, or zero. A file must have one of these kinds or
    /// `extensions`, if there are any.
    pub kinds: u16,
    /// Lowercase, without the dot.
    pub extensions: Vec<String>,
    pub files_only: bool,
    pub modified: Range<i64>,
    pub created: Range<i64>,
    pub size: Range<u64>,
    pub sources: Vec<From>,
    /// The folder to stay in, from a phrase such as "in Downloads".
    pub place: Option<String>,
    /// Lists files that belong to programs like all others.
    pub tool_files: bool,
}

impl Query {
    /// There is nothing to look for.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug)]
pub struct Token {
    /// Lowercase, without quotes or a trailing comma.
    text: String,
    start: usize,
    end: usize,
    quoted: bool,
}

impl Token {
    /// The word, unless quotes say it is to be taken literally.
    pub fn word(&self) -> Option<&str> {
        (!self.quoted).then_some(self.text.as_str())
    }
}

fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        let Some(first) = rest.chars().next() else {
            return tokens;
        };
        let start = text.len() - rest.len();
        // An unfinished quotation runs to the end of the text.
        let (length, content, quoted) = if first == '"' {
            let inner = &rest[1..];
            match inner.find('"') {
                Some(end) => (end + 2, &inner[..end], true),
                None => (rest.len(), inner, true),
            }
        } else {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '"')
                .unwrap_or(rest.len());
            let word = &rest[..end];
            let trimmed = word.trim_end_matches([',', ';', '?']);
            (end, if trimmed.is_empty() { word } else { trimmed }, false)
        };
        tokens.push(Token {
            text: content.trim().to_lowercase(),
            start,
            end: start + length,
            quoted,
        });
        rest = &rest[length..];
    }
}

/// Words that connect filters and rarely matter in a name.
fn is_connector(word: &str) -> bool {
    matches!(
        word,
        "a" | "an"
            | "and"
            | "at"
            | "by"
            | "containing"
            | "for"
            | "from"
            | "in"
            | "my"
            | "named"
            | "of"
            | "on"
            | "the"
            | "to"
            | "with"
    )
}

struct Parser<'a> {
    text: &'a str,
    context: &'a Context<'a>,
    query: Query,
    chips: Vec<Chip>,
}

impl Parser<'_> {
    fn chip(&mut self, kind: ChipKind, label: String, words: &[Token]) -> &mut Chip {
        let (start, end) = words
            .first()
            .zip(words.last())
            .map_or((0, 0), |(a, b)| (a.start, b.end));
        let units =
            |end: usize| u32::try_from(self.text[..end].encode_utf16().count()).unwrap_or(u32::MAX);
        let original = self.text[start..end].replace('"', "");
        self.chips.push(Chip {
            kind,
            label,
            start: units(start),
            end: units(end),
            note: None,
            choices: vec![ChipChoice {
                label: format!("Names containing “{original}”"),
                text: format!("\"{original}\""),
            }],
        });
        let last = self.chips.len() - 1;
        &mut self.chips[last]
    }

    fn instant(&self, day: Date) -> Option<i64> {
        // The first moment of the day, also where clocks change at midnight.
        let start = day.to_zoned_datetime(self.context.zone.clone()).ok()?;
        Some(start.timestamp().as_millisecond())
    }

    fn date(&mut self, tokens: &[Token]) -> Option<usize> {
        let (used, filter) = date::parse(tokens, self.context.today)?;
        let range = Range {
            start: filter.days.start.and_then(|day| self.instant(day)),
            end: filter.days.end.and_then(|day| self.instant(day)),
        };
        let created = filter.field == Field::Created;
        if created {
            self.query.created.narrow(range);
        } else {
            self.query.modified.narrow(range);
        }
        let name = if created { "Created" } else { "Modified" };
        let other_field = if created {
            Field::Modified
        } else {
            Field::Created
        };
        let chip = self.chip(
            ChipKind::Date,
            format!("{name} {}", date::label(filter.days)),
            &tokens[..used],
        );
        if filter.field == Field::Downloaded {
            chip.note = Some(
                "Nexus does not know when files were downloaded yet, so this uses the date they \
                 were modified."
                    .to_owned(),
            );
        }
        let mut choices: Vec<ChipChoice> = filter
            .other
            .iter()
            .map(|days| ChipChoice {
                label: format!("{name} {}", date::label(*days)),
                text: date::exact_text(filter.field, *days),
            })
            .collect();
        choices.push(ChipChoice {
            label: format!(
                "{} {}",
                if created { "Modified" } else { "Created" },
                date::label(filter.days)
            ),
            text: date::exact_text(other_field, filter.days),
        });
        choices.append(&mut chip.choices);
        chip.choices = choices;
        Some(used)
    }

    fn size(&mut self, tokens: &[Token]) -> Option<usize> {
        let (used, range, label) = size::parse(tokens)?;
        self.query.size.narrow(range);
        self.chip(ChipKind::Size, label, &tokens[..used]);
        Some(used)
    }

    fn kind(&mut self, tokens: &[Token]) -> Option<usize> {
        let first = tokens[0].word()?;
        let followed = tokens
            .get(1)
            .and_then(Token::word)
            .is_some_and(|next| matches!(next, "file" | "files" | "document" | "documents"));
        if first == "my" && tokens.get(1).and_then(Token::word) == Some("files") {
            self.query.kinds |= kind::MY_FILES.kinds;
            let chip = self.chip(
                ChipKind::Type,
                kind::MY_FILES.label.to_owned(),
                &tokens[..2],
            );
            chip.note = Some(
                "Documents, pictures, videos, music, archives and installers. Not what programs \
                 write for themselves, such as logs, settings and code."
                    .to_owned(),
            );
            return Some(2);
        }
        let used = 1 + usize::from(followed);
        if let Some(found) = kind::type_word(first, followed) {
            self.query.kinds |= found.kinds;
            self.query
                .extensions
                .extend(found.extensions.iter().map(|&e| e.to_owned()));
            self.query.terms.extend(found.term.map(str::to_owned));
            self.chip(ChipKind::Type, found.label.to_owned(), &tokens[..used]);
            return Some(used);
        }
        let extension = first
            .strip_prefix("*.")
            .or_else(|| first.strip_prefix('.'))
            .or_else(|| first.strip_prefix("ext:"))?;
        if extension.is_empty() || !extension.chars().all(|c| c.is_alphanumeric() || c == '.') {
            return None;
        }
        self.query.extensions.push(extension.to_owned());
        self.chip(ChipKind::Type, format!(".{extension}"), &tokens[..used]);
        Some(used)
    }

    fn place(&mut self, tokens: &[Token]) -> Option<usize> {
        if !matches!(tokens[0].word()?, "in" | "inside" | "under" | "from") {
            return None;
        }
        let found = self.context.places.iter().find_map(|place| {
            let name = place.name.to_lowercase();
            let mut used = 1;
            for word in name.split_whitespace() {
                if tokens.get(used)?.text != word {
                    return None;
                }
                used += 1;
            }
            (used > 1).then_some((used, place))
        });
        let (used, place) = found?;
        if self.query.place.is_some() {
            return None;
        }
        self.query.place = Some(place.path.clone());
        let label = format!("In {}", place.name);
        self.chip(ChipKind::Place, label, &tokens[..used]).note = Some(place.path.clone());
        Some(used)
    }

    fn source(&mut self, tokens: &[Token]) -> Option<usize> {
        let skip = usize::from(tokens[0].word() == Some("from"));
        let explicit = skip == 1;
        let word = tokens.get(skip)?.word()?;
        let pair = tokens
            .get(skip + 1)
            .and_then(Token::word)
            .map(|next| format!("{word} {next}"));
        let named = |word: &str| Source::named(word, explicit);
        let (label, hint, used) = if let Some(source) = pair.as_deref().and_then(named) {
            (source.label, source.hint, skip + 2)
        } else if let Some(source) = named(word) {
            (source.label, source.hint, skip + 1)
        } else if explicit && is_host(word) {
            let word = word.strip_prefix("www.").unwrap_or(word);
            (word, word, skip + 1)
        } else {
            return None;
        };
        self.query.sources.push(From {
            label: label.to_owned(),
            hint: hint.to_owned(),
        });
        self.chip(ChipKind::Source, format!("From {label}"), &tokens[..used])
            .note = Some(format!(
            "Files whose name or folder has “{hint}”, and downloads Nexus knows are from {label}."
        ));
        Some(used)
    }

    fn tool_files(&mut self, tokens: &[Token]) -> Option<usize> {
        let words = ["including", "tool", "files"];
        let said = tokens.len() >= words.len()
            && tokens
                .iter()
                .zip(words)
                .all(|(token, word)| token.word() == Some(word));
        if !said {
            return None;
        }
        self.query.tool_files = true;
        let label = "Including tool files".to_owned();
        self.chip(ChipKind::Tools, label, &tokens[..words.len()]);
        Some(words.len())
    }

    fn exclusion(&mut self, tokens: &[Token]) -> Option<usize> {
        let text = tokens[0].word()?.strip_prefix('-')?;
        // "-" before a quotation applies to the quoted text.
        let (used, text) = match (text, tokens.get(1)) {
            ("", Some(next)) if next.quoted && next.start == tokens[0].end => (2, &*next.text),
            _ => (1, text),
        };
        if !text.chars().next()?.is_alphanumeric() {
            return None;
        }
        self.query.excluded.push(text.to_owned());
        let label = format!("Without “{text}”");
        self.chip(ChipKind::Exclude, label, &tokens[..used]);
        Some(used)
    }
}

/// Turns text into filters and terms. Every word either becomes a filter that
/// is shown as a chip, or stays text that names must contain.
pub fn parse(text: &str, context: &Context) -> (Query, Vec<Chip>) {
    let tokens = tokenize(text);
    let mut parser = Parser {
        text,
        context,
        query: Query::default(),
        chips: Vec::new(),
    };
    let mut plain: Vec<usize> = Vec::new();
    let mut next = 0;
    while next < tokens.len() {
        let rest = &tokens[next..];
        let used = parser
            .exclusion(rest)
            .or_else(|| parser.tool_files(rest))
            .or_else(|| parser.size(rest))
            .or_else(|| {
                let impossible = plain.last().is_some_and(|&last| {
                    last + 1 == next && date::is_impossible_day(&tokens[last], &rest[0])
                });
                (!impossible).then(|| parser.date(rest)).flatten()
            })
            .or_else(|| parser.place(rest))
            .or_else(|| parser.source(rest))
            .or_else(|| parser.kind(rest));
        match used {
            Some(used) => next += used,
            None => {
                if !rest[0].text.is_empty() {
                    plain.push(next);
                }
                next += 1;
            }
        }
    }

    let connector = |i: usize| tokens[i].word().is_some_and(is_connector);
    let any_file = |i: usize| matches!(tokens[i].word(), Some("file" | "files"));
    // Without anything else to go by, such words are what the user wants.
    let filtered = !parser.query.is_empty();
    let meaningful = filtered || plain.iter().any(|&i| !connector(i));
    for i in plain {
        let token = &tokens[i..=i];
        if meaningful && connector(i) {
            let label = format!("Ignored: {}", token[0].text);
            parser.chip(ChipKind::Ignored, label, token);
        } else if filtered && any_file(i) {
            parser.query.files_only = true;
            parser.chip(ChipKind::Type, "Files".to_owned(), token);
        } else {
            parser.query.terms.push(token[0].text.clone());
        }
    }
    parser.chips.sort_by_key(|chip| chip.start);
    (parser.query, parser.chips)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::Kind;

    const HOUR: i64 = 3_600_000;
    const DAY: i64 = 24 * HOUR;

    struct Parsed {
        query: Query,
        chips: Vec<Chip>,
    }

    impl Parsed {
        fn labels(&self) -> Vec<&str> {
            self.chips.iter().map(|c| c.label.as_str()).collect()
        }
    }

    fn parse_in(text: &str, today: Date, zone: &str) -> Parsed {
        let places = [
            Place {
                name: "Downloads".into(),
                path: r"C:\Users\t\Downloads".into(),
            },
            Place {
                name: "Old Work".into(),
                path: r"D:\Old Work".into(),
            },
        ];
        let context = Context {
            today,
            zone: TimeZone::get(zone).unwrap(),
            places: &places,
        };
        let (query, chips) = parse(text, &context);
        Parsed { query, chips }
    }

    /// Friday, 25 December 2026 in India.
    fn parsed(text: &str) -> Parsed {
        parse_in(text, date(2026, 12, 25), "Asia/Kolkata")
    }

    fn ms(text: &str) -> i64 {
        text.parse::<jiff::Timestamp>().unwrap().as_millisecond()
    }

    fn label(text: &str) -> String {
        let found = parsed(text);
        assert!(found.query.terms.is_empty(), "{text}: {:?}", found.query);
        found.labels().join(" | ")
    }

    #[test]
    fn understands_the_example_from_the_specification() {
        let Parsed { query, chips } = parsed("WhatsApp image from 24th December");
        assert_eq!(query.sources[0].hint, "whatsapp");
        assert_eq!(query.kinds, Kind::Image.bit());
        assert_eq!(
            query.modified,
            Range {
                start: Some(ms("2026-12-24T00:00:00+05:30")),
                end: Some(ms("2026-12-25T00:00:00+05:30")),
            }
        );
        assert!(query.terms.is_empty());
        assert_eq!(chips[2].label, "Modified 24 Dec 2026");
        // The assumed year can be changed.
        assert_eq!(chips[2].choices[0].label, "Modified 24 Dec 2025");
        assert_eq!(chips[2].choices[0].text, "modified 2025-12-24");
    }

    #[test]
    fn sources_need_from_unless_the_word_is_unmistakable() {
        assert_eq!(label("from claude"), "From Claude");
        assert_eq!(label("pdf from Google Drive"), "PDF | From Google Drive");
        assert_eq!(label("from www.example.com"), "From example.com");
        assert_eq!(
            parsed("from www.example.com").query.sources[0].hint,
            "example.com"
        );
        assert_eq!(parsed("claude notes").query.terms, ["claude", "notes"]);
        assert!(parsed("from report.pdf.").query.sources.is_empty());
        assert!(parsed("\"from example.com\"").query.sources.is_empty());
    }

    #[test]
    fn understands_the_other_documented_examples() {
        assert_eq!(label("PDFs from yesterday"), "PDF | Modified 24 Dec 2026");
        assert_eq!(
            label("ChatGPT documents downloaded last week"),
            "From ChatGPT | Documents | Modified 14 Dec 2026 to 20 Dec 2026"
        );
        assert_eq!(
            label("videos larger than 1 GB"),
            "Videos | Larger than 1 GB"
        );
        assert_eq!(
            parsed("videos larger than 1 GB").query.size.start,
            Some(1_000_000_001)
        );
        assert_eq!(
            label("Excel files modified today"),
            "Excel | Modified 25 Dec 2026"
        );
        assert_eq!(
            label("files created on 24 Dec 2025"),
            "Files | Created 24 Dec 2025"
        );
        let found = parsed("resume in Downloads");
        assert_eq!(found.query.terms, ["resume"]);
        assert_eq!(found.query.place.as_deref(), Some(r"C:\Users\t\Downloads"));
        let found = parsed("documents containing \"internship\"");
        assert_eq!(found.query.terms, ["internship"]);
        assert_eq!(found.labels(), ["Documents", "Ignored: containing"]);
        let found = parsed("screenshots from Monday");
        assert_eq!(found.query.terms, ["screenshot"]);
        assert_eq!(found.labels(), ["Screenshots", "Modified 21 Dec 2026"]);
    }

    #[test]
    fn dates_cover_whole_calendar_periods() {
        for (text, expected) in [
            ("today", "Modified 25 Dec 2026"),
            ("this week", "Modified 21 Dec 2026 to 27 Dec 2026"),
            ("last month", "Modified Nov 2026"),
            ("last 7 days", "Modified 19 Dec 2026 to 25 Dec 2026"),
            ("in November 2025", "Modified Nov 2025"),
            ("created in 2024", "Created 2024"),
            ("last friday", "Modified 18 Dec 2026"),
            ("since 1 Dec", "Modified since 1 Dec 2026"),
            ("after 1 Dec 2025", "Modified since 2 Dec 2025"),
            ("created before 2025-03-01", "Created before 1 Mar 2025"),
            ("from 1 Dec to 5 Dec", "Modified 1 Dec 2026 to 5 Dec 2026"),
            (
                "between May and July 2025",
                "Modified 1 May 2025 to 31 Jul 2025",
            ),
            ("from Nov to Jan", "Modified 1 Nov 2025 to 31 Jan 2026"),
        ] {
            assert_eq!(label(text), expected, "{text}");
        }
        // An end before the start is not a period.
        let found = parsed("between 5 Dec 2026 and 1 Dec 2026");
        assert!(found.query.terms.contains(&"between".to_owned()));
    }

    #[test]
    fn leap_days_and_impossible_dates() {
        assert_eq!(label("29 Feb 2024"), "Modified 29 Feb 2024");
        for text in ["29 Feb 2025", "31 April 2025", "2025-13-01", "32/01/2025"] {
            let found = parsed(text);
            assert!(found.query.modified.is_open(), "{text}");
            assert!(!found.query.terms.is_empty(), "{text}");
        }
        // The previous year has no such day to offer.
        let leap = parse_in("29 Feb", date(2024, 3, 1), "UTC");
        assert_eq!(leap.chips[0].choices[0].label, "Created 29 Feb 2024");
    }

    #[test]
    fn slashed_dates_offer_the_other_order_only_when_ambiguous() {
        let found = parsed("03/04/2025");
        assert_eq!(found.labels(), ["Modified 3 Apr 2025"]);
        assert_eq!(found.chips[0].choices[0].label, "Modified 4 Mar 2025");
        let found = parsed("12/24/2025");
        assert_eq!(found.labels(), ["Modified 24 Dec 2025"]);
        assert_eq!(found.chips[0].choices[0].label, "Created 24 Dec 2025");
    }

    #[test]
    fn days_follow_the_clock_changes_of_the_time_zone() {
        // Clocks went forward on 8 March 2026 in New York.
        let short = parse_in("8 March 2026", date(2026, 3, 20), "America/New_York");
        let Range { start, end } = short.query.modified;
        assert_eq!(end.unwrap() - start.unwrap(), 23 * HOUR);
        let usual = parse_in("9 March 2026", date(2026, 3, 20), "America/New_York");
        let Range { start, end } = usual.query.modified;
        assert_eq!(end.unwrap() - start.unwrap(), DAY);
    }

    #[test]
    fn ambiguous_words_stay_text() {
        for text in [
            "may",
            "march budget",
            "monday",
            "2025",
            "word",
            "over",
            "modified",
            "1gb",
        ] {
            let found = parsed(text);
            assert_eq!(found.query.terms.join(" "), text);
            assert!(found.chips.is_empty(), "{text}");
        }
        assert_eq!(
            parsed("larger than life").query.terms,
            ["larger", "than", "life"]
        );
    }

    #[test]
    fn quotes_take_words_literally() {
        let found = parsed("\"image from 24 December\" pdf");
        assert_eq!(found.query.terms, ["image from 24 december"]);
        assert_eq!(found.labels(), ["PDF"]);
        assert_eq!(
            parsed("\"unfinished quote").query.terms,
            ["unfinished quote"]
        );
        assert!(parsed("\"\"").query.is_empty());
    }

    #[test]
    fn connecting_words_are_ignored_visibly() {
        let found = parsed("photos of the beach");
        assert_eq!(found.query.terms, ["beach"]);
        assert_eq!(found.labels(), ["Images", "Ignored: of", "Ignored: the"]);
        assert_eq!(parsed("the").query.terms, ["the"]);
    }

    #[test]
    fn my_files_are_those_that_people_open() {
        let found = parsed("my files from last 30 days");
        assert_eq!(found.labels()[0], "My files");
        assert!(found.query.terms.is_empty());
        for (name, mine) in [
            ("plan.docx", true),
            ("photo.jpg", true),
            ("setup.exe", true),
            ("updater.log", false),
            ("prefs.json", false),
            ("settings.dat", false),
        ] {
            assert_eq!(
                found.query.kinds & Kind::of_file(name).bit() != 0,
                mine,
                "{name}"
            );
        }
        assert_eq!(parsed("my budget").query.terms, ["budget"]);
    }

    #[test]
    fn tool_files_are_included_only_by_the_whole_phrase() {
        let found = parsed("last 7 days including tool files");
        assert!(found.query.tool_files && found.query.terms.is_empty());
        assert_eq!(found.labels()[1], "Including tool files");
        for text in ["tool files", "including tool", "\"including tool files\""] {
            assert!(!parsed(text).query.tool_files, "{text}");
        }
    }

    #[test]
    fn exclusions_and_extensions() {
        let found = parsed("report -draft -\"old copy\" *.docx");
        assert_eq!(found.query.terms, ["report"]);
        assert_eq!(found.query.excluded, ["draft", "old copy"]);
        assert_eq!(found.query.extensions, ["docx"]);
        assert_eq!(parsed("- notes").query.terms, ["-", "notes"]);
    }

    #[test]
    fn sizes_use_decimal_and_binary_units() {
        let size = |text: &str| parsed(text).query.size;
        assert_eq!(size("over 1.5 MB").start, Some(1_500_001));
        assert_eq!(size("under 2KiB").end, Some(2048));
        assert_eq!(size(">=1gb").start, Some(1_000_000_000));
        assert_eq!(size("> 1 gb").start, Some(1_000_000_001));
        assert_eq!(size("at most 5 bytes").end, Some(6));
        assert!(size("over 5").is_open());
        let both = size("over 1 MB under 2 MB");
        assert_eq!((both.start, both.end), (Some(1_000_001), Some(2_000_000)));
    }

    #[test]
    fn repeated_types_widen_and_repeated_dates_narrow() {
        let query = parsed("pdfs and images").query;
        assert_eq!(query.kinds, Kind::Pdf.bit() | Kind::Image.bit());
        let query = parsed("since 1 Dec 2026 before 5 Dec 2026").query;
        assert_eq!(query.modified.start, Some(ms("2026-12-01T00:00:00+05:30")));
        assert_eq!(query.modified.end, Some(ms("2026-12-05T00:00:00+05:30")));
    }

    #[test]
    fn places_can_have_several_words() {
        let found = parsed("budget in old work");
        assert_eq!(found.query.place.as_deref(), Some(r"D:\Old Work"));
        assert_eq!(found.query.terms, ["budget"]);
        // An unknown place is text, never a filter that quietly fails.
        assert_eq!(parsed("lease in Berlin").query.terms, ["lease", "berlin"]);
    }

    #[test]
    fn chips_point_at_their_words_as_javascript_counts_them() {
        let text = "😀 pdf yesterday";
        let found = parsed(text);
        let units: Vec<u16> = text.encode_utf16().collect();
        let words: Vec<String> = found
            .chips
            .iter()
            .map(|c| String::from_utf16(&units[c.start as usize..c.end as usize]).unwrap())
            .collect();
        assert_eq!(words, ["pdf", "yesterday"]);
        assert_eq!(found.query.terms, ["😀"]);
    }

    #[test]
    fn every_choice_is_understood_as_its_label_says() {
        for text in [
            "downloaded 24 Dec",
            "03/04/2025",
            "since March",
            "created last 3 months",
        ] {
            for choice in &parsed(text).chips[0].choices {
                let again = parsed(&choice.text);
                match choice.label.strip_prefix("Names containing ") {
                    Some(_) => assert!(again.chips.is_empty(), "{}", choice.text),
                    None => assert_eq!(again.labels(), [choice.label.as_str()]),
                }
            }
        }
    }
}
