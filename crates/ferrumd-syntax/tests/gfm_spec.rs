//! Compares the block structure with the examples of the GFM specification.
//!
//! Only block-level tags and the exact content of code blocks are compared; inline
//! rendering is not the job of this crate.

use std::path::Path;

use ferrumd_syntax::{Block, BlockKind, Options, parse};

/// #118 has rendered inline Markdown inside a raw `<pre>`; this comparison cannot express it.
const NOT_COMPARABLE: &[u64] = &[118];

const TAGS: &[&str] = &[
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "blockquote",
    "ul",
    "ol",
    "li",
    "pre",
    "table",
    "tr",
    "th",
    "td",
];

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render(block: &Block, source: &str, tight: bool, header: bool, out: &mut String) {
    let children = |out: &mut String, tight: bool, header: bool| {
        for child in &block.children {
            render(child, source, tight, header, out);
        }
    };
    let content = block.content(source);
    match &block.kind {
        BlockKind::Document => children(out, false, false),
        BlockKind::Paragraph if tight => out.push('x'),
        BlockKind::Paragraph => out.push_str("<p>x</p>"),
        BlockKind::Heading { level, .. } => out.push_str(&format!("<h{level}>x</h{level}>")),
        BlockKind::ThematicBreak => out.push_str("<hr />"),
        BlockKind::BlockQuote { .. } => {
            out.push_str("<blockquote>");
            children(out, false, false);
            out.push_str("</blockquote>");
        }
        BlockKind::List { start, tight, .. } => {
            let tag = if start.is_some() { "ol" } else { "ul" };
            match start {
                Some(n) if *n != 1 => out.push_str(&format!("<ol start=\"{n}\">")),
                _ => out.push_str(&format!("<{tag}>")),
            }
            children(out, *tight, false);
            out.push_str(&format!("</{tag}>"));
        }
        BlockKind::ListItem { .. } => {
            out.push_str("<li>");
            children(out, tight, false);
            out.push_str("</li>");
        }
        BlockKind::CodeBlock { .. } => {
            out.push_str("<pre><code>");
            if !block.text.is_empty() {
                out.push_str(&escape(&content));
                out.push('\n');
            }
            out.push_str("</code></pre>");
        }
        BlockKind::HtmlBlock => {
            out.push_str(&content);
            out.push('\n');
        }
        BlockKind::Table { .. } => {
            out.push_str("<table>");
            children(out, false, false);
            out.push_str("</table>");
        }
        BlockKind::TableRow { header } => {
            out.push_str("<tr>");
            children(out, false, *header);
            out.push_str("</tr>");
        }
        BlockKind::TableCell => out.push_str(if header { "<th>x</th>" } else { "<td>x</td>" }),
        _ => {}
    }
}

/// Block tags in order, plus the text of every `<pre>`.
fn skeleton(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let closing = rest.starts_with('/');
        let name: String = rest
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        if !TAGS.contains(&name.as_str()) {
            continue;
        }
        let tag_end = rest.find('>').unwrap_or(rest.len());
        let start = rest[..tag_end]
            .split_once("start=\"")
            .and_then(|(_, v)| v.split('"').next())
            .unwrap_or("");
        out.push(format!("{}{name}{start}", if closing { "/" } else { "" }));
        if name == "pre" && !closing {
            let body = &rest[(tag_end + 1).min(rest.len())..];
            let end = body.find("</pre>").unwrap_or(body.len());
            let code = body[..end].trim_end_matches("</code>");
            let code = code
                .strip_prefix("<code")
                .and_then(|c| c.split_once('>'))
                .map_or(code, |(_, c)| c);
            out.push(code.to_owned());
            rest = &body[end..];
        }
    }
    out
}

#[test]
fn gfm_specification_block_structure() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../upstream/marktext/packages/muya/test/spec/fixtures/gfm-spec-0.29-gfm.json");
    let json = std::fs::read_to_string(&path)
        .expect("spec file missing: run `git submodule update --init`");
    let examples: Vec<serde_json::Value> = serde_json::from_str(&json).expect("valid JSON");
    assert!(examples.len() > 600);

    let mut failures = Vec::new();
    for example in &examples {
        if example["number"]
            .as_u64()
            .is_some_and(|n| NOT_COMPARABLE.contains(&n))
        {
            continue;
        }
        let field = |name: &str| example[name].as_str().unwrap_or("").replace('→', "\t");
        let (markdown, expected) = (field("markdown"), field("html"));
        let document = parse(&markdown, &Options::gfm());
        let mut actual = String::new();
        render(&document, &markdown, false, false, &mut actual);
        if skeleton(&actual) != skeleton(&expected) {
            failures.push(format!(
                "#{} {}\n  md:   {:?}\n  want: {:?}\n  got:  {:?}",
                example["number"],
                example["section"],
                markdown,
                skeleton(&expected),
                skeleton(&actual)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} examples differ:\n{}",
        failures.len(),
        examples.len(),
        failures
            .iter()
            .take(15)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
