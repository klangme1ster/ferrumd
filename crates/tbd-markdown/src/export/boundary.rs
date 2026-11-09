// Ported from marktext/marktext@a520bef packages/muya/src/state/blockBoundary.ts (MIT).
use super::state_name;
use tbd_model::state::State;

pub type TBlockSeparation = &'static str;

#[derive(Debug, Clone)]
pub struct IBlockBoundaryContext {
    pub tight_list_item: bool,
}

const SELF_TERMINATING_BLOCKS: &[&str] = &[
    "atx-heading",
    "setext-heading",
    "thematic-break",
    "code-block",
    "math-block",
    "diagram",
];

pub struct BlockBoundaryResolver {
    html_boundaries: std::cell::RefCell<std::collections::HashMap<String, IHtmlBlockBoundary>>,
}

#[derive(Debug, Clone)]
pub struct IHtmlBlockBoundary {
    pub ends_without_blank_line: bool,
    pub interrupts_paragraph: bool,
}

impl BlockBoundaryResolver {
    pub fn new() -> Self {
        Self {
            html_boundaries: std::cell::RefCell::new(std::collections::HashMap::new()),
        }
    }

    pub fn reset(&self) {
        self.html_boundaries.borrow_mut().clear();
    }

    pub fn resolve(
        &self,
        previous: &State,
        next: &State,
        context: &IBlockBoundaryContext,
    ) -> TBlockSeparation {
        let prev_is_indented_code =
            matches!(previous, State::CodeBlock(s) if s.meta.type_ == "indented");
        let next_is_indented_code =
            matches!(next, State::CodeBlock(s) if s.meta.type_ == "indented");

        if prev_is_indented_code && next_is_indented_code {
            return "rewrite-required";
        }

        if !context.tight_list_item || state_name(next) == "github-alert" {
            return "blank-line";
        }

        if SELF_TERMINATING_BLOCKS.contains(&state_name(previous)) {
            return "adjacent";
        }

        if state_name(previous) == "html-block" {
            let boundary = self.html_boundary(previous.text().unwrap_or(""));
            return if boundary.ends_without_blank_line {
                "adjacent"
            } else {
                "blank-line"
            };
        }

        if state_name(previous) == "paragraph" {
            return if self.interrupts_paragraph(next, true) {
                "adjacent"
            } else {
                "blank-line"
            };
        }

        if state_name(previous) == "block-quote" && state_name(next) != "block-quote" {
            return if self.interrupts_paragraph(next, false) {
                "adjacent"
            } else {
                "blank-line"
            };
        }

        "blank-line"
    }

    fn interrupts_paragraph(&self, next: &State, setext_precedence: bool) -> bool {
        match next {
            State::AtxHeading(_) | State::BlockQuote(_) | State::Diagram(_) => true,
            State::CodeBlock(s) => s.meta.type_ == "fenced",
            State::ThematicBreak(s) => {
                if !setext_precedence {
                    return true;
                }
                !is_thematic_break(&s.text)
            }
            State::HtmlBlock(s) => self.html_boundary(&s.text).interrupts_paragraph,
            _ => false,
        }
    }

    fn html_boundary(&self, text: &str) -> IHtmlBlockBoundary {
        let boundary = self.html_boundaries.borrow().get(text).cloned();
        if let Some(b) = boundary {
            return b;
        }
        let result = IHtmlBlockBoundary {
            ends_without_blank_line: false,
            interrupts_paragraph: false,
        };
        self.html_boundaries
            .borrow_mut()
            .insert(text.to_string(), result.clone());
        result
    }
}

fn is_thematic_break(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut i = 0;
    while i < 4 && i < bytes.len() && bytes[i] == b' ' {
        i += 1;
    }
    if i > 3 {
        return false;
    }
    if i >= bytes.len() {
        return false;
    }
    if bytes[i] != b'-' {
        return false;
    }
    let mut j = i + 1;
    while j < bytes.len() && bytes[j] == b'-' {
        j += 1;
    }
    if j == i + 1 {
        return false;
    }
    let rest = &bytes[j..];
    rest.iter().all(|&b| b == b' ' || b == b'\t')
}
