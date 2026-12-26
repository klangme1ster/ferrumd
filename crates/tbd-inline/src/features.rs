// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/features.ts (MIT).

/// The syntax extensions that are switched on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineFeatures {
    /// Emphasis next to Chinese, Japanese and Korean characters without spaces.
    pub cjk_emphasis: bool,
    /// `^a^` and `~a~`.
    pub super_sub_script: bool,
    /// `[^a]`.
    pub footnote: bool,
    /// `$a$`.
    pub tex_math_dollars: bool,
    /// The form GitHub knows: a dollar sign and a backtick on each side.
    pub tex_math_gfm: bool,
    /// `\(a\)` and `\[a\]`.
    pub tex_math_single_backslash: bool,
    /// `\\(a\\)` and `\\[a\\]`.
    pub tex_math_double_backslash: bool,
    /// `==a==`.
    pub highlight_syntax: bool,
    pub inline_diff: bool,
}

impl Default for InlineFeatures {
    fn default() -> Self {
        Self {
            cjk_emphasis: true,
            super_sub_script: true,
            footnote: false,
            tex_math_dollars: true,
            tex_math_gfm: false,
            tex_math_single_backslash: false,
            tex_math_double_backslash: false,
            highlight_syntax: false,
            inline_diff: false,
        }
    }
}

/// Changes to the default features; `None` keeps the default.
#[derive(Default)]
pub struct InlineFeaturesOverride {
    pub cjk_emphasis: Option<bool>,
    pub super_sub_script: Option<bool>,
    pub footnote: Option<bool>,
    pub tex_math_dollars: Option<bool>,
    pub tex_math_gfm: Option<bool>,
    pub tex_math_single_backslash: Option<bool>,
    pub tex_math_double_backslash: Option<bool>,
    pub highlight_syntax: Option<bool>,
    pub inline_diff: Option<bool>,
}

/// The default features with these changes.
pub fn resolve_inline_features(o: &InlineFeaturesOverride) -> InlineFeatures {
    let mut f = InlineFeatures::default();
    if let Some(v) = o.cjk_emphasis {
        f.cjk_emphasis = v;
    }
    if let Some(v) = o.super_sub_script {
        f.super_sub_script = v;
    }
    if let Some(v) = o.footnote {
        f.footnote = v;
    }
    if let Some(v) = o.tex_math_dollars {
        f.tex_math_dollars = v;
    }
    if let Some(v) = o.tex_math_gfm {
        f.tex_math_gfm = v;
    }
    if let Some(v) = o.tex_math_single_backslash {
        f.tex_math_single_backslash = v;
    }
    if let Some(v) = o.tex_math_double_backslash {
        f.tex_math_double_backslash = v;
    }
    if let Some(v) = o.highlight_syntax {
        f.highlight_syntax = v;
    }
    if let Some(v) = o.inline_diff {
        f.inline_diff = v;
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_defaults() {
        let f = InlineFeatures::default();
        assert!(f.cjk_emphasis);
        assert!(f.super_sub_script);
        assert!(!f.footnote);
        assert!(f.tex_math_dollars);
        assert!(!f.tex_math_gfm);
        assert!(!f.tex_math_single_backslash);
        assert!(!f.tex_math_double_backslash);
        assert!(!f.highlight_syntax);
        assert!(!f.inline_diff);
    }

    #[test]
    fn features_override_one_field() {
        let o = InlineFeaturesOverride {
            footnote: Some(true),
            ..Default::default()
        };
        let f = resolve_inline_features(&o);
        assert!(f.footnote);
        assert!(f.cjk_emphasis); // upstream default stays true
    }
}
