// Ported from marktext/marktext@a520bef packages/muya/src/state/stateToMarkdown.ts (MIT).
mod boundary;
mod container;
mod leaf;
mod list;
mod table;

use boundary::{BlockBoundaryResolver, IBlockBoundaryContext, TBlockSeparation};
use tbd_model::state::*;

#[derive(Debug, Clone)]
pub enum ListIndentation {
    Number(u8),
    Tab,
    Dfm,
}

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub list_indentation: ListIndentation,
    pub fancy_lists: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            list_indentation: ListIndentation::Number(1),
            fancy_lists: false,
        }
    }
}

pub fn export(states: &[State], opts: &ExportOptions) -> String {
    let mut exporter = ExportMarkdown::new(opts);
    exporter.generate(states)
}

#[derive(Debug, Clone)]
enum ListMeta {
    Bullet(BulletListMeta),
    Order(OrderListMeta),
    #[allow(dead_code)] // task lists share the order/bullet paths; kept for upstream parity
    Task(TaskListMeta),
}

impl ListMeta {
    fn loose(&self) -> bool {
        match self {
            ListMeta::Bullet(m) => m.loose,
            ListMeta::Order(m) => m.loose,
            ListMeta::Task(m) => match m {
                TaskListMeta::Ordered(o) => o.loose,
                TaskListMeta::Unordered(u) => u.loose,
            },
        }
    }

    fn delimiter(&self) -> Option<ListDelimiter> {
        match self {
            ListMeta::Order(m) => Some(m.delimiter.clone()),
            _ => None,
        }
    }

    fn style(&self) -> Option<ListStyle> {
        match self {
            ListMeta::Order(m) => m.style.clone(),
            _ => None,
        }
    }

    fn start(&self) -> Option<u64> {
        match self {
            ListMeta::Order(m) => Some(m.start),
            _ => None,
        }
    }

    fn marker(&self) -> Option<&str> {
        match self {
            ListMeta::Bullet(m) => Some(&m.marker),
            _ => None,
        }
    }
}

struct WrittenList {
    name: &'static str,
    meta: ListMeta,
}

struct ExportMarkdown {
    list_indentation: String,
    list_indentation_count: usize,
    fancy_lists: bool,
    block_boundary: BlockBoundaryResolver,
    list_type: Vec<ListMeta>,
    is_loose_parent_list: bool,
}

impl ExportMarkdown {
    fn new(opts: &ExportOptions) -> Self {
        let (list_indentation, list_indentation_count) = match &opts.list_indentation {
            ListIndentation::Number(n) => ("number".to_string(), (*n as usize).clamp(1, 4)),
            ListIndentation::Tab => ("tab".to_string(), 4),
            ListIndentation::Dfm => ("dfm".to_string(), 4),
        };

        Self {
            list_indentation,
            list_indentation_count,
            fancy_lists: opts.fancy_lists,
            block_boundary: BlockBoundaryResolver::new(),
            list_type: Vec::new(),
            is_loose_parent_list: true,
        }
    }

    fn generate(&mut self, states: &[State]) -> String {
        self.block_boundary.reset();
        self.convert_states_to_markdown(states, "", "", false)
    }

    fn convert_states_to_markdown(
        &mut self,
        states: &[State],
        indent: &str,
        list_indent: &str,
        is_tight_item: bool,
    ) -> String {
        let mut result = Vec::new();
        let mut previous_state: Option<State> = None;
        let mut previous_list: Option<WrittenList> = None;

        for original_state in states {
            let mut state = original_state.clone();

            if !is_any_list_state(&state) {
                previous_list = None;
            }

            if is_any_list_state(&state) {
                let marker_override = if !self.is_loose_parent_list
                    && previous_state.as_ref().is_some_and(|s| {
                        state_name(s) == "paragraph" && s.text().is_none_or(|t| t.trim().is_empty())
                    })
                    && list::starts_with_empty_dash_bullet_item(&state)
                {
                    Some("*".to_string())
                } else {
                    None
                };

                let follows_tight_list = previous_state.as_ref().is_some_and(|prev| {
                    is_any_list_state(prev) && !prev.meta_loose() && !state.meta_loose()
                });

                previous_list = Some(list::serialize_list_block(
                    self,
                    &state,
                    &mut result,
                    indent,
                    list_indent,
                    previous_list.as_ref(),
                    marker_override.as_deref(),
                    follows_tight_list,
                ));
            } else if state_name(&state) == "list-item" || state_name(&state) == "task-list-item" {
                list::serialize_list_item_block(
                    self,
                    &state,
                    &mut result,
                    indent,
                    list_indent,
                    previous_state.is_none(),
                );
            } else {
                let (new_state, separation) =
                    self.prepare_block_boundary(&state, previous_state.as_ref(), is_tight_item);
                state = new_state;
                self.serialize_simple_block(&state, &mut result, indent, separation);
            }

            previous_state = Some(state);
        }

        result.join("")
    }

