// Ported from marktext/marktext@a520bef packages/muya/src/utils/indentation.ts (MIT).

pub fn indentation_width(prefix: &str, start_column: usize) -> usize {
    let mut column = start_column;
    for char in prefix.chars() {
        if char == '\t' {
            column += 4 - column % 4;
        } else {
            column += 1;
        }
    }
    column - start_column
}

pub fn indent_to_tab_stop(prefix: &str) -> String {
    let column = indentation_width(prefix, 0).div_ceil(4);
    "\t".repeat(column)
}

pub fn indent_with_tabs(columns: usize, start_column: usize) -> String {
    let end_column = start_column + columns;
    let tabs = (end_column / 4) - (start_column / 4);
    if tabs > 0 {
        "\t".repeat(tabs) + &" ".repeat(end_column % 4)
    } else {
        " ".repeat(columns)
    }
}

pub fn remove_indent(value: &str, columns: usize, start_column: usize) -> String {
    let mut offset = 0;
    let mut column = start_column;
    let end_column = start_column + columns;
    let bytes = value.as_bytes();
    while offset < bytes.len()
        && column < end_column
        && (bytes[offset] == b' ' || bytes[offset] == b'\t')
    {
        if bytes[offset] == b'\t' {
            column += 4 - column % 4;
        } else {
            column += 1;
        }
        offset += 1;
    }
    let remaining_spaces = " ".repeat(column.saturating_sub(end_column));
    format!("{}{}", remaining_spaces, &value[offset..])
}
