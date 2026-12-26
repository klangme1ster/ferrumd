// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/matchAt.ts (MIT).

use crate::rules::Rule;

/// The groups of a match; the first one is the whole match.
pub struct Match {
    pub groups: Vec<Option<(usize, usize)>>,
}

impl Match {
    /// Where the match starts.
    pub fn start(&self) -> Option<usize> {
        self.groups[0].map(|(s, _)| s)
    }

    /// Where the match ends.
    pub fn end(&self) -> Option<usize> {
        self.groups[0].map(|(_, e)| e)
    }

    /// Bytes in the match.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> Option<usize> {
        self.end().zip(self.start()).map(|(e, s)| e - s)
    }

    /// The text of a group.
    pub fn group<'s>(&self, i: usize, src: &'s str) -> Option<&'s str> {
        self.groups
            .get(i)
            .and_then(|g| g.and_then(|(s, e)| src.get(s..e)))
    }
}

/// Applies a rule at `index`; the offsets of the result refer to `src`.
pub fn match_at(rule: &Rule, src: &str, index: usize) -> Option<Match> {
    if !src.is_char_boundary(index) {
        return None;
    }
    let slice = &src[index..];
    let caps = rule.captures(slice)?;
    let shifted: Vec<Option<(usize, usize)>> = caps
        .into_iter()
        .map(|opt| opt.map(|(s, e)| (s + index, e + index)))
        .collect();
    Some(Match { groups: shifted })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{HARD_LINE_BREAK, SOFT_LINE_BREAK};

    #[test]
    fn match_at_basic() {
        let m = match_at(&SOFT_LINE_BREAK, "  \n  ", 0).expect("should match");
        assert_eq!(m.start(), Some(0));
        assert_eq!(m.end(), Some(5));
        assert_eq!(m.len(), Some(5));
    }

    #[test]
    fn match_at_shifted_spans() {
        let m = match_at(&HARD_LINE_BREAK, "xx  \n", 2).expect("should match");
        assert_eq!(m.start(), Some(2));
        assert_eq!(m.end(), Some(5));
        assert_eq!(m.len(), Some(3));
    }

    #[test]
    fn match_at_non_char_boundary() {
        let m = match_at(&SOFT_LINE_BREAK, "é\n", 1); // 1 is inside 'é'
        assert!(m.is_none());
    }
}
