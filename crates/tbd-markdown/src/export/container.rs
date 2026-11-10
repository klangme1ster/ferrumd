// Ported from marktext/marktext@a520bef packages/muya/src/state/stateToMarkdown.ts (MIT).
use crate::export::ExportMarkdown;
use tbd_model::state::*;

pub(super) fn serialize_blockquote(
    exporter: &mut ExportMarkdown,
    state: &BlockQuoteState,
    indent: &str,
) -> String {
    let children = &state.children;
    if state
        .meta
        .as_ref()
        .is_some_and(|m| m.style.as_deref() == Some("fenced"))
    {
        let inner = exporter.convert_states_to_markdown(children, indent, "", false);
        format!("{}>>>\n{}{}>>>\n", indent, inner, indent)
    } else {
        let new_indent = format!("{}> ", indent);
        exporter.convert_states_to_markdown(children, &new_indent, "", false)
    }
}

pub(super) fn serialize_github_alert(
    exporter: &mut ExportMarkdown,
    state: &GithubAlertState,
    indent: &str,
) -> String {
    let prefix = format!("{}> ", indent);
    let body = exporter.convert_states_to_markdown(&state.children, &prefix, "", false);
    let marker = crate::util::list_marker::github_alert_marker(&state.meta);
    let blank_line =
        if state.meta.blank_line_after_marker.unwrap_or(false) && !body.trim().is_empty() {
            format!("{}\n", prefix)
        } else {
            String::new()
        };
    format!("{}{}\n{}{}", prefix, marker, blank_line, body)
}

pub(super) fn serialize_footnote(
    exporter: &mut ExportMarkdown,
    state: &FootnoteState,
    indent: &str,
) -> String {
    let inner_indent = format!("{}    ", indent);
    let inner = exporter.convert_states_to_markdown(&state.children, &inner_indent, "", false);
    let prefix = format!("{}[^{}]: ", indent, state.meta.identifier);
    let stripped = inner
        .strip_prefix(&inner_indent)
        .unwrap_or(&inner)
        .to_string();
    format!("{}{}", prefix, stripped)
}
