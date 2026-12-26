use crate::features::InlineFeatures;
use crate::profiles::BlockProfile;
use crate::refs::{ParsedReferenceDefinition, parse_reference_definition};
use crate::rules::{CODE_FENCE, HEADER, HR, MULTIPLE_MATH, Rule};

/// Kinds of markers at the start of a block.
#[derive(Debug, Clone, PartialEq)]
pub enum BeginRuleKind {
    Header,
    Hr,
    CodeFence,
    MultipleMath,
}

impl BeginRuleKind {
    /// The name upstream uses.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Hr => "hr",
            Self::CodeFence => "code_fence",
            Self::MultipleMath => "multiple_math",
        }
    }
}

/// What was found at the start of a block.
#[derive(Debug, Clone, PartialEq)]
pub enum PrefixMatch {
    Begin {
        kind: BeginRuleKind,
        raw: String,
        marker: String,
        content: String,
        backlash: String,
    },
    ReferenceDefinition(ParsedReferenceDefinition),
}

/// The groups of a rule.
fn get_captures(rule: &Rule, s: &str) -> Option<Vec<Option<(usize, usize)>>> {
    rule.captures(s)
}

/// Finds the marker at the start of a block, if its kind can have one.
pub fn match_prefix(
    source: &str,
    profile: &BlockProfile,
    features: &InlineFeatures,
) -> Option<PrefixMatch> {
    for rule_name in profile.prefix_rules {
        if *rule_name == "multiple_math" && !features.tex_math_dollars {
            continue;
        }

        let caps = match *rule_name {
            "header" => get_captures(&HEADER, source),
            "hr" => get_captures(&HR, source),
            "code_fence" => get_captures(&CODE_FENCE, source),
            "multiple_math" => get_captures(&MULTIPLE_MATH, source),
            _ => continue,
        };

        let Some(caps) = caps else {
            continue;
        };
        let get_opt = |idx: usize| -> Option<String> {
            caps.get(idx)
                .and_then(|g| *g)
                .map(|(s, e)| source[s..e].to_string())
        };

        if *rule_name == "code_fence" {
            let marker = get_opt(1).or_else(|| get_opt(3)).unwrap_or_default();
            let content = get_opt(2).or_else(|| get_opt(4)).unwrap_or_default();
            return Some(PrefixMatch::Begin {
                kind: BeginRuleKind::CodeFence,
                raw: get_opt(0).unwrap_or_default(),
                marker,
                content,
                backlash: String::new(),
            });
        }

        let kind = match *rule_name {
            "header" => BeginRuleKind::Header,
            "hr" => BeginRuleKind::Hr,
            "multiple_math" => BeginRuleKind::MultipleMath,
            _ => continue,
        };

        return Some(PrefixMatch::Begin {
            kind,
            raw: get_opt(0).unwrap_or_default(),
            marker: get_opt(1).unwrap_or_default(),
            content: get_opt(2).unwrap_or_default(),
            backlash: get_opt(3).unwrap_or_default(),
        });
    }

    if profile.reference_definitions
        && let Some(def) = parse_reference_definition(source)
    {
        // isLengthEven(definition.backlash) -> byte length even
        if def.backlash.len() % 2 == 0 {
            return Some(PrefixMatch::ReferenceDefinition(def));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::{InlineFeatures, InlineFeaturesOverride, resolve_inline_features};
    use crate::profiles::{InlineProfile, block_profile};

    #[test]
    fn prefix_header() {
        let profile = block_profile(InlineProfile::Paragraph);
        let features = InlineFeatures::default();
        if let Some(PrefixMatch::Begin {
            kind,
            marker,
            content,
            backlash,
            ..
        }) = match_prefix("# heading", &profile, &features)
        {
            assert_eq!(kind, BeginRuleKind::Header);
            assert_eq!(marker, "# ");
            // group 2 of the header rule is the whitespace after the hashes
            assert_eq!(content, " ");
            assert_eq!(backlash, "");
        } else {
            panic!("Expected Header match");
        }
    }

    #[test]
    fn prefix_hr() {
        let profile = block_profile(InlineProfile::Paragraph);
        let features = InlineFeatures::default();
        if let Some(PrefixMatch::Begin { kind, .. }) = match_prefix("---", &profile, &features) {
            assert_eq!(kind, BeginRuleKind::Hr);
        } else {
            panic!("Expected Hr match");
        }
    }

    #[test]
    fn prefix_code_fence_backtick() {
        let profile = block_profile(InlineProfile::Paragraph);
        let features = InlineFeatures::default();
        if let Some(PrefixMatch::Begin {
            kind,
            marker,
            content,
            backlash,
            ..
        }) = match_prefix("```rust", &profile, &features)
        {
            assert_eq!(kind, BeginRuleKind::CodeFence);
            assert_eq!(marker, "```");
            assert_eq!(content, "rust");
            assert_eq!(backlash, "");
        } else {
            panic!("Expected CodeFence match");
        }
    }

    #[test]
    fn prefix_code_fence_tilde() {
        let profile = block_profile(InlineProfile::Paragraph);
        let features = InlineFeatures::default();
        if let Some(PrefixMatch::Begin {
            kind,
            marker,
            content,
            backlash,
            ..
        }) = match_prefix("~~~ a", &profile, &features)
        {
            assert_eq!(kind, BeginRuleKind::CodeFence);
            assert_eq!(marker, "~~~");
            assert_eq!(content, " a");
            assert_eq!(backlash, "");
        } else {
            panic!("Expected CodeFence match");
        }
    }

    #[test]
    fn prefix_multiple_math() {
        let profile = block_profile(InlineProfile::Paragraph);
        let features = InlineFeatures::default();
        if let Some(PrefixMatch::Begin { kind, .. }) = match_prefix("$$", &profile, &features) {
            assert_eq!(kind, BeginRuleKind::MultipleMath);
        } else {
            panic!("Expected MultipleMath match");
        }
    }

    #[test]
    fn prefix_multiple_math_disabled() {
        let profile = block_profile(InlineProfile::Paragraph);
        let features = resolve_inline_features(&InlineFeaturesOverride {
            tex_math_dollars: Some(false),
            ..Default::default()
        });
        assert!(match_prefix("$$", &profile, &features).is_none());
    }

    #[test]
    fn prefix_reference_definition() {
        let profile = block_profile(InlineProfile::Paragraph);
        let features = InlineFeatures::default();
        if let Some(PrefixMatch::ReferenceDefinition(def)) =
            match_prefix("[foo]: /url \"t\"", &profile, &features)
        {
            assert_eq!(def.label, "foo");
        } else {
            panic!("Expected ReferenceDefinition match");
        }
    }

    #[test]
    fn prefix_inline_profile_no_reference() {
        let profile = block_profile(InlineProfile::Inline);
        let features = InlineFeatures::default();
        assert!(match_prefix("[foo]: /url \"t\"", &profile, &features).is_none());
    }

    #[test]
    fn prefix_reference_definition_odd_backslash() {
        let profile = block_profile(InlineProfile::Paragraph);
        let features = InlineFeatures::default();
        // Odd number of backslashes at end of label makes it invalid per isLengthEven check
        assert!(match_prefix("[foo\\]: /url", &profile, &features).is_none());
    }
}
