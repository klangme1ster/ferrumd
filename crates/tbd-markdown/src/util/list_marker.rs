// Ported from marktext/marktext@a520bef packages/muya/src/utils/listMarker.ts (MIT).

use tbd_model::state::{GithubAlertMeta, GithubAlertType, ListDelimiter, ListStyle};

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedListMarker {
    pub value: u64,
    pub style: ListStyle,
    pub delimiter: ListDelimiter,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListLevel {
    pub style: ListStyle,
    pub delimiter: ListDelimiter,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ListMarkerPosition {
    First,
    Continuation,
}

fn read_roman(upper: &str) -> Option<u64> {
    let mut value = 0u64;
    let mut prev = 0u64;
    for c in upper.chars().rev() {
        let curr = match c {
            'M' => 1000,
            'D' => 500,
            'C' => 100,
            'L' => 50,
            'X' => 10,
            'V' => 5,
            'I' => 1,
            _ => return None,
        };
        if curr < prev {
            value -= curr;
        } else {
            value += curr;
        }
        prev = curr;
    }
    if value == 0 { None } else { Some(value) }
}

fn write_roman(value: u64) -> String {
    let mut rest = value;
    let mut result = String::new();
    const PAIRS: &[(u64, &str)] = &[
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    for &(weight, symbol) in PAIRS {
        while rest >= weight {
            result.push_str(symbol);
            rest -= weight;
        }
    }
    result
}

fn write_alpha(value: u64) -> String {
    let mut result = String::new();
    let mut v = value;
    while v > 0 {
        v -= 1;
        result.push((b'a' + (v % 26) as u8) as char);
        v /= 26;
    }
    result.chars().rev().collect()
}

fn read_decimal(body: &str) -> Option<u64> {
    if body.len() <= 9 && body.chars().all(|c| c.is_ascii_digit()) {
        body.parse::<u64>().ok()
    } else {
        None
    }
}

fn first_marker_style(body: &str) -> ListStyle {
    if body == "#" {
        return ListStyle::Default;
    }
    if body.starts_with(|c: char| c.is_ascii_digit()) {
        return ListStyle::Decimal;
    }
    let upper = body.chars().all(|c| c.is_ascii_uppercase());
    if body.len() > 1 || body == "i" || body == "I" {
        return if upper {
            ListStyle::UpperRoman
        } else {
            ListStyle::LowerRoman
        };
    }
    if upper {
        ListStyle::UpperAlpha
    } else {
        ListStyle::LowerAlpha
    }
}

pub fn parse_list_marker(
    text: &str,
    continue_style: Option<ListStyle>,
) -> Option<ParsedListMarker> {
    let (body, delimiter) = if text.starts_with('(') && text.ends_with(')') {
        let inner = &text[1..text.len() - 1];
        if inner.contains(['(', ')']) {
            return None;
        }
        (inner, ListDelimiter::Parens)
    } else {
        let delimiter_char = text.chars().last()?;
        if delimiter_char != '.' && delimiter_char != ')' {
            return None;
        }
        let body = &text[..text.len() - 1];
        if body.contains(['(', '.', ')']) {
            return None;
        }
        (
            body,
            if delimiter_char == '.' {
                ListDelimiter::Dot
            } else {
                ListDelimiter::Paren
            },
        )
    };

    let style = continue_style.unwrap_or_else(|| first_marker_style(body));

    let value = if body == "#" {
        1
    } else {
        match style {
            ListStyle::Default | ListStyle::Decimal => read_decimal(body)?,
            ListStyle::LowerAlpha => {
                if body.len() == 1 && body.chars().all(|c| c.is_ascii_lowercase()) {
                    (body.chars().next()?.to_ascii_uppercase() as u8 - b'A' + 1) as u64
                } else {
                    return None;
                }
            }
            ListStyle::UpperAlpha => {
                if body.len() == 1 && body.chars().all(|c| c.is_ascii_uppercase()) {
                    (body.chars().next()?.to_ascii_lowercase() as u8 - b'a' + 1) as u64
                } else {
                    return None;
                }
            }
            ListStyle::LowerRoman => {
                if body.chars().all(|c| c.is_ascii_lowercase()) {
                    read_roman(body.to_uppercase().as_str())?
                } else {
                    return None;
                }
            }
            ListStyle::UpperRoman => {
                if body.chars().all(|c| c.is_ascii_uppercase()) {
                    read_roman(body)?
                } else {
                    return None;
                }
            }
        }
    };

    Some(ParsedListMarker {
        value,
        style,
        delimiter,
    })
}

pub fn format_list_marker(marker: &ParsedListMarker, position: ListMarkerPosition) -> String {
    let body = match marker.style {
        ListStyle::Default => "#".to_string(),
        ListStyle::Decimal => marker.value.to_string(),
        ListStyle::LowerAlpha => write_alpha(marker.value),
        ListStyle::UpperAlpha => write_alpha(marker.value).to_ascii_uppercase(),
        ListStyle::LowerRoman => {
            let s = write_roman(marker.value);
            if position == ListMarkerPosition::First && s.len() == 1 && marker.value > 1 {
                write_roman(marker.value / 5).repeat(5).to_lowercase()
            } else {
                s.to_lowercase()
            }
        }
        ListStyle::UpperRoman => {
            let s = write_roman(marker.value);
            if position == ListMarkerPosition::First && s.len() == 1 && marker.value > 1 {
                write_roman(marker.value / 5).repeat(5)
            } else {
                s
            }
        }
    };

    match marker.delimiter {
        ListDelimiter::Parens => format!("({})", body),
        _ => format!(
            "{}{}",
            body,
            if marker.delimiter == ListDelimiter::Dot {
                "."
            } else {
                ")"
            }
        ),
    }
}

const INITIAL_LIKE_ROMAN: &[u64] = &[1, 5, 10, 50, 100, 500, 1000];

pub fn min_spaces_after_marker(marker: &ParsedListMarker, text: &str) -> u8 {
    let initial_like = matches!(marker.style, ListStyle::UpperAlpha)
        || (matches!(marker.style, ListStyle::UpperRoman)
            && INITIAL_LIKE_ROMAN.contains(&marker.value));
    let page_reference = marker.style == ListStyle::LowerAlpha
        && write_alpha(marker.value) == "p"
        && text.starts_with(|c: char| c.is_ascii_digit());

    if marker.delimiter == ListDelimiter::Dot && (initial_like || page_reference) {
        2
    } else {
        1
    }
}

pub fn continues_list(
    list: &ListLevel,
    next: &ParsedListMarker,
    source_marker: Option<&str>,
) -> bool {
    let source = match source_marker {
        Some(m) => m.to_string(),
        None => format_list_marker(next, ListMarkerPosition::First),
    };
    let Some(continuation) = parse_list_marker(&source, Some(list.style.clone()))
        .filter(|c| c.delimiter == list.delimiter)
    else {
        return false;
    };
    let written_marker =
        parse_list_marker(&source, Some(next.style.clone())).unwrap_or_else(|| next.clone());

    min_spaces_after_marker(&written_marker, "") >= min_spaces_after_marker(&continuation, "")
}

pub fn to_list_delimiter(value: &str) -> ListDelimiter {
    match value {
        "." => ListDelimiter::Dot,
        ")" => ListDelimiter::Paren,
        "()" => ListDelimiter::Parens,
        _ => ListDelimiter::Dot,
    }
}

const OUTLINE_LADDER: &[ListLevel] = &[
    ListLevel {
        style: ListStyle::UpperRoman,
        delimiter: ListDelimiter::Dot,
    },
    ListLevel {
        style: ListStyle::UpperAlpha,
        delimiter: ListDelimiter::Dot,
    },
    ListLevel {
        style: ListStyle::Decimal,
        delimiter: ListDelimiter::Dot,
    },
    ListLevel {
        style: ListStyle::LowerAlpha,
        delimiter: ListDelimiter::Dot,
    },
    ListLevel {
        style: ListStyle::LowerRoman,
        delimiter: ListDelimiter::Dot,
    },
    ListLevel {
        style: ListStyle::Decimal,
        delimiter: ListDelimiter::Parens,
    },
    ListLevel {
        style: ListStyle::LowerAlpha,
        delimiter: ListDelimiter::Parens,
    },
];

pub fn outline_level(depth: usize) -> ListLevel {
    let idx = depth.min(OUTLINE_LADDER.len() - 1);
    OUTLINE_LADDER[idx].clone()
}

/// Restore portable Markdown semantics before Turndown discards generated titles.
pub fn github_alert_marker(meta: &GithubAlertMeta) -> String {
    let type_str = match meta.type_ {
        GithubAlertType::Note => "NOTE",
        GithubAlertType::Tip => "TIP",
        GithubAlertType::Important => "IMPORTANT",
        GithubAlertType::Warning => "WARNING",
        GithubAlertType::Caution => "CAUTION",
    };
    meta.marker
        .clone()
        .unwrap_or_else(|| format!("[!{}]", type_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_marker_parse_roman_iv() {
        let m = parse_list_marker("iv.", None).expect("parse iv.");
        assert_eq!(m.value, 4);
        assert_eq!(m.style, ListStyle::LowerRoman);
        assert_eq!(m.delimiter, ListDelimiter::Dot);
    }

    #[test]
    fn list_marker_parse_roman_iv_upper() {
        let m = parse_list_marker("IV.", None).expect("parse IV.");
        assert_eq!(m.value, 4);
        assert_eq!(m.style, ListStyle::UpperRoman);
    }

    #[test]
    fn list_marker_format_roman_iv() {
        let m = parse_list_marker("iv.", Some(ListStyle::LowerRoman)).expect("parse iv.");
        assert_eq!(
            format_list_marker(&m, ListMarkerPosition::Continuation),
            "iv."
        );
    }

    #[test]
    fn list_marker_alpha_z_continuation() {
        let z = parse_list_marker("z.", None).expect("parse z.");
        assert_eq!(z.value, 26);
        // Upstream classifies multi-letter runs as roman, so use the list's alpha style.
        let next_style = ListStyle::LowerAlpha;
        let aa = ParsedListMarker {
            value: 27,
            style: next_style,
            delimiter: ListDelimiter::Dot,
        };
        assert_eq!(
            format_list_marker(&aa, ListMarkerPosition::Continuation),
            "aa."
        );
    }

    #[test]
    fn list_marker_parens_round_trip() {
        let m = parse_list_marker("(a)", None).expect("parse (a)");
        assert_eq!(m.delimiter, ListDelimiter::Parens);
        assert_eq!(
            format_list_marker(&m, ListMarkerPosition::Continuation),
            "(a)"
        );
    }

    #[test]
    fn list_marker_decimal_zero_padding() {
        let m = parse_list_marker("001.", None).expect("parse 001.");
        assert_eq!(m.value, 1);
        // Upstream normalizes zero padding during formatting
        assert_eq!(
            format_list_marker(&m, ListMarkerPosition::Continuation),
            "1."
        );
    }

    #[test]
    fn list_marker_outline_level() {
        let l0 = outline_level(0);
        assert_eq!(l0.style, ListStyle::UpperRoman);
        assert_eq!(l0.delimiter, ListDelimiter::Dot);

        let l6 = outline_level(6);
        assert_eq!(l6.style, ListStyle::LowerAlpha);
        assert_eq!(l6.delimiter, ListDelimiter::Parens);
    }

    #[test]
    fn list_marker_continues_list() {
        let list = ListLevel {
            style: ListStyle::Decimal,
            delimiter: ListDelimiter::Dot,
        };
        let next = ParsedListMarker {
            value: 2,
            style: ListStyle::Decimal,
            delimiter: ListDelimiter::Dot,
        };
        assert!(continues_list(&list, &next, None));
    }

    #[test]
    fn list_marker_min_spaces_initial() {
        let m = ParsedListMarker {
            value: 1,
            style: ListStyle::UpperAlpha,
            delimiter: ListDelimiter::Dot,
        };
        assert_eq!(min_spaces_after_marker(&m, ""), 2);
    }

    #[test]
    fn list_marker_to_list_delimiter() {
        assert_eq!(to_list_delimiter("."), ListDelimiter::Dot);
        assert_eq!(to_list_delimiter(")"), ListDelimiter::Paren);
        assert_eq!(to_list_delimiter("()"), ListDelimiter::Parens);
        assert_eq!(to_list_delimiter("?"), ListDelimiter::Dot);
    }
}
