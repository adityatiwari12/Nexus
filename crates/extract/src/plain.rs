use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};

use crate::{Failure, Text};

/// Bytes looked at to tell text from other data.
const SAMPLE: usize = 8 * 1024;

pub fn read(bytes: &[u8], text: &mut Text) -> Result<(), Failure> {
    let marked = Encoding::for_bom(bytes);
    if marked.is_none() && bytes.iter().take(SAMPLE).any(|&byte| byte == 0) {
        return Err(Failure::Damaged);
    }
    // One byte can become three in UTF-8, so this always fills the limit.
    let cut = bytes.len().min(text.limit.saturating_mul(2) + 4);
    let encoding = match marked {
        Some((encoding, _)) => encoding,
        // Cutting may have split the last character.
        None => match std::str::from_utf8(&bytes[..cut]) {
            Err(error) if error.error_len().is_some() => WINDOWS_1252,
            _ => UTF_8,
        },
    };
    let (decoded, _) = encoding.decode_with_bom_removal(&bytes[..cut]);
    text.push(&decoded);
    text.truncated |= cut < bytes.len();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8], limit: usize) -> Result<(String, bool), Failure> {
        let mut text = Text::new(limit);
        read(bytes, &mut text)?;
        Ok((text.text, text.truncated))
    }

    #[test]
    fn detects_encodings() {
        assert_eq!(decode("né".as_bytes(), 9), Ok(("né".into(), false)));
        assert_eq!(decode(b"\xef\xbb\xbfa", 9), Ok(("a".into(), false)));
        assert_eq!(decode(b"\xff\xfea\0b\0", 9), Ok(("ab".into(), false)));
        assert_eq!(decode(b"n\xe9 x", 9), Ok(("né x".into(), false)));
        assert_eq!(decode(b"MZ\0\0", 9), Err(Failure::Damaged));
    }

    #[test]
    fn stops_at_the_limit_between_characters() {
        assert_eq!(decode("aéé".as_bytes(), 2), Ok(("a".into(), true)));
        let long = "é".repeat(100);
        let (text, truncated) = decode(long.as_bytes(), 11).unwrap();
        assert_eq!((text.as_str(), truncated), ("ééééé", true));
    }
}
