// Ported from marktext/marktext@a520bef packages/muya/src/state/stateToMarkdown.ts (MIT).
use crate::export::{ExportMarkdown, ListMeta, WrittenList, state_name};
use crate::util::list_marker::{
    ListMarkerPosition, continues_list, format_list_marker, min_spaces_after_marker,
    parse_list_marker,
};
use tbd_model::state::*;

#[derive(Debug, Clone)]
pub(super) struct ListMetaClone {
    pub marker: Option<String>,
    pub loose: bool,
    pub start: Option<u64>,
    pub delimiter: Option<ListDelimiter>,
    pub style: Option<ListStyle>,
    pub source_markers: Option<Vec<String>>,
}

impl ListMetaClone {
    fn from_state(state: &State) -> Self {
        match state {
            State::OrderList(s) => Self {
                marker: None,
                loose: s.meta.loose,
                start: Some(s.meta.start),
                delimiter: Some(s.meta.delimiter.clone()),
                style: s.meta.style.clone(),
                source_markers: s.meta.source_markers.clone(),
            },
            State::BulletList(s) => Self {
                marker: Some(s.meta.marker.clone()),
                loose: s.meta.loose,
                start: None,
                delimiter: None,
                style: None,
                source_markers: None,
            },
            State::TaskList(s) => match &s.meta {
                TaskListMeta::Ordered(o) => Self {
                    marker: None,
                    loose: o.loose,
                    start: Some(o.start),
                    delimiter: Some(o.delimiter.clone()),
                    style: o.style.clone(),
                    source_markers: o.source_markers.clone(),
                },
                TaskListMeta::Unordered(u) => Self {
                    marker: Some(u.marker.clone()),
                    loose: u.loose,
                    start: None,
                    delimiter: None,
                    style: None,
                    source_markers: None,
                },
            },
            _ => unreachable!(),
        }
    }

    fn to_list_meta(&self) -> ListMeta {
        match self.marker {
            Some(_) => ListMeta::Bullet(BulletListMeta {
                marker: self.marker.clone().unwrap_or("-".to_string()),
                loose: self.loose,
            }),
            None => {
                let start = self.start.unwrap_or(1);
                let delimiter = self.delimiter.clone().unwrap_or(ListDelimiter::Dot);
                ListMeta::Order(OrderListMeta {
                    start,
                    loose: self.loose,
                    delimiter,
                    style: self.style.clone(),
                    source_markers: self.source_markers.clone(),
                })
            }
        }
    }
}

#[allow(clippy::too_many_arguments)] // mirrors upstream `_serializeListBlock`
pub(super) fn serialize_list_block(
    exporter: &mut ExportMarkdown,
    state: &State,
    result: &mut Vec<String>,
    indent: &str,
    list_indent: &str,
    previous_list: Option<&WrittenList>,
    marker_override: Option<&str>,
    follows_tight_list: bool,
) -> WrittenList {
    let mut insert_new_line = exporter.is_loose_parent_list;
    exporter.is_loose_parent_list = true;

    let mut meta = ListMetaClone::from_state(state);
    if marker_override.is_some() && meta.marker.is_some() {
        meta.marker = marker_override.map(|s| s.to_string());
    }
    if state_name(state) != "bullet-list"
        && meta.source_markers.is_some()
        && !should_preserve_order_markers(exporter, state)
    {
        meta.source_markers = None;
    }

    let would_merge_lists =
        previous_list.is_some_and(|prev| would_merge_adjacent_lists(&prev.meta, &meta));

    if previous_list.is_some() && !would_merge_lists {
        insert_new_line = false;
    }

    if would_merge_lists && follows_tight_list {
        insert_new_line = false;
    }

    let needs_list_separator = exporter.fancy_lists
        && would_merge_lists
        && previous_list.is_some_and(|p| p.name == state_name(state))
        && meta.delimiter.is_some();

    if needs_list_separator {
        crate::export::leaf::insert_line_break(result, indent);
        result.push(format!("{}<!-- -->\n", indent));
        insert_new_line = true;
    }

    if insert_new_line {
        crate::export::leaf::insert_line_break(result, indent);
    }

    exporter.list_type.push(meta.to_list_meta());
    result.push(serialize_list(exporter, state, indent, list_indent));
    exporter.list_type.pop();

    WrittenList {
        name: state_name(state),
        meta: meta.to_list_meta(),
    }
}

