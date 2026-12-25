use std::cmp::Ordering;

/// Orders names the way people expect: with runs of ASCII digits compared by
/// value (`file2` before `file10`). Both inputs must already be lowercase.
pub fn compare(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a.as_bytes(), b.as_bytes());
    // Byte order of UTF-8 equals code point order, so bytes are sufficient.
    while let (Some(&l), Some(&r)) = (left.first(), right.first()) {
        if l.is_ascii_digit() && r.is_ascii_digit() {
            let (left_digits, left_rest) = split_digits(left);
            let (right_digits, right_rest) = split_digits(right);
            let order = left_digits
                .len()
                .cmp(&right_digits.len())
                .then_with(|| left_digits.cmp(right_digits));
            if order.is_ne() {
                return order;
            }
            (left, right) = (left_rest, right_rest);
        } else if l == r {
            (left, right) = (&left[1..], &right[1..]);
        } else {
            return l.cmp(&r);
        }
    }
    left.len().cmp(&right.len()).then_with(|| a.cmp(b))
}

/// Splits off the leading digits, without their leading zeros.
fn split_digits(text: &[u8]) -> (&[u8], &[u8]) {
    let end = text
        .iter()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(text.len());
    let zeros = text[..end].iter().take_while(|b| **b == b'0').count();
    (&text[zeros..end], &text[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digit_runs_compare_by_value() {
        assert_eq!(compare("file2.txt", "file10.txt"), Ordering::Less);
        assert_eq!(compare("a10b2", "a10b10"), Ordering::Less);
    }

    #[test]
    fn digit_runs_longer_than_any_integer_do_not_overflow() {
        let small = format!("n{}1", "9".repeat(60));
        let large = format!("n{}2", "9".repeat(60));
        assert_eq!(compare(&small, &large), Ordering::Less);
    }

    #[test]
    fn leading_zeros_only_break_ties() {
        assert_eq!(compare("img007", "img8"), Ordering::Less);
        assert_ne!(compare("img007", "img7"), Ordering::Equal);
    }

    #[test]
    fn plain_text_and_prefixes_compare_lexically() {
        assert_eq!(compare("alpha", "beta"), Ordering::Less);
        assert_eq!(compare("note", "notes"), Ordering::Less);
        assert_eq!(compare("数据1", "数据2"), Ordering::Less);
        assert_eq!(compare("same", "same"), Ordering::Equal);
    }
}
