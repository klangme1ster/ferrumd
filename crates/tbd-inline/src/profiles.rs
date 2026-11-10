// Ported from marktext/marktext@a520bef packages/muya/src/inline/parser/profiles.ts (MIT).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineProfile {
    Paragraph,
    AtxHeading,
    SetextHeading,
    TableCell,
    ThematicBreak,
    Inline,
}

impl InlineProfile {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Paragraph => "paragraph",
            Self::AtxHeading => "atx-heading",
            Self::SetextHeading => "setext-heading",
            Self::TableCell => "table-cell",
            Self::ThematicBreak => "thematic-break",
            Self::Inline => "inline",
        }
    }
}

pub struct BlockProfile {
    pub prefix_rules: &'static [&'static str],
    pub reference_definitions: bool,
}

const PREFIXES: BlockProfile = BlockProfile {
    prefix_rules: &["header", "hr", "code_fence", "multiple_math"],
    reference_definitions: true,
};

const INLINE: BlockProfile = BlockProfile {
    prefix_rules: &[],
    reference_definitions: false,
};

pub fn block_profile(p: InlineProfile) -> BlockProfile {
    match p {
        InlineProfile::Paragraph => PREFIXES,
        InlineProfile::AtxHeading => PREFIXES,
        InlineProfile::ThematicBreak => PREFIXES,
        InlineProfile::SetextHeading => INLINE,
        InlineProfile::TableCell => INLINE,
        InlineProfile::Inline => INLINE,
    }
}

pub fn profile_for_block(block_name: &str) -> InlineProfile {
    match block_name {
        "paragraph.content" => InlineProfile::Paragraph,
        "atxheading.content" => InlineProfile::AtxHeading,
        "setextheading.content" => InlineProfile::SetextHeading,
        "table.cell.content" => InlineProfile::TableCell,
        "thematicbreak.content" => InlineProfile::ThematicBreak,
        _ => InlineProfile::Inline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_mapping() {
        assert_eq!(
            profile_for_block("paragraph.content"),
            InlineProfile::Paragraph
        );
        assert_eq!(
            profile_for_block("atxheading.content"),
            InlineProfile::AtxHeading
        );
        assert_eq!(
            profile_for_block("setextheading.content"),
            InlineProfile::SetextHeading
        );
        assert_eq!(
            profile_for_block("table.cell.content"),
            InlineProfile::TableCell
        );
        assert_eq!(
            profile_for_block("thematicbreak.content"),
            InlineProfile::ThematicBreak
        );
        assert_eq!(profile_for_block("unknown.content"), InlineProfile::Inline);
    }

    #[test]
    fn profiles_prefix_rules() {
        let p = block_profile(InlineProfile::Paragraph);
        assert_eq!(
            p.prefix_rules,
            &["header", "hr", "code_fence", "multiple_math"]
        );
        assert!(p.reference_definitions);

        let i = block_profile(InlineProfile::Inline);
        assert!(i.prefix_rules.is_empty());
        assert!(!i.reference_definitions);
    }
}
