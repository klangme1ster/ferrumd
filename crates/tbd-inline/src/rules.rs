// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/rules.ts (MIT).
// Ported from marktext/marktext@a520bef packages/muya/src/utils/markdownEscape.ts (MIT).

use std::sync::LazyLock;

/// Expression for the characters a backslash can escape.
pub const ASCII_PUNCTUATION: &str = r##"[!"#$%&'()*+,\-./:;<=>?@\[\\\]^_`{|}~]"##;
/// Expression for references such as `&amp;`.
pub const CHARACTER_REFERENCE: &str = r#"&(?:#[0-9]{1,7}|#x[0-9a-f]{1,6}|[A-Z][A-Z0-9]*);"#;

/// A pattern that is tried at the cursor.
#[derive(Debug)]
pub enum Rule {
    /// An expression that matches in linear time.
    Plain(regex::Regex),
    /// An expression with look-around or back references.
    Fancy(fancy_regex::Regex),
    /// A function that gives the same groups as the regular expression it replaces.
    Function(fn(&str) -> Option<Groups>),
}

/// Start and end of each group of a match; the first one is the whole match.
pub type Groups = Vec<Option<(usize, usize)>>;

impl Rule {
    /// Whether the rule applies at the start of `s`.
    pub fn is_match(&self, s: &str) -> bool {
        match self {
            Self::Plain(r) => r.is_match(s),
            Self::Fancy(r) => r.is_match(s).unwrap_or(false),
            Self::Function(f) => f(s).is_some(),
        }
    }

    /// The groups of the match at the start of `s`.
    pub fn captures(&self, s: &str) -> Option<Groups> {
        match self {
            Self::Plain(r) => r.captures(s).map(|caps| {
                (0..caps.len())
                    .map(|i| caps.get(i).map(|m| (m.start(), m.end())))
                    .collect()
            }),
            Self::Fancy(r) => r.captures(s).ok().flatten().map(|caps| {
                (0..r.captures_len())
                    .map(|i| caps.get(i).map(|m| (m.start(), m.end())))
                    .collect()
            }),
            Self::Function(f) => f(s),
        }
    }
}

/// Defines a rule for the `regex` crate, which takes linear time.
macro_rules! define_plain_rule {
    ($name:ident, $pattern:expr) => {
        pub static $name: LazyLock<Rule> = LazyLock::new(|| match regex::Regex::new($pattern) {
            Ok(r) => Rule::Plain(r),
            Err(e) => panic!("invalid inline rule {}: {}", stringify!($name), e),
        });
    };
}

/// Defines a rule that needs look-around or back references. These can backtrack: check new ones
/// with the example `lex_time`.
macro_rules! define_fancy_rule {
    ($name:ident, $pattern:expr) => {
        pub static $name: LazyLock<Rule> =
            LazyLock::new(|| match fancy_regex::Regex::new($pattern) {
                Ok(r) => Rule::Fancy(r),
                Err(e) => panic!("invalid inline rule {}: {}", stringify!($name), e),
            });
    };
}

