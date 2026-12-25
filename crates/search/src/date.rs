use jiff::{
    ToSpan,
    civil::{Date, Weekday, date},
};

use crate::{Range, parser::Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Modified,
    Created,
    Downloaded,
}

impl Field {
    /// The time Nexus can compare, and its name.
    pub fn word(self) -> &'static str {
        if self == Self::Created {
            "created"
        } else {
            "modified"
        }
    }
}

#[derive(Debug)]
pub struct DateFilter {
    pub field: Field,
    /// Whole local days; the end is exclusive.
    pub days: Range<Date>,
    /// Other days the same words could mean, with why.
    pub other: Vec<Range<Date>>,
}

/// Days named by an expression, and whether a year or order was assumed.
struct Expression {
    used: usize,
    start: Date,
    end: Date,
    other: Vec<(Date, Date)>,
    /// Common words such as "may" and "monday" need a preposition.
    needs_context: bool,
    /// The year was not stated.
    assumed_year: bool,
}

fn month(word: &str) -> Option<i8> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let found = MONTHS
        .iter()
        .position(|name| *name == word || (word.len() == 3 && name.starts_with(word)))
        .or((word == "sept").then_some(8))?;
    i8::try_from(found + 1).ok()
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "monday" => Weekday::Monday,
        "tuesday" => Weekday::Tuesday,
        "wednesday" => Weekday::Wednesday,
        "thursday" => Weekday::Thursday,
        "friday" => Weekday::Friday,
        "saturday" => Weekday::Saturday,
        "sunday" => Weekday::Sunday,
        _ => return None,
    })
}

fn day_number(word: &str) -> Option<i8> {
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|suffix| word.strip_suffix(suffix))
        .unwrap_or(word);
    if digits.len() > 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|day| (1..=31).contains(day))
}

fn year_number(word: &str) -> Option<i16> {
    if word.len() != 4 || !word.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    word.parse()
        .ok()
        .filter(|year| (1970..=2100).contains(year))
}

fn next_day(day: Date) -> Option<Date> {
    day.tomorrow().ok()
}

fn month_of(year: i16, month: i8) -> Option<(Date, Date)> {
    let start = Date::new(year, month, 1).ok()?;
    Some((start, start.checked_add(1.month()).ok()?))
}

fn year_of(year: i16) -> Option<(Date, Date)> {
    Some((Date::new(year, 1, 1).ok()?, Date::new(year + 1, 1, 1).ok()?))
}

fn expression(tokens: &[Token], today: Date) -> Option<Expression> {
    let word = |i: usize| tokens.get(i).and_then(Token::word);
    let first = word(0)?;
    let build = |used, (start, end), needs_context| {
        Some(Expression {
            used,
            start,
            end,
            other: Vec::new(),
            needs_context,
            assumed_year: false,
        })
    };
    let one = |used, day: Date, needs_context| build(used, (day, next_day(day)?), needs_context);

    match first {
        "today" => return one(1, today, false),
        "yesterday" => return one(1, today.yesterday().ok()?, false),
        "this" | "last" | "past" | "previous" => {
            let back = i64::from(first != "this");
            let second = word(1)?;
            if let Some(count) = second
                .parse::<i64>()
                .ok()
                .filter(|n| (1..=9999).contains(n))
            {
                if back == 0 {
                    return None;
                }
                // Whole days up to and including today.
                let start = match word(2)? {
                    "day" | "days" => today.checked_sub((count - 1).days()),
                    "week" | "weeks" => today.checked_sub((count * 7 - 1).days()),
                    "month" | "months" => today.checked_sub(count.months()),
                    "year" | "years" => today.checked_sub(count.years()),
                    _ => return None,
                };
                return build(3, (start.ok()?, next_day(today)?), false);
            }
            let (start, end) = match second {
                "week" => {
                    let monday = today
                        .checked_sub(i64::from(today.weekday().to_monday_zero_offset()).days())
                        .ok()?;
                    let start = monday.checked_sub((back * 7).days()).ok()?;
                    (start, start.checked_add(7.days()).ok()?)
                }
                "month" => {
                    let start = today.first_of_month().checked_sub(back.months()).ok()?;
                    (start, start.checked_add(1.month()).ok()?)
                }
                "year" => year_of(today.year() - i16::from(back == 1))?,
                _ if back == 1 => {
                    let day = today.nth_weekday(-1, weekday(second)?).ok()?;
                    (day, next_day(day)?)
                }
                _ => return None,
            };
            return build(2, (start, end), false);
        }
        _ => {}
    }

    if let Some(day) = weekday(first) {
        return one(1, today.nth_weekday(-1, day).ok()?, true);
    }
    if let Some((year, rest)) = first.split_once('-')
        && let Some(year) = year_number(year)
    {
        return match rest.split_once('-') {
            Some((month, day)) => {
                let day = Date::new(year, month.parse().ok()?, day.parse().ok()?).ok()?;
                one(1, day, false)
            }
            None => build(1, month_of(year, rest.parse().ok()?)?, true),
        };
    }
    if first.contains('/') {
        let parts: Vec<&str> = first.split('/').collect();
        let [a, b, year] = parts[..] else { return None };
        let (a, b, year) = (a.parse().ok()?, b.parse().ok()?, year_number(year)?);
        let (day_first, month_first) = (Date::new(year, b, a).ok(), Date::new(year, a, b).ok());
        let mut found = one(1, day_first.or(month_first)?, false)?;
        if let (Some(_), Some(other)) = (day_first, month_first)
            && other != found.start
        {
            found.other.push((other, next_day(other)?));
        }
        return Some(found);
    }

    // "24 December", "24th of December 2025", "December 24th, 2025".
    let day_first = day_number(first).and_then(|day| {
        let skip = usize::from(word(1) == Some("of"));
        Some((2 + skip, day, month(word(1 + skip)?)?))
    });
    let month_first = || Some((2, day_number(word(1)?)?, month(first)?));
    if let Some((used, day, month)) = day_first.or_else(month_first) {
        let stated = word(used).and_then(year_number);
        let year = stated.unwrap_or(today.year());
        let mut found = one(
            used + usize::from(stated.is_some()),
            Date::new(year, month, day).ok()?,
            false,
        )?;
        found.assumed_year = stated.is_none();
        if stated.is_none()
            && let Ok(previous) = Date::new(year - 1, month, day)
        {
            found.other.push((previous, next_day(previous)?));
        }
        return Some(found);
    }
    if let Some(month) = month(first) {
        let stated = word(1).and_then(year_number);
        let year = stated.unwrap_or(today.year());
        let used = 1 + usize::from(stated.is_some());
        let mut found = build(used, month_of(year, month)?, stated.is_none())?;
        found.assumed_year = stated.is_none();
        if stated.is_none() {
            found.other.push(month_of(year - 1, month)?);
        }
        return Some(found);
    }
    build(1, year_of(year_number(first)?)?, true)
}

