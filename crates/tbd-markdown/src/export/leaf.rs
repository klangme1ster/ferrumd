// Ported from marktext/marktext@a520bef packages/muya/src/state/stateToMarkdown.ts (MIT).
use tbd_model::state::*;

pub fn insert_line_break(result: &mut Vec<String>, indent: &str) {
    if result.is_empty() {
        return;
    }
    let stripped_indent = indent.trim_end_matches(' ');
    result.push(format!("{}\n", stripped_indent));
}

pub fn serialize_front_matter(state: &FrontmatterState) -> String {
    let (start_token, end_token) = match state.meta.lang.as_str() {
        "yaml" => ("---\n", "---\n"),
        "toml" => ("+++\n", "+++\n"),
        "json" => {
            if state.meta.style == ";" {
                (";;;\n", ";;;\n")
            } else {
                ("{\n", "}\n")
            }
        }
        _ => ("---\n", "---\n"),
    };

    let mut res = Vec::new();
    res.push(start_token.to_string());
    for line in state.text.split('\n') {
        res.push(format!("{}\n", line));
    }
    res.push(end_token.to_string());
    res.join("")
}

pub fn serialize_text_paragraph(state: &ParagraphState, indent: &str) -> String {
    let lines: Vec<String> = state
        .text
        .split('\n')
        .map(|l| format!("{}{}", indent, l))
        .collect();
    format!("{}\n", lines.join("\n"))
}

pub fn serialize_thematic_break(state: &ThematicBreakState, indent: &str) -> String {
    let lines: Vec<String> = state
        .text
        .split('\n')
        .map(|l| format!("{}{}", indent, l))
        .collect();
    format!("{}\n", lines.join("\n"))
}

pub fn serialize_atx_heading(state: &AtxHeadingState, indent: &str) -> String {
    format!("{}{}\n", indent, state.text)
}

pub fn serialize_setext_heading(state: &SetextHeadingState, indent: &str) -> String {
    let lines: Vec<String> = state
        .text
        .split('\n')
        .map(|l| format!("{}{}", indent, l))
        .collect();
    format!(
        "{}\n{}{}\n",
        lines.join("\n"),
        indent,
        state.syntax.underline
    )
}

pub fn serialize_code_block(state: &CodeBlockState, indent: &str) -> String {
    let mut res = Vec::new();
    let text_list: Vec<&str> = state.text.split('\n').collect();
    let lang = &state.meta.lang;

    if state.meta.type_ == "fenced" {
        let fence_char: char = match (state.meta.fence_char, lang.contains('`')) {
            (Some('~'), _) => '~',
            (_, true) => '~',
            _ => '`',
        };
        let fence_len = code_fence_length(
            &state.text,
            state.meta.fence_length.map(|l| l as usize),
            fence_char,
        );
        let fence = fence_char.to_string().repeat(fence_len);

        if !lang.is_empty() {
            res.push(format!("{}{}{}\n", indent, fence, lang));
        } else {
            res.push(format!("{}{}\n", indent, fence));
        }

        for text in &text_list {
            res.push(format!("{}{}\n", indent, text));
        }
        res.push(format!("{}{}\n", indent, fence));
    } else {
        for text in &text_list {
            res.push(format!("{}    {}\n", indent, text));
        }
    }
    res.join("")
}

pub fn code_fence_length(text: &str, stored: Option<usize>, fence_char: char) -> usize {
    let mut longest_interior = 0;
    for line in text.split('\n') {
        let trimmed = line.trim();
        if (fence_char == '`' && trimmed.chars().all(|c| c == '`') && !trimmed.is_empty())
            || (fence_char == '~' && trimmed.chars().all(|c| c == '~') && !trimmed.is_empty())
        {
            longest_interior = longest_interior.max(trimmed.len());
        }
    }
    3.max(stored.unwrap_or(3)).max(longest_interior + 1)
}

pub fn serialize_html_block(state: &HtmlBlockState, indent: &str) -> String {
    let lines: Vec<String> = state
        .text
        .split('\n')
        .map(|l| format!("{}{}", indent, l))
        .collect();
    format!("{}\n", lines.join("\n"))
}

pub fn serialize_math_block(state: &MathBlockState, indent: &str) -> String {
    let mut res = Vec::new();
    let start = if state.meta.math_style.is_empty() {
        "$$\n"
    } else {
        "```math\n"
    };
    res.push(format!("{}{}", indent, start));
    for line in state.text.split('\n') {
        res.push(format!("{}{}\n", indent, line));
    }
    let end = if state.meta.math_style.is_empty() {
        "$$\n"
    } else {
        "```\n"
    };
    res.push(format!("{}{}", indent, end));
    res.join("")
}

pub fn serialize_diagram_block(state: &DiagramState, indent: &str) -> String {
    let mut res = Vec::new();
    res.push(format!("{}```{}\n", indent, state.meta.type_));
    for line in state.text.split('\n') {
        res.push(format!("{}{}\n", indent, line));
    }
    res.push(format!("{}```\n", indent));
    res.join("")
}
