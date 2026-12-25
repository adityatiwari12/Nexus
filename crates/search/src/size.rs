use crate::{Range, parser::Token};

fn unit(word: &str) -> Option<f64> {
    Some(match word {
        "b" | "byte" | "bytes" => 1.0,
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        "tb" => 1e12,
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    })
}

/// `1gb` or `1 gb`. A number without a unit is ambiguous, so it is text.
fn amount(first: &str, second: Option<&str>) -> Option<(usize, u64, String)> {
    let digits = first
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(first.len());
    let (number, rest) = first.split_at(digits);
    let (used, name) = if rest.is_empty() {
        (2, second?)
    } else {
        (1, rest)
    };
    let value: f64 = number.parse().ok()?;
    let bytes = value * unit(name)?;
    // Conversion saturates, and no file is that large.
    (bytes.is_finite()).then(|| (used, bytes as u64, format!("{number} {}", shown(name))))
}

fn shown(unit: &str) -> String {
    match unit {
        "b" | "byte" | "bytes" => "bytes".to_owned(),
        "kib" | "mib" | "gib" | "tib" => format!("{}iB", unit[..1].to_uppercase()),
        _ => unit.to_uppercase(),
    }
}

/// `larger than 1 GB`, `under 20mb`, `>1gb`.
pub fn parse(tokens: &[Token]) -> Option<(usize, Range<u64>, String)> {
    let word = |i: usize| tokens.get(i).and_then(Token::word);
    let first = word(0)?;
    let symbol = |s: &str| match s {
        ">" => Some((true, false)),
        ">=" => Some((true, true)),
        "<" => Some((false, false)),
        "<=" => Some((false, true)),
        _ => None,
    };
    let (used, (larger, inclusive), glued) = match first {
        "larger" | "bigger" | "greater" | "more" if word(1) == Some("than") => {
            (2, (true, false), None)
        }
        "smaller" | "less" if word(1) == Some("than") => (2, (false, false), None),
        "over" | "above" => (1, (true, false), None),
        "under" | "below" => (1, (false, false), None),
        "at" if word(1) == Some("least") => (2, (true, true), None),
        "at" if word(1) == Some("most") => (2, (false, true), None),
        _ => {
            let digits = first
                .find(|c: char| !matches!(c, '<' | '>' | '='))
                .unwrap_or(first.len());
            let (sign, rest) = first.split_at(digits);
            (1, symbol(sign)?, Some(rest).filter(|rest| !rest.is_empty()))
        }
    };
    let (amount_used, bytes, text) = match glued {
        // The number is part of the first word.
        Some(rest) => {
            let (more, bytes, text) = amount(rest, word(1))?;
            (more - 1, bytes, text)
        }
        None => amount(word(used)?, word(used + 1))?,
    };
    let range = if larger {
        Range {
            start: Some(bytes.saturating_add(u64::from(!inclusive))),
            end: None,
        }
    } else {
        Range {
            start: None,
            end: Some(bytes.saturating_add(u64::from(inclusive))),
        }
    };
    let label = match (larger, inclusive) {
        (true, false) => format!("Larger than {text}"),
        (true, true) => format!("At least {text}"),
        (false, false) => format!("Smaller than {text}"),
        (false, true) => format!("At most {text}"),
    };
    Some((used + amount_used, range, label))
}
