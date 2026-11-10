// Ported from marktext/marktext@a520bef packages/muya/src/utils/slug.ts (MIT).

use regex::Regex;
use std::sync::LazyLock;

static SLUG_REMOVAL_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"[^\p{L}\p{M}\p{N}\p{Pc}\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}-]").ok()
});

static SLUG_WHITESPACE_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"[\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}]").ok()
});

fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

pub fn generate_github_slug(text: &str) -> String {
    let trimmed = text.trim_matches(is_js_whitespace);
    let lowercased = trimmed.to_lowercase();

    let step1 = if let Some(re) = SLUG_REMOVAL_RE.as_ref() {
        re.replace_all(&lowercased, "").into_owned()
    } else {
        lowercased
    };

    let step2 = if let Some(re) = SLUG_WHITESPACE_RE.as_ref() {
        re.replace_all(&step1, "-").into_owned()
    } else {
        step1
    };

    regex::Regex::new(r"-+")
        .map(|re| re.replace_all(&step2, "-").into_owned())
        .unwrap_or(step2)
}

pub fn unique_slugs(slugs: &[String]) -> Vec<String> {
    let mut result = Vec::with_capacity(slugs.len());
    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    for slug in slugs {
        let mut n = *counts.get(slug).unwrap_or(&0);
        loop {
            let candidate = if n == 0 {
                slug.clone()
            } else {
                format!("{}-{}", slug, n)
            };
            if !used.contains(&candidate) {
                used.insert(candidate.clone());
                result.push(candidate);
                counts.insert(slug.clone(), n + 1);
                break;
            }
            n += 1;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_hello_world() {
        assert_eq!(generate_github_slug("Hello World"), "hello-world");
    }

    #[test]
    fn slug_spaces_and_dashes() {
        assert_eq!(generate_github_slug("  A  --  B  "), "a-b");
    }

    #[test]
    fn slug_cjk() {
        assert_eq!(generate_github_slug("你好 世界"), "你好-世界");
    }

    #[test]
    fn slug_accents() {
        assert_eq!(generate_github_slug("Café Crème"), "café-crème");
    }

    #[test]
    fn slug_punctuation() {
        assert_eq!(generate_github_slug("What's new?"), "whats-new");
    }

    #[test]
    fn slug_underscore() {
        assert_eq!(generate_github_slug("snake_case"), "snake_case");
    }

    #[test]
    fn slug_emoji() {
        assert_eq!(generate_github_slug("Party 🎉 time"), "party-time");
    }

    #[test]
    fn slug_unique_slugs_basic() {
        let slugs = vec!["a".into(), "a".into(), "b".into(), "a".into()];
        assert_eq!(unique_slugs(&slugs), vec!["a", "a-1", "b", "a-2"]);
    }

    #[test]
    fn slug_unique_slugs_collision_with_generated() {
        let slugs = vec!["a".into(), "a-1".into(), "a".into()];
        assert_eq!(unique_slugs(&slugs), vec!["a", "a-1", "a-2"]);
    }
}