/// `from yesterday`, `created on 24 Dec 2025`, `modified before March`.
pub fn parse(tokens: &[Token], today: Date) -> Option<(usize, DateFilter)> {
    let word = |i: usize| tokens.get(i).and_then(Token::word);
    let field = match word(0)? {
        "modified" | "changed" | "edited" | "updated" => Some(Field::Modified),
        "created" => Some(Field::Created),
        "downloaded" | "received" => Some(Field::Downloaded),
        _ => None,
    };
    let mut used = usize::from(field.is_some());
    let preposition = word(used).filter(|word| {
        matches!(
            *word,
            "on" | "from" | "in" | "during" | "since" | "after" | "before" | "until" | "between"
        )
    });
    used += usize::from(preposition.is_some());

    let mut first = expression(&tokens[used..], today)?;
    if first.needs_context && field.is_none() && preposition.is_none() {
        return None;
    }
    used += first.used;
    let joined = match preposition {
        Some("between") => Some("and"),
        Some("from") => Some("to"),
        _ => None,
    };
    let last = (joined.is_some() && word(used) == joined)
        .then(|| expression(&tokens[used + 1..], today))
        .flatten();
    if preposition == Some("between") && last.is_none() {
        return None;
    }
    // "May to July 2025" and "November to January" begin before they end.
    if let Some(last) = &last
        && first.assumed_year
    {
        let in_year = |year| first.start.with().year(year).build().ok();
        let year = last.start.year();
        first.start = in_year(year)
            .filter(|start| *start <= last.start)
            .or_else(|| in_year(year - 1))?;
    }
    let apply = |(start, end): (Date, Date)| match preposition {
        Some("since") => Range {
            start: Some(start),
            end: None,
        },
        Some("after") => Range {
            start: Some(end),
            end: None,
        },
        Some("before") => Range {
            start: None,
            end: Some(start),
        },
        Some("until") => Range {
            start: None,
            end: Some(end),
        },
        _ => Range {
            start: Some(start),
            end: Some(end),
        },
    };
    let (days, other) = match last {
        Some(last) if last.end > first.start => {
            used += 1 + last.used;
            (apply((first.start, last.end)), Vec::new())
        }
        Some(_) => return None,
        None => (
            apply((first.start, first.end)),
            first.other.into_iter().map(apply).collect(),
        ),
    };
    Some((
        used,
        DateFilter {
            field: field.unwrap_or(Field::Modified),
            days,
            other,
        },
    ))
}

/// "31 April 2025" does not exist, and must not be read as "April 2025".
pub fn is_impossible_day(day: &Token, next: &Token) -> bool {
    day.word().and_then(day_number).is_some() && next.word().and_then(month).is_some()
}

fn shown(day: Date) -> String {
    day.strftime("%-d %b %Y").to_string()
}

pub fn label(days: Range<Date>) -> String {
    match (days.start, days.end) {
        (Some(start), Some(end)) => {
            let last = end.yesterday().unwrap_or(end);
            if start == last {
                shown(start)
            } else if month_of(start.year(), start.month()) == Some((start, end)) {
                start.strftime("%b %Y").to_string()
            } else if year_of(start.year()) == Some((start, end)) {
                start.year().to_string()
            } else {
                format!("{} to {}", shown(start), shown(last))
            }
        }
        (Some(start), None) => format!("since {}", shown(start)),
        (None, Some(end)) => format!("before {}", shown(end)),
        (None, None) => String::new(),
    }
}

/// Text that names exactly these days, whatever day it is read on.
pub fn exact_text(field: Field, days: Range<Date>) -> String {
    let field = field.word();
    match (days.start, days.end) {
        (Some(start), Some(end)) => {
            let last = end.yesterday().unwrap_or(end);
            if start == last {
                format!("{field} {start}")
            } else {
                format!("{field} between {start} and {last}")
            }
        }
        (Some(start), None) => format!("{field} since {start}"),
        (None, end) => format!("{field} before {}", end.unwrap_or(date(2100, 1, 1))),
    }
}
