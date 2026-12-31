use unicode_normalization::UnicodeNormalization;

const UNKNOWN_VALUES: [&str; 5] = [
    "<unknown>",
    "unknown",
    "unknown artist",
    "unknown album",
    "unknown title",
];

/// Devuelve el valor original limpio (sin NULs ni espacios extremos), o `None`
/// si está vacío o es un centinela desconocido.
pub fn clean_tag(value: &str) -> Option<String> {
    let cleaned = value
        .trim_matches(|c: char| c.is_whitespace() || c == '\0')
        .trim();
    if cleaned.is_empty() || is_unknown(cleaned) {
        None
    } else {
        Some(cleaned.to_string())
    }
}

/// Forma canónica de identidad: NFKC + lowercase + colapso de espacios Unicode.
pub fn normalize_text(value: &str) -> Option<String> {
    let cleaned = clean_tag(value)?;
    let folded: String = cleaned.nfkc().collect::<String>().to_lowercase();
    let collapsed = collapse_whitespace(&folded);
    if collapsed.is_empty() || is_unknown(&collapsed) {
        None
    } else {
        Some(collapsed)
    }
}

/// `"3/12"` → `Some(3)`; `"0"` o `"abc"` → `None`.
pub fn parse_number(value: Option<&str>) -> Option<u16> {
    let raw = value?.split('/').next()?.trim();
    raw.parse::<u16>().ok().filter(|n| *n > 0)
}

/// Extrae el primer año de 4 dígitos no adyacente a otros dígitos, en `1..9999`.
pub fn parse_year(value: Option<&str>) -> Option<u16> {
    let bytes = value?.as_bytes();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        if (i == 0 || !bytes[i - 1].is_ascii_digit())
            && (i + 4 == bytes.len() || !bytes[i + 4].is_ascii_digit())
            && bytes[i..i + 4].iter().all(u8::is_ascii_digit)
        {
            let text = std::str::from_utf8(&bytes[i..i + 4]).ok()?;
            return text.parse::<u16>().ok().filter(|y| (1..=9999).contains(y));
        }
        i += 1;
    }
    None
}

fn is_unknown(value: &str) -> bool {
    UNKNOWN_VALUES.contains(&value.to_lowercase().as_str())
}

fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !in_space {
                out.push(' ');
                in_space = true;
            }
        } else {
            out.push(ch);
            in_space = false;
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn normalizes_nfkc_case_and_spaces() {
        assert_eq!(
            normalize_text("  Cafe\u{0301}\u{3000} DEL  Mar "),
            Some("café del mar".into())
        );
    }

    #[test]
    fn rejects_unknown_sentinels() {
        assert_eq!(clean_tag("<unknown>"), None);
        assert_eq!(normalize_text("Unknown Artist"), None);
        assert_eq!(normalize_text("unknown album"), None);
        assert_eq!(normalize_text("   "), None);
        assert_eq!(clean_tag("Song\0 "), Some("Song".into()));
    }

    #[test]
    fn parses_track_disc_and_year() {
        assert_eq!(parse_number(Some("3/12")), Some(3));
        assert_eq!(parse_number(Some("0/12")), None);
        assert_eq!(parse_number(Some("abc")), None);
        assert_eq!(parse_year(Some("2024-05-01")), Some(2024));
        assert_eq!(parse_year(Some("12024")), None);
        assert_eq!(parse_year(Some("0000")), None);
    }

    proptest! {
        #[test]
        fn normalization_is_idempotent(s in "\\PC{0,80}") {
            let once = normalize_text(&s);
            let twice = once.as_deref().and_then(normalize_text);
            prop_assert_eq!(once, twice);
        }
    }
}
