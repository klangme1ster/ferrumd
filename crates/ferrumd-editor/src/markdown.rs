//! Markdown-aware typing help.

/// What Enter does in a line.
pub(crate) enum Continuation {
    /// What the new line starts with.
    Prefix(String),
    /// The line holds only a marker: remove it instead of adding a line.
    End,
}

/// `before` and `after` are the parts of the current line around the cursor.
pub(crate) fn continuation(before: &str, after: &str) -> Continuation {
    let indent = before.len() - before.trim_start_matches([' ', '\t']).len();
    let mut at = indent;
    // Quote markers, then at most one list marker with its checkbox.
    while before[at..].starts_with('>') {
        at += 1;
        at += usize::from(before[at..].starts_with(' '));
    }
    let quote_end = at;
    let rest = &before[at..];
    let spaces = rest.len() - rest.trim_start_matches(' ').len();
    at += spaces;
    let rest = &before[at..];

    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let number = rest[..digits].parse::<u32>().ok();
    let marker = match rest.as_bytes().get(digits) {
        Some(b'-' | b'*' | b'+') if digits == 0 => 1,
        // Markdown allows nine digits at most.
        Some(b'.' | b')') if (1..=9).contains(&digits) => digits + 1,
        _ => 0,
    };
    let is_item = marker > 0 && rest[marker..].starts_with(' ');
    let mut prefix = before[..if is_item { at } else { quote_end }].to_owned();
    if is_item {
        let mut content = at + marker + 1;
        match number {
            Some(n) => prefix.push_str(&format!("{}{}", n + 1, &rest[digits..marker])),
            None => prefix.push_str(&rest[..marker]),
        }
        prefix.push(' ');
        if ["[ ] ", "[x] ", "[X] "]
            .iter()
            .any(|b| before[content..].starts_with(b))
        {
            prefix.push_str("[ ] ");
            content += 4;
        }
        if before[content..].trim().is_empty() && after.trim().is_empty() {
            return Continuation::End;
        }
    } else if quote_end > indent && before[quote_end..].trim().is_empty() && after.trim().is_empty()
    {
        return Continuation::End;
    } else if quote_end == indent {
        prefix = before[..indent].to_owned();
    }
    Continuation::Prefix(prefix)
}
