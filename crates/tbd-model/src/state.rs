// Ported from marktext/marktext@a520bef packages/muya/src/state/types.ts (MIT).
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParagraphState {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtxHeadingState {
    pub meta: HeadingMeta,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetextHeadingState {
    pub meta: HeadingMeta,
    pub syntax: SyntaxUnderline,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThematicBreakState {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodeBlockState {
    pub meta: CodeBlockMeta,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HtmlBlockState {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkReferenceDefinitionState {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MathBlockState {
    pub meta: MathMeta,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrontmatterState {
    pub meta: FrontmatterMeta,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagramState {
    pub meta: DiagramMeta,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableCellState {
    pub meta: TableCellMeta,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockQuoteState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<BlockQuoteMeta>,
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GithubAlertState {
    pub meta: GithubAlertMeta,
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderListState {
    pub meta: OrderListMeta,
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletListState {
    pub meta: BulletListMeta,
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableState {
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskListState {
    pub meta: TaskListMeta,
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskListItemState {
    pub meta: TaskListItemMeta,
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListItemState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<ListItemMeta>,
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableRowState {
    pub children: Vec<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootnoteState {
    pub meta: FootnoteBlockMeta,
    pub children: Vec<State>,
}

// Meta structs
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeadingMeta {
    pub level: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyntaxUnderline {
    pub underline: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeBlockMeta {
    #[serde(rename = "type")]
    pub type_: String,
    pub lang: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fence_length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fence_char: Option<char>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MathMeta {
    pub math_style: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrontmatterMeta {
    pub lang: String,
    pub style: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramMeta {
    pub lang: String,
    #[serde(rename = "type")]
    pub type_: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableCellMeta {
    pub align: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockQuoteMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubAlertMeta {
    #[serde(rename = "type")]
    pub type_: GithubAlertType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_line_after_marker: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderListMeta {
    pub start: u64,
    pub loose: bool,
    pub delimiter: ListDelimiter,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<ListStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_markers: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletListMeta {
    pub marker: String,
    pub loose: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskListItemMeta {
    pub checked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_marker: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListItemMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_marker: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootnoteBlockMeta {
    pub identifier: String,
}

// Enums
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ListDelimiter {
    #[serde(rename = ".")]
    Dot,
    #[serde(rename = ")")]
    Paren,
    #[serde(rename = "()")]
    Parens,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ListStyle {
    Default,
    Decimal,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum GithubAlertType {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

// TaskListMeta helpers
#[derive(Debug, Clone, PartialEq)]
pub struct True;
impl Serialize for True {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_bool(true)
    }
}
impl<'de> Deserialize<'de> for True {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let b = bool::deserialize(deserializer)?;
        if b {
            Ok(True)
        } else {
            Err(serde::de::Error::custom("expected true"))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct False;
impl Serialize for False {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_bool(false)
    }
}
impl<'de> Deserialize<'de> for False {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let b = bool::deserialize(deserializer)?;
        if b {
            Err(serde::de::Error::custom("expected false"))
        } else {
            Ok(False)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskListMetaOrdered {
    pub ordered: True,
    pub start: u64,
    pub delimiter: ListDelimiter,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<ListStyle>,
    pub loose: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_markers: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskListMetaUnordered {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordered: Option<False>,
    pub marker: String,
    pub loose: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TaskListMeta {
    Ordered(TaskListMetaOrdered),
    Unordered(TaskListMetaUnordered),
}

// State enum
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "name")]
pub enum State {
    #[serde(rename = "paragraph")]
    Paragraph(ParagraphState),
    #[serde(rename = "atx-heading")]
    AtxHeading(AtxHeadingState),
    #[serde(rename = "setext-heading")]
    SetextHeading(SetextHeadingState),
    #[serde(rename = "thematic-break")]
    ThematicBreak(ThematicBreakState),
    #[serde(rename = "code-block")]
    CodeBlock(CodeBlockState),
    #[serde(rename = "html-block")]
    HtmlBlock(HtmlBlockState),
    #[serde(rename = "link-reference-definition")]
    LinkReferenceDefinition(LinkReferenceDefinitionState),
    #[serde(rename = "math-block")]
    MathBlock(MathBlockState),
    #[serde(rename = "frontmatter")]
    Frontmatter(FrontmatterState),
    #[serde(rename = "diagram")]
    Diagram(DiagramState),
    #[serde(rename = "table.cell")]
    TableCell(TableCellState),
    #[serde(rename = "block-quote")]
    BlockQuote(BlockQuoteState),
    #[serde(rename = "github-alert")]
    GithubAlert(GithubAlertState),
    #[serde(rename = "order-list")]
    OrderList(OrderListState),
    #[serde(rename = "bullet-list")]
    BulletList(BulletListState),
    #[serde(rename = "table")]
    Table(TableState),
    #[serde(rename = "task-list")]
    TaskList(TaskListState),
    #[serde(rename = "task-list-item")]
    TaskListItem(TaskListItemState),
    #[serde(rename = "list-item")]
    ListItem(ListItemState),
    #[serde(rename = "table.row")]
    TableRow(TableRowState),
    #[serde(rename = "footnote")]
    Footnote(FootnoteState),
}

impl State {
    pub fn is_leaf(&self) -> bool {
        matches!(
            self,
            State::Paragraph(_)
                | State::AtxHeading(_)
                | State::SetextHeading(_)
                | State::ThematicBreak(_)
                | State::CodeBlock(_)
                | State::HtmlBlock(_)
                | State::LinkReferenceDefinition(_)
                | State::MathBlock(_)
                | State::Frontmatter(_)
                | State::Diagram(_)
                | State::TableCell(_)
        )
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            State::Paragraph(s) => Some(&s.text),
            State::AtxHeading(s) => Some(&s.text),
            State::SetextHeading(s) => Some(&s.text),
            State::ThematicBreak(s) => Some(&s.text),
            State::CodeBlock(s) => Some(&s.text),
            State::HtmlBlock(s) => Some(&s.text),
            State::LinkReferenceDefinition(s) => Some(&s.text),
            State::MathBlock(s) => Some(&s.text),
            State::Frontmatter(s) => Some(&s.text),
            State::Diagram(s) => Some(&s.text),
            State::TableCell(s) => Some(&s.text),
            _ => None,
        }
    }

    pub fn children(&self) -> Option<&[State]> {
        match self {
            State::BlockQuote(s) => Some(&s.children),
            State::GithubAlert(s) => Some(&s.children),
            State::OrderList(s) => Some(&s.children),
            State::BulletList(s) => Some(&s.children),
            State::Table(s) => Some(&s.children),
            State::TaskList(s) => Some(&s.children),
            State::TaskListItem(s) => Some(&s.children),
            State::ListItem(s) => Some(&s.children),
            State::TableRow(s) => Some(&s.children),
            State::Footnote(s) => Some(&s.children),
            _ => None,
        }
    }
}
