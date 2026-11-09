// Ported from marktext/marktext@a520bef packages/muya/src/utils/index.ts (MIT).

pub fn first_word_of_info(info: &str) -> String {
    info.trim_start()
        .find(|c: char| !c.is_whitespace())
        .map(|i| {
            info[i..]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
pub struct IFenceLine {
    pub fence_char: char,
    pub fence_length: usize,
    pub info: String,
}

pub fn parse_fence_line(text: &str) -> Option<IFenceLine> {
    let bytes = text.as_bytes();
    if bytes.len() < 3 {
        return None;
    }

    let mut i = 0;
    while i < 4 && i < bytes.len() && bytes[i] == b' ' {
        i += 1;
    }
    if i > 3 {
        return None;
    }

    if i >= bytes.len() {
        return None;
    }

    let fence_char = bytes[i] as char;
    if fence_char != '`' && fence_char != '~' {
        return None;
    }

    let mut j = i;
    while j < bytes.len() && bytes[j] == fence_char as u8 {
        j += 1;
    }
    let fence_len = j - i;
    if fence_len < 3 {
        return None;
    }

    let info_start = j;
    let info_end = text[info_start..]
        .find('\n')
        .unwrap_or(text.len() - info_start);
    let info = &text[info_start..info_start + info_end];

    if fence_char == '`' && info.contains('`') {
        return None;
    }

    Some(IFenceLine {
        fence_char,
        fence_length: fence_len,
        info: info.to_string(),
    })
}
