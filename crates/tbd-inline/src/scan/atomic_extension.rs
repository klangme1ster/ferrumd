// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/atomicExtension.ts (MIT).

use super::match_at::{Match, match_at};
use crate::features::InlineFeatures;
use crate::rules::{self, Rule};

/// Extensions whose content is not parsed any further.
pub enum AtomicRule {
    InlineMathDoubleBackslash,
    DisplayMathDoubleBackslash,
    InlineMathSingleBackslash,
    DisplayMathSingleBackslash,
    InlineMathGfm,
    InlineMath,
    InlineDiff,
    FootnoteIdentifier,
    Superscript,
    Subscript,
}

/// Whether the features include a rule at this position.
fn enabled(rule: &AtomicRule, options: &InlineFeatures, position: usize) -> bool {
    match rule {
        AtomicRule::InlineMathGfm => options.tex_math_gfm,
        AtomicRule::InlineMath => options.tex_math_dollars,
        AtomicRule::InlineDiff => options.inline_diff,
        AtomicRule::FootnoteIdentifier => options.footnote && position > 0,
        AtomicRule::Superscript | AtomicRule::Subscript => options.super_sub_script,
        AtomicRule::InlineMathDoubleBackslash | AtomicRule::DisplayMathDoubleBackslash => {
            options.tex_math_double_backslash
        }
        AtomicRule::InlineMathSingleBackslash | AtomicRule::DisplayMathSingleBackslash => {
            options.tex_math_single_backslash
        }
    }
}

/// Matches one extension at `index`.
pub fn match_extension(
    rule: &AtomicRule,
    source: &str,
    index: usize,
    features: &InlineFeatures,
    offset: usize,
) -> Option<Match> {
    if !enabled(rule, features, index + offset) {
        return None;
    }
    let rules: Vec<&Rule> = match rule {
        AtomicRule::InlineMathDoubleBackslash => vec![&rules::INLINE_MATH_DOUBLE_BACKSLASH],
        AtomicRule::DisplayMathDoubleBackslash => vec![&rules::DISPLAY_MATH_DOUBLE_BACKSLASH],
        AtomicRule::InlineMathSingleBackslash => vec![&rules::INLINE_MATH_SINGLE_BACKSLASH],
        AtomicRule::DisplayMathSingleBackslash => vec![&rules::DISPLAY_MATH_SINGLE_BACKSLASH],
        AtomicRule::InlineMathGfm => vec![&rules::INLINE_MATH_GFM],
        AtomicRule::InlineMath => vec![&rules::INLINE_MATH],
        AtomicRule::InlineDiff => rules::INLINE_DIFF.iter().collect(),
        AtomicRule::FootnoteIdentifier => vec![&rules::FOOTNOTE_IDENTIFIER],
        AtomicRule::Superscript => vec![&rules::SUPERSCRIPT],
        AtomicRule::Subscript => vec![&rules::SUBSCRIPT],
    };

    for r in rules {
        if let Some(m) = match_at(r, source, index) {
            let group3_len = m
                .groups
                .get(3)
                .and_then(|g| g.map(|(s, e)| e - s))
                .unwrap_or(0);
            if group3_len % 2 == 0 {
                return Some(m);
            }
        }
    }
    None
}

/// The extensions that can start with a character.
fn candidates(char: char) -> &'static [AtomicRule] {
    match char {
        '\\' => &[
            AtomicRule::InlineMathDoubleBackslash,
            AtomicRule::DisplayMathDoubleBackslash,
            AtomicRule::InlineMathSingleBackslash,
            AtomicRule::DisplayMathSingleBackslash,
        ],
        '$' => &[AtomicRule::InlineMathGfm, AtomicRule::InlineMath],
        '[' => &[AtomicRule::FootnoteIdentifier, AtomicRule::InlineDiff],
        '{' => &[AtomicRule::InlineDiff],
        '^' => &[AtomicRule::Superscript],
        '~' => &[AtomicRule::Subscript],
        _ => &[],
    }
}

/// The length of the extension at `index`, zero if there is none.
pub fn atomic_extension_length(
    source: &str,
    index: usize,
    features: &InlineFeatures,
    offset: usize,
) -> usize {
    let char = source.get(index..index + 1).and_then(|s| s.chars().next());
    if let Some(c) = char {
        for rule in candidates(c) {
            if let Some(m) = match_extension(rule, source, index, features, offset) {
                return m.len().unwrap_or(0);
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::{InlineFeatures, InlineFeaturesOverride};

    #[test]
    fn atomic_extension_inline_math_default() {
        let features = InlineFeatures::default();
        let m = match_extension(&AtomicRule::InlineMath, "$a$", 0, &features, 0);
        assert!(m.is_some());
    }

    #[test]
    fn atomic_extension_inline_math_disabled() {
        let o = InlineFeaturesOverride {
            tex_math_dollars: Some(false),
            ..Default::default()
        };
        let features = crate::features::resolve_inline_features(&o);
        let m = match_extension(&AtomicRule::InlineMath, "$a$", 0, &features, 0);
        assert!(m.is_none());
    }

    #[test]
    fn atomic_extension_superscript_enabled() {
        let features = InlineFeatures::default();
        let m = match_extension(&AtomicRule::Superscript, "^a^", 0, &features, 0);
        assert!(m.is_some());
    }

    #[test]
    fn atomic_extension_superscript_disabled() {
        let o = InlineFeaturesOverride {
            super_sub_script: Some(false),
            ..Default::default()
        };
        let features = crate::features::resolve_inline_features(&o);
        let m = match_extension(&AtomicRule::Superscript, "^a^", 0, &features, 0);
        assert!(m.is_none());
    }
}
