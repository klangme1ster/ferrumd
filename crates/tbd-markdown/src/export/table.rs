// Ported from marktext/marktext@a520bef packages/muya/src/state/stateToMarkdown.ts (MIT).
use crate::export::ExportMarkdown;
use tbd_model::state::*;

pub(super) fn serialize_table(
    exporter: &ExportMarkdown,
    state: &TableState,
    indent: &str,
) -> String {
    let mut result = Vec::new();
    let row_count = state.children.len();
    let mut table_data = Vec::new();

    for row_state in &state.children {
        table_data.push(
            row_state
                .children
                .iter()
                .map(|cell| escape_text(cell.text.trim()))
                .collect::<Vec<String>>(),
        );
    }

    let mut column_width: Vec<(usize, String)> = state
        .children
        .first()
        .map(|row| row.children.iter().map(|th| (5, th.meta.align.clone())))
        .collect();

    for i in 0..row_count {
        let cells = table_data[i].len().min(column_width.len());
        for j in 0..cells {
            column_width[j].0 = column_width[j]
                .0
                .max(crate::util::string_width::string_width(&table_data[i][j]) + 2);
        }
    }

    for (i, r) in table_data.iter().enumerate() {
        let rs = format!(
            "{}|{}|",
            indent,
            r.iter()
                .take(column_width.len())
                .enumerate()
                .map(|(j, cell)| {
                    let fill =
                        column_width[j].0 - 1 - crate::util::string_width::string_width(cell);
                    format!(" {}{}", cell, " ".repeat(fill.max(0)))
                })
                .collect::<Vec<String>>()
                .join("|")
        );
        result.push(rs);
        if i == 0 {
            let cut_off = format!(
                "{}|{}|",
                indent,
                column_width
                    .iter()
                    .map(|(width, align)| {
                        let mut raw = "-".repeat(width - 2);
                        match align.as_str() {
                            "left" => raw = format!(":{} ", &raw),
                            "center" => raw = format!(":{}:", &raw),
                            "right" => raw = format!(" {}:", &raw),
                            _ => raw = format!(" {} ", &raw),
                        }
                        raw
                    })
                    .collect::<Vec<String>>()
                    .join("|")
            );
            result.push(cut_off);
        }
    }

    format!("{}\n", result.join("\n"))
}

fn escape_text(s: &str) -> String {
    let mut res = String::new();
    let mut prev_is_backslash = false;
    for c in s.chars() {
        if c == '|' && !prev_is_backslash {
            res.push('\\');
        }
        res.push(c);
        prev_is_backslash = c == '\\';
    }
    res
}