    fn prepare_block_boundary(
        &self,
        state: &State,
        previous: Option<&State>,
        tight_list_item: bool,
    ) -> (State, TBlockSeparation) {
        let separation = match previous {
            Some(prev) => {
                self.block_boundary
                    .resolve(prev, state, &IBlockBoundaryContext { tight_list_item })
            }
            None => "adjacent",
        };

        if separation == "rewrite-required" && state_name(state) == "code-block" {
            let mut new_state = state.clone();
            if let State::CodeBlock(ref mut s) = new_state {
                s.meta.type_ = "fenced".to_string();
            }
            return (
                new_state,
                if tight_list_item {
                    "adjacent"
                } else {
                    "blank-line"
                },
            );
        }

        (state.clone(), separation)
    }

    fn serialize_simple_block(
        &mut self,
        state: &State,
        result: &mut Vec<String>,
        indent: &str,
        separation: TBlockSeparation,
    ) {
        if state_name(state) != "frontmatter" && separation != "adjacent" {
            leaf::insert_line_break(result, indent);
        }

        match state {
            State::Frontmatter(s) => result.push(leaf::serialize_front_matter(s)),
            State::Paragraph(s) => result.push(leaf::serialize_text_paragraph(s, indent)),
            State::ThematicBreak(s) => result.push(leaf::serialize_thematic_break(s, indent)),
            State::AtxHeading(s) => result.push(leaf::serialize_atx_heading(s, indent)),
            State::SetextHeading(s) => result.push(leaf::serialize_setext_heading(s, indent)),
            State::CodeBlock(s) => result.push(leaf::serialize_code_block(s, indent)),
            State::HtmlBlock(s) => result.push(leaf::serialize_html_block(s, indent)),
            State::MathBlock(s) => result.push(leaf::serialize_math_block(s, indent)),
            State::Diagram(s) => result.push(leaf::serialize_diagram_block(s, indent)),
            State::BlockQuote(s) => {
                result.push(container::serialize_blockquote(&mut *self, s, indent))
            }
            State::GithubAlert(s) => {
                result.push(container::serialize_github_alert(&mut *self, s, indent))
            }
            State::Footnote(s) => result.push(container::serialize_footnote(&mut *self, s, indent)),
            State::Table(s) => result.push(table::serialize_table(self, s, indent)),
            _ => {}
        }
    }
}

pub(crate) fn state_name(state: &State) -> &'static str {
    match state {
        State::Paragraph(_) => "paragraph",
        State::AtxHeading(_) => "atx-heading",
        State::SetextHeading(_) => "setext-heading",
        State::ThematicBreak(_) => "thematic-break",
        State::CodeBlock(_) => "code-block",
        State::HtmlBlock(_) => "html-block",
        State::LinkReferenceDefinition(_) => "link-reference-definition",
        State::MathBlock(_) => "math-block",
        State::Frontmatter(_) => "frontmatter",
        State::Diagram(_) => "diagram",
        State::TableCell(_) => "table.cell",
        State::BlockQuote(_) => "block-quote",
        State::GithubAlert(_) => "github-alert",
        State::OrderList(_) => "order-list",
        State::BulletList(_) => "bullet-list",
        State::Table(_) => "table",
        State::TaskList(_) => "task-list",
        State::TaskListItem(_) => "task-list-item",
        State::ListItem(_) => "list-item",
        State::TableRow(_) => "table.row",
        State::Footnote(_) => "footnote",
    }
}

pub(crate) fn is_any_list_state(state: &State) -> bool {
    matches!(
        state,
        State::OrderList(_) | State::BulletList(_) | State::TaskList(_)
    )
}

trait StateMetaLoose {
    fn meta_loose(&self) -> bool;
}
impl StateMetaLoose for State {
    fn meta_loose(&self) -> bool {
        match self {
            State::OrderList(s) => s.meta.loose,
            State::BulletList(s) => s.meta.loose,
            State::TaskList(s) => match &s.meta {
                TaskListMeta::Ordered(o) => o.loose,
                TaskListMeta::Unordered(u) => u.loose,
            },
            _ => false,
        }
    }
}