fn would_merge_adjacent_lists(previous: &ListMeta, meta: &ListMetaClone) -> bool {
    if let (Some(prev_delim), Some(meta_delim)) = (previous.delimiter(), meta.delimiter.clone()) {
        let prev_style = previous.style().unwrap_or(ListStyle::Decimal);
        let meta_start = meta.start.unwrap_or(1);
        let meta_style = meta.style.clone().unwrap_or(ListStyle::Decimal);
        let source_marker = meta
            .source_markers
            .as_ref()
            .and_then(|v| v.first())
            .map(|s| s.as_str());

        continues_list(
            &crate::util::list_marker::ListLevel {
                style: prev_style,
                delimiter: prev_delim,
            },
            &parse_list_marker(&meta_start.to_string(), Some(meta_style.clone())).unwrap_or(
                crate::util::list_marker::ParsedListMarker {
                    value: meta_start,
                    style: meta_style,
                    delimiter: meta_delim,
                },
            ),
            source_marker,
        )
    } else if let (Some(prev_marker), Some(meta_marker)) =
        (previous.marker(), meta.marker.as_deref())
    {
        prev_marker == meta_marker
    } else {
        false
    }
}

fn should_preserve_order_markers(_exporter: &ExportMarkdown, state: &State) -> bool {
    let source_markers = match state {
        State::OrderList(s) => s.meta.source_markers.as_ref(),
        State::TaskList(s) => match &s.meta {
            TaskListMeta::Ordered(o) => o.source_markers.as_ref(),
            _ => None,
        },
        _ => return false,
    };

    let Some(source_markers) = source_markers else {
        return false;
    };
    if source_markers.len() != state.children().map_or(0, |c| c.len()) {
        return false;
    }

    state.children().is_some_and(|children| {
        children.iter().enumerate().all(|(i, child)| {
            let order_marker = match child {
                State::ListItem(s) => s.meta.as_ref().and_then(|m| m.order_marker.as_deref()),
                State::TaskListItem(s) => s.meta.order_marker.as_deref(),
                _ => None,
            };
            order_marker == Some(&source_markers[i])
        })
    })
}

pub(super) fn serialize_list(
    exporter: &mut ExportMarkdown,
    state: &State,
    indent: &str,
    list_indent: &str,
) -> String {
    let children = match state {
        State::OrderList(s) => &s.children,
        State::BulletList(s) => &s.children,
        State::TaskList(s) => &s.children,
        _ => unreachable!(),
    };
    exporter.convert_states_to_markdown(children, indent, list_indent, false)
}

pub(super) fn serialize_list_item_block(
    exporter: &mut ExportMarkdown,
    state: &State,
    result: &mut Vec<String>,
    indent: &str,
    list_indent: &str,
    first_item: bool,
) {
    let loose = exporter.list_type.last().is_some_and(|m| m.loose());
    exporter.is_loose_parent_list = loose;
    if loose {
        crate::export::leaf::insert_line_break(result, indent);
    }

    result.push(serialize_list_item(
        exporter,
        state,
        &format!("{}{}", indent, list_indent),
        !loose,
        first_item,
    ));
    exporter.is_loose_parent_list = true;
}

pub(super) fn serialize_list_item(
    exporter: &mut ExportMarkdown,
    state: &State,
    indent: &str,
    is_tight_item: bool,
    first_item: bool,
) -> String {
    let list_info = exporter.list_type.last().expect("list info");
    let marker = list_info.marker();
    let is_unordered_list = marker.is_some();
    let (children, name) = match state {
        State::ListItem(s) => (&s.children, "list-item"),
        State::TaskListItem(s) => (&s.children, "task-list-item"),
        _ => unreachable!(),
    };

    let item_marker = if is_unordered_list {
        format!("{} ", marker.unwrap_or("-"))
    } else if list_info.start().is_some() {
        ordered_item_marker(
            exporter,
            children
                .first()
                .and_then(|c| match c {
                    State::Paragraph(p) => Some(&p.text),
                    _ => None,
                })
                .map(|s| s.as_str())
                .unwrap_or(""),
            first_item,
        )
    } else {
        "- ".to_string()
    };

    let layout = list_item_indent(exporter, indent, &item_marker);
    let indent = layout.indent;
    let new_indent = layout.new_indent;
    let container = layout.container;
    let content_column = layout.content_column;

    let mut list_indent = String::new();
    if exporter.list_indentation == "dfm" {
        list_indent = " ".repeat(4 - item_marker.len());
    } else if exporter.list_indentation == "number" {
        list_indent = " ".repeat(exporter.list_indentation_count - 1);
    }

    let item_marker = if name == "task-list-item" {
        let checked = match state {
            State::TaskListItem(s) => s.meta.checked,
            _ => false,
        };
        format!("{}{}", item_marker, if checked { "[x] " } else { "[ ] " })
    } else {
        item_marker
    };

    if children.is_empty() {
        return format!("{}{}\n", indent, item_marker);
    }

    let content =
        exporter.convert_states_to_markdown(children, &new_indent, &list_indent, is_tight_item);

    let first_child = children.first().expect("children not empty");
    if starts_with_indented_heading(first_child) {
        return format!(
            "{}{}
{}",
            indent,
            item_marker.trim_end(),
            content
        );
    }

    let first_content = if content.starts_with(&new_indent) {
        content
            .strip_prefix(&new_indent)
            .unwrap_or(&content)
            .to_string()
    } else {
        crate::util::indent::remove_indent(
            &content[container.len()..],
            content_column,
            crate::util::indent::indentation_width(&container, 0),
        )
    };

    format!("{}{}{}", indent, item_marker, first_content)
}