// begin rules
define_plain_rule!(HR, r#"^(\*{3,}|-{3,}|_{3,})$"#);
define_plain_rule!(CODE_FENCE, r#"^(`{3,})([^`]*)$|^(~{3,})(.*)$"#);
define_plain_rule!(HEADER, r#"(^ {0,3}#{1,6}(\s+|$))"#);
define_fancy_rule!(
    REFERENCE_DEFINITION,
    r#"^( {0,3}\[)((?:\\.|[^\[\]\\]){1,999}?)(\\*)(\]:[ \t]*)(<?)([^\s>]+)(>?)(?:([ \t]+)(["'(]?)([^\n"'()]+)\9)?([ \t]*)$"#
);
define_plain_rule!(MULTIPLE_MATH, r#"^(\$\$)$"#);

// end rules
define_plain_rule!(TAIL_HEADER, r#"^(\s+#+)(\s*)$"#);

// commonmark
define_plain_rule!(HTML_ESCAPE, &format!("(?i)^{}", CHARACTER_REFERENCE));
define_fancy_rule!(SOFT_LINE_BREAK, r#"^[ \t]*(\n)(?!\n)[ \t]*"#);
define_fancy_rule!(
    HARD_LINE_BREAK,
    r#"^((?=[ \t]* {2}\n)[ \t]+|\\)(\n)(?!\n)( *)"#
);
define_plain_rule!(BACKLASH, &format!("^(\\\\)({})", ASCII_PUNCTUATION));

// gfm
define_fancy_rule!(EMOJI, r#"^(?:(:)([a-z_0-9+-]+)\1)"#);
define_plain_rule!(
    AUTO_LINK,
    r#"(?i)^<(?:([a-z][a-z0-9+.\-]{1,31}:[^ <>]*)|([A-Za-z0-9.!#$%&'*+/=?^`{|}~-]+@[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)*))>"#
);
define_fancy_rule!(
    AUTO_LINK_EXTENSION,
    r#"^(?:(www\.[a-z_-]+\.[a-z]{2,}(?![A-Za-z0-9_-])[^\s<]*)|((?:https?|ftp):\/\/(?:[a-z0-9\-._~]+\.[a-z]{2,}|[0-9.]+|localhost|\[[a-f0-9.:]+\])(?![A-Za-z0-9_-])[^\s<]*)|([A-Za-z0-9_.!#$%&'*+/=?^`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*))(?=[\s?!,:*~()<>]|\.(?![A-Za-z0-9_-])|$)"#
);

// extensions
define_fancy_rule!(
    INLINE_MATH,
    r#"^(?!\$(?!\$)(?:[^$\\]|\\.)*(?:\s\$|\$\d))(\$\$(?!\$)|\$(?=\S))((?:(?!\1)[^\\]|\\.)+)\1(?!\1)"#
);
define_plain_rule!(INLINE_MATH_GFM, r#"^(\$`)((?:[^`\\]|\\.)+)`\$"#);
define_plain_rule!(
    INLINE_MATH_SINGLE_BACKSLASH,
    r#"^(\\\()((?:[^\\]|\\[^)])+)\\\)"#
);
define_plain_rule!(
    DISPLAY_MATH_SINGLE_BACKSLASH,
    r#"^(\\\[)((?:[^\\]|\\[^\]])+)\\\]"#
);
define_fancy_rule!(
    INLINE_MATH_DOUBLE_BACKSLASH,
    r#"^(\\\\\()((?:(?!\\\\\))[\s\S])+)\\\\\)"#
);
define_fancy_rule!(
    DISPLAY_MATH_DOUBLE_BACKSLASH,
    r#"^(\\\\\[)((?:(?!\\\\\])[\s\S])+)\\\\\]"#
);
define_fancy_rule!(
    SUPERSCRIPT,
    r#"^(\^)((?:[^^\s]|(?<=\\)\1|(?<=\\) )+?)(?<!\\)\1(?!\1)"#
);
define_fancy_rule!(
    SUBSCRIPT,
    r#"^(~)((?:[^~\s]|(?<=\\)\1|(?<=\\) )+?)(?<!\\)\1(?!\1)"#
);
/// Highlights. Upstream uses `^(={2})(?=\S)([\s\S]*?\S)(\\*)\1`, whose backtracking takes
/// seconds on a long paragraph with many unclosed `==`.
pub static MARK: LazyLock<Rule> = LazyLock::new(|| Rule::Function(mark));

/// See [`MARK`].
fn mark(src: &str) -> Option<Groups> {
    let content = src.strip_prefix("==")?;
    if content.starts_with(char::is_whitespace) {
        return None;
    }
    let bytes = content.as_bytes();
    let mut from = 1;
    while let Some(found) = bytes.get(from..)?.windows(2).position(|w| w == b"==") {
        let close = from + found;
        let text = content[..close].trim_end_matches('\\').len();
        // The text ends as early as possible, but not empty and not in a space. With only
        // backslashes to choose from, the first one is part of it.
        let end = if text > 0 && !content[..text].ends_with(char::is_whitespace) {
            text
        } else {
            text + 1
        };
        if end <= close {
            let group = |start: usize, end: usize| Some((start + 2, end + 2));
            return Some(vec![
                Some((0, close + 4)),
                Some((0, 2)),
                group(0, end),
                group(end, close),
            ]);
        }
        from = close + 1;
    }
    None
}
define_fancy_rule!(FOOTNOTE_IDENTIFIER, r#"^(\[\^)([^^\[\]\s]+)(?<!\\)\]"#);

/// Inserted and deleted text in CriticMarkup-like braces.
pub static INLINE_DIFF: LazyLock<[Rule; 4]> = LazyLock::new(|| {
    [
        match fancy_regex::Regex::new(r#"^(?:(\{\+)(?!\s*\+\})([^\n]+?)\+\})"#) {
            Ok(r) => Rule::Fancy(r),
            Err(e) => panic!("invalid inline rule INLINE_DIFF_0: {}", e),
        },
        match fancy_regex::Regex::new(r#"^(?:(\[\+)(?!\s*\+\])([^\n]+?)\+\])"#) {
            Ok(r) => Rule::Fancy(r),
            Err(e) => panic!("invalid inline rule INLINE_DIFF_1: {}", e),
        },
        match fancy_regex::Regex::new(r#"^(?:(\{-)(?!\s*-\})([^\n]+?)-\})"#) {
            Ok(r) => Rule::Fancy(r),
            Err(e) => panic!("invalid inline rule INLINE_DIFF_2: {}", e),
        },
        match fancy_regex::Regex::new(r#"^(?:(\[-)(?!\s*-\])([^\n]+?)-\])"#) {
            Ok(r) => Rule::Fancy(r),
            Err(e) => panic!("invalid inline rule INLINE_DIFF_3: {}", e),
        },
    ]
});

/// A tag, comment, processing instruction, declaration or CDATA section.
pub static RAW_HTML_TOKEN: LazyLock<Rule> = LazyLock::new(|| {
    let html_space = r#"[ \t]*(?:(?:\r\n?|\n)[ \t]*)?"#;
    let html_tag_name = r#"[A-Za-z][A-Za-z0-9-]*"#;
    let html_attr_name = r#"[A-Za-z_:][A-Za-z0-9_.:-]*"#;
    let html_attr_value = r#"("[^"]*"|'[^']*'|[^ \t\r\n"'=<>`]+)"#;
    let html_attr = format!(
        r"(?=[ \t\r\n]){html_space}{html_attr_name}(?:{html_space}={html_space}{html_attr_value})?"
    );
    let pattern = format!(
        r"^(?:(<{tag_name}(?:{attr})*{space}/?>|</{tag_name}{space}>|<!--(?:>|->|[\s\S]*?-->)|<\?[\s\S]*?\?>|<![A-Za-z][^>]*>|<!\[CDATA\[[\s\S]*?\]\]>))",
        tag_name = html_tag_name,
        attr = html_attr,
        space = html_space
    );
    match fancy_regex::Regex::new(&pattern) {
        Ok(r) => Rule::Fancy(r),
        Err(e) => panic!("invalid inline rule RAW_HTML_TOKEN: {}", e),
    }
});

/// All rules by the names upstream gives them.
pub fn inline_rules() -> Vec<(&'static str, &'static Rule)> {
    vec![
        ("tail_header", &TAIL_HEADER),
        ("html_tag", &RAW_HTML_TOKEN),
        // TODO(P1-12 part C): html_tag
        ("backlash", &BACKLASH),
        ("emoji", &EMOJI),
        ("auto_link", &AUTO_LINK),
        ("auto_link_extension", &AUTO_LINK_EXTENSION),
        ("inline_math", &INLINE_MATH),
        ("inline_math_gfm", &INLINE_MATH_GFM),
        (
            "inline_math_single_backslash",
            &INLINE_MATH_SINGLE_BACKSLASH,
        ),
        (
            "display_math_single_backslash",
            &DISPLAY_MATH_SINGLE_BACKSLASH,
        ),
        (
            "inline_math_double_backslash",
            &INLINE_MATH_DOUBLE_BACKSLASH,
        ),
        (
            "display_math_double_backslash",
            &DISPLAY_MATH_DOUBLE_BACKSLASH,
        ),
        ("superscript", &SUPERSCRIPT),
        ("subscript", &SUBSCRIPT),
        ("mark", &MARK),
        ("inline_diff_0", &INLINE_DIFF[0]),
        ("inline_diff_1", &INLINE_DIFF[1]),
        ("inline_diff_2", &INLINE_DIFF[2]),
        ("inline_diff_3", &INLINE_DIFF[3]),
        ("footnote_identifier", &FOOTNOTE_IDENTIFIER),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_equals_the_expression_it_replaces() {
        let original = match fancy_regex::Regex::new(r"^(={2})(?=\S)([\s\S]*?\S)(\\*)\1") {
            Ok(regex) => Rule::Fancy(regex),
            Err(error) => panic!("{error}"),
        };
        // Every text of up to seven of these characters behind an opener.
        let letters = ["=", "a", " ", "\\", "\u{85}"];
        for length in 0..=7u32 {
            for number in 0..letters.len().pow(length) {
                let mut text = String::from("==");
                let mut rest = number;
                for _ in 0..length {
                    text.push_str(letters[rest % letters.len()]);
                    rest /= letters.len();
                }
                assert_eq!(mark(&text), original.captures(&text), "{text:?}");
            }
        }
    }

    #[test]
    fn rules_lazy_lock_force() {
        let _ = &*HR;
        let _ = &*CODE_FENCE;
        let _ = &*HEADER;
        let _ = &*REFERENCE_DEFINITION;
        let _ = &*MULTIPLE_MATH;
        let _ = &*TAIL_HEADER;
        let _ = &*HTML_ESCAPE;
        let _ = &*SOFT_LINE_BREAK;
        let _ = &*HARD_LINE_BREAK;
        let _ = &*BACKLASH;
        let _ = &*EMOJI;
        let _ = &*AUTO_LINK;
        let _ = &*AUTO_LINK_EXTENSION;
        let _ = &*INLINE_MATH;
        let _ = &*INLINE_MATH_GFM;
        let _ = &*INLINE_MATH_SINGLE_BACKSLASH;
        let _ = &*DISPLAY_MATH_SINGLE_BACKSLASH;
        let _ = &*INLINE_MATH_DOUBLE_BACKSLASH;
        let _ = &*DISPLAY_MATH_DOUBLE_BACKSLASH;
        let _ = &*SUPERSCRIPT;
        let _ = &*SUBSCRIPT;
        let _ = &*MARK;
        let _ = &*FOOTNOTE_IDENTIFIER;
        let _ = &*INLINE_DIFF;
    }

    #[test]
    fn rules_hr_match() {
        assert!(HR.is_match("***"));
        assert!(HR.is_match("---"));
    }
    #[test]
    fn rules_hr_non_match() {
        assert!(!HR.is_match("**"));
        assert!(!HR.is_match("* * *"));
    }

    #[test]
    fn rules_code_fence_match() {
        assert!(CODE_FENCE.is_match("```rust"));
        assert!(CODE_FENCE.is_match("~~~"));
    }
    #[test]
    fn rules_code_fence_non_match() {
        assert!(!CODE_FENCE.is_match("``"));
        assert!(!CODE_FENCE.is_match("~~"));
    }

    #[test]
    fn rules_header_match() {
        assert!(HEADER.is_match("# a"));
        assert!(HEADER.is_match("   ### x"));
    }
    #[test]
    fn rules_header_non_match() {
        assert!(!HEADER.is_match("####### x"));
        assert!(!HEADER.is_match("    # x"));
    }

    #[test]
    fn rules_reference_definition_match() {
        assert!(REFERENCE_DEFINITION.is_match("[label]: https://example.com"));
        assert!(REFERENCE_DEFINITION.is_match("[a]: <url> \"title\""));
    }
    #[test]
    fn rules_reference_definition_non_match() {
        assert!(!REFERENCE_DEFINITION.is_match("[]: url"));
        let long_label = format!("[{}]: url", "a".repeat(1000));
        assert!(!REFERENCE_DEFINITION.is_match(&long_label));
    }

    #[test]
    fn rules_multiple_math_match() {
        assert!(MULTIPLE_MATH.is_match("$$"));
    }
    #[test]
    fn rules_multiple_math_non_match() {
        assert!(!MULTIPLE_MATH.is_match("$"));
        assert!(!MULTIPLE_MATH.is_match("$$$"));
    }

    #[test]
    fn rules_tail_header_match() {
        assert!(TAIL_HEADER.is_match("  ##  "));
    }
    #[test]
    fn rules_tail_header_non_match() {
        assert!(!TAIL_HEADER.is_match("#"));
        assert!(!TAIL_HEADER.is_match("## text"));
    }

    #[test]
    fn rules_html_escape_match() {
        assert!(HTML_ESCAPE.is_match("&amp;"));
        assert!(HTML_ESCAPE.is_match("&#65;"));
    }
    #[test]
    fn rules_html_escape_non_match() {
        assert!(!HTML_ESCAPE.is_match("amp;"));
        assert!(!HTML_ESCAPE.is_match("& "));
    }

    #[test]
    fn rules_soft_line_break_match() {
        assert!(SOFT_LINE_BREAK.is_match("  \n  "));
    }
    #[test]
    fn rules_soft_line_break_non_match() {
        assert!(!SOFT_LINE_BREAK.is_match("\n\n"));
        assert!(!SOFT_LINE_BREAK.is_match("   "));
    }

    #[test]
    fn rules_hard_line_break_match() {
        assert!(HARD_LINE_BREAK.is_match("  \n"));
        assert!(HARD_LINE_BREAK.is_match("\\\n"));
    }
    #[test]
    fn rules_hard_line_break_non_match() {
        assert!(!HARD_LINE_BREAK.is_match("\n\n"));
        assert!(!HARD_LINE_BREAK.is_match("   "));
    }

    #[test]
    fn rules_backlash_match() {
        assert!(BACKLASH.is_match("\\*"));
        assert!(BACKLASH.is_match("\\_"));
    }
    #[test]
    fn rules_backlash_non_match() {
        assert!(!BACKLASH.is_match("*"));
        assert!(!BACKLASH.is_match("\\a"));
    }

    #[test]
    fn rules_emoji_match() {
        assert!(EMOJI.is_match(":smile:"));
        assert!(EMOJI.is_match(":rocket:"));
        assert!(EMOJI.is_match(":123:")); // digits are allowed
    }
    #[test]
    fn rules_emoji_non_match() {
        assert!(!EMOJI.is_match("::"));
        assert!(!EMOJI.is_match(":abc def:"));
    }

    #[test]
    fn rules_auto_link_match() {
        assert!(AUTO_LINK.is_match("<https://example.com>"));
        assert!(AUTO_LINK.is_match("<user@example.com>"));
    }
    #[test]
    fn rules_auto_link_non_match() {
        assert!(!AUTO_LINK.is_match("https://example.com"));
        assert!(!AUTO_LINK.is_match("< >"));
    }

    #[test]
    fn rules_auto_link_extension_match() {
        assert!(AUTO_LINK_EXTENSION.is_match("www.example.com"));
        assert!(AUTO_LINK_EXTENSION.is_match("https://example.com"));
    }
    #[test]
    fn rules_auto_link_extension_non_match() {
        assert!(!AUTO_LINK_EXTENSION.is_match("example.com"));
        assert!(!AUTO_LINK_EXTENSION.is_match("http://x"));
    }

    #[test]
    fn rules_inline_math_match() {
        assert!(INLINE_MATH.is_match("$a$"));
        assert!(INLINE_MATH.is_match("$$a$ b$$"));
    }
    #[test]
    fn rules_inline_math_non_match() {
        assert!(!INLINE_MATH.is_match("$ a$"));
        assert!(!INLINE_MATH.is_match("$a $"));
    }

    #[test]
    fn rules_inline_math_gfm_match() {
        assert!(INLINE_MATH_GFM.is_match("$`a`$"));
    }
    #[test]
    fn rules_inline_math_gfm_non_match() {
        assert!(!INLINE_MATH_GFM.is_match("$ a $"));
        assert!(!INLINE_MATH_GFM.is_match("$`a$b$"));
    }

    #[test]
    fn rules_inline_math_single_backslash_match() {
        assert!(INLINE_MATH_SINGLE_BACKSLASH.is_match("\\(a\\)"));
    }
    #[test]
    fn rules_inline_math_single_backslash_non_match() {
        assert!(!INLINE_MATH_SINGLE_BACKSLASH.is_match("\\(a")); // missing closer
    }

    #[test]
    fn rules_display_math_single_backslash_match() {
        assert!(DISPLAY_MATH_SINGLE_BACKSLASH.is_match("\\[a\\]"));
    }
    #[test]
    fn rules_display_math_single_backslash_non_match() {
        assert!(!DISPLAY_MATH_SINGLE_BACKSLASH.is_match("\\[a")); // missing closer
    }

    #[test]
    fn rules_inline_math_double_backslash_match() {
        assert!(INLINE_MATH_DOUBLE_BACKSLASH.is_match("\\\\(a\\\\)"));
    }
    #[test]
    fn rules_inline_math_double_backslash_non_match() {
        assert!(!INLINE_MATH_DOUBLE_BACKSLASH.is_match("\\\\(a")); // missing closer
    }

    #[test]
    fn rules_display_math_double_backslash_match() {
        assert!(DISPLAY_MATH_DOUBLE_BACKSLASH.is_match("\\\\[a\\\\]"));
    }
    #[test]
    fn rules_display_math_double_backslash_non_match() {
        assert!(!DISPLAY_MATH_DOUBLE_BACKSLASH.is_match("\\\\[a")); // missing closer
    }

    #[test]
    fn rules_superscript_match() {
        assert!(SUPERSCRIPT.is_match("^a^"));
    }
    #[test]
    fn rules_superscript_non_match() {
        assert!(!SUPERSCRIPT.is_match("^^"));
        assert!(!SUPERSCRIPT.is_match("^a b^")); // space excluded by pattern
    }

    #[test]
    fn rules_subscript_match() {
        assert!(SUBSCRIPT.is_match("~a~"));
    }
    #[test]
    fn rules_subscript_non_match() {
        assert!(!SUBSCRIPT.is_match("~~"));
        assert!(!SUBSCRIPT.is_match("~a b~")); // space excluded by pattern
    }

    #[test]
    fn rules_mark_match() {
        assert!(MARK.is_match("==a=="));
    }
    #[test]
    fn rules_mark_non_match() {
        assert!(!MARK.is_match("=a="));
        assert!(!MARK.is_match("== a ==")); // space after == fails lookahead
    }

    #[test]
    fn rules_footnote_identifier_match() {
        assert!(FOOTNOTE_IDENTIFIER.is_match("[^1]"));
        assert!(FOOTNOTE_IDENTIFIER.is_match("[^abc]"));
    }
    #[test]
    fn rules_footnote_identifier_non_match() {
        assert!(!FOOTNOTE_IDENTIFIER.is_match("[^ ]"));
        assert!(!FOOTNOTE_IDENTIFIER.is_match("[^a b]"));
    }

    #[test]
    fn rules_inline_diff_match() {
        assert!(INLINE_DIFF[0].is_match("{++a++}"));
        assert!(INLINE_DIFF[1].is_match("[+a+]"));
    }
    #[test]
    fn rules_inline_diff_non_match() {
        assert!(!INLINE_DIFF[0].is_match("{+ +}"));
        assert!(!INLINE_DIFF[2].is_match("{- -}"));
    }

    #[test]
    fn rules_raw_html_token_match() {
        assert!(RAW_HTML_TOKEN.is_match("<a>"));
        assert!(RAW_HTML_TOKEN.is_match("</a>"));
        assert!(RAW_HTML_TOKEN.is_match("<!-- c -->"));
        assert!(RAW_HTML_TOKEN.is_match("<br/>"));
        assert!(RAW_HTML_TOKEN.is_match(r#"<a href="x">"#));
    }

    #[test]
    fn rules_raw_html_token_non_match() {
        assert!(!RAW_HTML_TOKEN.is_match("< a>"));
        assert!(!RAW_HTML_TOKEN.is_match(r#"<a h*#ref="hi">"#));
        assert!(!RAW_HTML_TOKEN.is_match("<bar/ >"));
        assert!(!RAW_HTML_TOKEN.is_match("<a\n\nhref=\"x\">"));
    }
}
