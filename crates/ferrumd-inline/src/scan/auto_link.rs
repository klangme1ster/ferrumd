// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/autoLink.ts (MIT).

use crate::rules::Rule;
use crate::scan::match_at::{Match, match_at};

/// Characters that may stand before a bare address.
const AUTO_LINK_BOUNDARY: &str = r#"[* _~("#;

/// Cuts off punctuation that belongs to the sentence and not to the address.
pub fn trim_auto_link_extent(raw: &str) -> String {
    let mut end = raw.len();
    if let Some(lt) = raw.find('<') {
        end = lt;
    }

    let mut excess_closing_parens: Option<i32> = None;
    let mut changed = true;
    while changed && end > 0 {
        changed = false;
        let c = raw.as_bytes()[end - 1] as char;

        if "?!.,:*_~".contains(c) {
            end -= 1;
            changed = true;
        } else if c == ')' {
            if excess_closing_parens.is_none() {
                let mut count = 0i32;
                for &b in raw.as_bytes().iter().take(end) {
                    if b == b'(' {
                        count -= 1;
                    } else if b == b')' {
                        count += 1;
                    }
                }
                excess_closing_parens = Some(count);
            }
            if let Some(count) = excess_closing_parens
                && count > 0
            {
                end -= 1;
                excess_closing_parens = Some(count - 1);
                changed = true;
            }
        } else if c == ';' {
            // entityStart may be -1 in the TS (no room before the `;`): use a signed index.
            let mut entity_start = end as isize - 2;
            while entity_start >= 0 && raw.as_bytes()[entity_start as usize].is_ascii_alphanumeric()
            {
                entity_start -= 1;
            }
            if entity_start >= 0
                && (entity_start as usize) < end - 2
                && raw.as_bytes()[entity_start as usize] == b'&'
            {
                let entity_start = entity_start as usize;
                end = entity_start;
                changed = true;
            }
        }
    }

    raw[..end].to_string()
}

/// A cheap test that saves most positions the regular expression.
fn may_start_auto_link(rest: &str) -> bool {
    if ["www.", "http", "ftp:"].iter().any(|p| rest.starts_with(p)) {
        return true;
    }
    let local_part = rest
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || b"_.!#$%&'*+/=?^`{|}~-".contains(b))
        .count();
    local_part > 0 && rest.as_bytes().get(local_part) == Some(&b'@')
}

/// Matches a bare address at `index`; there are none inside links (`top` is false).
pub fn match_extended_auto_link(rule: &Rule, src: &str, index: usize, top: bool) -> Option<Match> {
    if !top || (index > 0 && !AUTO_LINK_BOUNDARY.contains(src.as_bytes()[index - 1] as char)) {
        return None;
    }

    // Cheap test for the three possible starts. A failing run of the backtracking engine
    // costs time proportional to the rest of the text, which made long paragraphs quadratic.
    if !may_start_auto_link(src.get(index..)?) {
        return None;
    }

    let to = match_at(rule, src, index)?;
    if to.group(3, src).is_some() {
        return Some(to);
    }

    let trimmed = trim_auto_link_extent(to.group(0, src)?);
    if trimmed.len() != to.group(0, src)?.len() {
        let mut new_groups = to.groups.clone();
        if let Some((s, _)) = new_groups[0] {
            new_groups[0] = Some((s, s + trimmed.len()));
        }
        for i in [1, 2] {
            if let Some((s, _)) = new_groups[i] {
                new_groups[i] = Some((s, s + trimmed.len()));
            }
        }
        return Some(Match { groups: new_groups });
    }

    Some(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_auto_link_extent_trailing_punctuation() {
        assert_eq!(
            trim_auto_link_extent("http://some.domain.name/path/to/resource:"),
            "http://some.domain.name/path/to/resource"
        );
        assert_eq!(
            trim_auto_link_extent("https://example.com/a/b."),
            "https://example.com/a/b"
        );
        assert_eq!(
            trim_auto_link_extent("https://example.com/a:b:c!"),
            "https://example.com/a:b:c"
        );
        assert_eq!(
            trim_auto_link_extent("https://example.com/a/b end"),
            "https://example.com/a/b end"
        ); // space stops \S+
    }

    #[test]
    fn trim_auto_link_extent_parens() {
        assert_eq!(
            trim_auto_link_extent("https://en.wikipedia.org/wiki/Foo_(bar))"),
            "https://en.wikipedia.org/wiki/Foo_(bar)"
        );
        assert_eq!(
            trim_auto_link_extent("https://example.com/foo(bar)"),
            "https://example.com/foo(bar)"
        );
    }

    #[test]
    fn trim_auto_link_extent_entity() {
        assert_eq!(
            trim_auto_link_extent("https://example.com/foo?bar=1&amp;"),
            "https://example.com/foo?bar=1"
        );
        assert_eq!(
            trim_auto_link_extent("https://example.com/a;b;"),
            "https://example.com/a;b;"
        );
    }

    #[test]
    fn trim_auto_link_extent_lt_and_interleaved() {
        assert_eq!(
            trim_auto_link_extent("https://example.com/a<b"),
            "https://example.com/a"
        );
        assert_eq!(
            trim_auto_link_extent("https://example.com/path)."),
            "https://example.com/path"
        );
    }

    #[test]
    fn match_extended_auto_link_boundary() {
        let rule = &crate::rules::AUTO_LINK_EXTENSION;

        // Boundary char before index 2 is 'a' (space at 1), so it matches
        let m = match_extended_auto_link(rule, "a www.example.com", 2, true);
        assert!(m.is_some());

        // No boundary char before index 1 ('w'), so it does not match
        let m = match_extended_auto_link(rule, "awww.example.com", 1, true);
        assert!(m.is_none());
    }
}