fn ordered_item_marker(
    exporter: &mut ExportMarkdown,
    first_text: &str,
    first_item: bool,
) -> String {
    let style = exporter
        .list_type
        .last()
        .and_then(|l| l.style())
        .unwrap_or(ListStyle::Decimal);

    let mut preserved_marker: Option<String> = None;
    let mut n: u64 = 1;
    if let Some(ListMeta::Order(m)) = exporter.list_type.last_mut() {
        if let Some(v) = m.source_markers.as_mut()
            && !v.is_empty()
        {
            preserved_marker = Some(v.remove(0));
        }
        n = m.start;
        m.start += 1;
    }

    if style == ListStyle::Decimal
        && ((exporter.list_indentation == "dfm" && n > 99) || n > 999999999)
    {
        n = 1;
    }

    let delimiter = exporter
        .list_type
        .last()
        .and_then(|l| l.delimiter())
        .unwrap_or(ListDelimiter::Dot);
    let order_marker = if let Some(preserved) = &preserved_marker {
        parse_list_marker(preserved.as_str(), Some(style.clone())).unwrap_or_else(|| {
            crate::util::list_marker::ParsedListMarker {
                value: n,
                style: style.clone(),
                delimiter,
            }
        })
    } else {
        crate::util::list_marker::ParsedListMarker {
            value: n,
            style: style.clone(),
            delimiter,
        }
    };

    let marker = if let Some(p) = &preserved_marker {
        p.clone()
    } else {
        format_list_marker(
            &order_marker,
            if first_item {
                ListMarkerPosition::First
            } else {
                ListMarkerPosition::Continuation
            },
        )
    };

    format!(
        "{}{}",
        marker,
        " ".repeat(min_spaces_after_marker(&order_marker, first_text) as usize)
    )
}

struct ListItemIndentLayout {
    indent: String,
    new_indent: String,
    container: String,
    content_column: usize,
}

fn list_item_indent(
    exporter: &ExportMarkdown,
    indent: &str,
    item_marker: &str,
) -> ListItemIndentLayout {
    let quote_end = indent.rfind('>').unwrap_or(usize::MAX);
    let container = if quote_end == usize::MAX {
        String::new()
    } else {
        format!("{} ", &indent[..quote_end + 1])
    };
    let start_column = crate::util::indent::indentation_width(&container, 0);

    let indent = if exporter.list_indentation == "tab" {
        let prefix = &indent[container.len()..];
        let quote_padding = if !container.is_empty() && !prefix.is_empty() {
            2 - start_column % 4
        } else {
            0
        };
        format!(
            "{}{}",
            container,
            crate::util::indent::indent_with_tabs(
                crate::util::indent::indentation_width(prefix, start_column) + quote_padding,
                start_column
            )
        )
    } else {
        indent.to_string()
    };

    let content_column =
        crate::util::indent::indentation_width(&format!("{}{}", indent, item_marker), 0)
            - start_column;
    let new_indent = if exporter.list_indentation == "tab" {
        format!(
            "{}{}",
            container,
            crate::util::indent::indent_with_tabs(content_column, start_column)
        )
    } else {
        format!("{}{}", indent, " ".repeat(item_marker.len()))
    };

    ListItemIndentLayout {
        indent,
        new_indent,
        container,
        content_column,
    }
}

pub(super) fn starts_with_empty_dash_bullet_item(state: &State) -> bool {
    if let State::BulletList(s) = state {
        if s.meta.marker != "-" {
            return false;
        }
        if let Some(first_item) = s.children.first()
            && let Some(children) = first_item.children()
        {
            if children.is_empty() {
                return true;
            }
            if let State::Paragraph(p) = &children[0] {
                return p.text.trim().is_empty();
            }
        }
    }
    false
}

fn starts_with_indented_heading(state: &State) -> bool {
    matches!(state, State::AtxHeading(_) | State::SetextHeading(_))
        && state
            .text()
            .is_some_and(|t| t.starts_with(' ') || t.starts_with('\t'))
}
