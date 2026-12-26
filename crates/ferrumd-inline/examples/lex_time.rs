//! Lexer time for growing inputs: `cargo run --release -p ferrumd-inline --example lex_time`.

use ferrumd_inline::features::{InlineFeatures, resolve_inline_features};
use ferrumd_inline::lexer::{ParseOptions, tokenize};
use ferrumd_inline::profiles::InlineProfile;
use std::time::Instant;

fn main() {
    let features = InlineFeatures {
        highlight_syntax: true,
        ..resolve_inline_features(&Default::default())
    };
    let options = ParseOptions {
        profile: InlineProfile::Paragraph,
        labels: None,
        features,
    };
    let cases = [
        ("prose", "lorem ipsum dolor sit amet "),
        ("emphasis", "*ab* "),
        ("links", "[a](b) "),
        ("urls", "see http://a.de "),
        ("breaks", "ab  \ncd\n"),
        ("open html", "<a "),
        // These once took seconds: every opener searched the whole rest of the text.
        ("open links", "[a]("),
        ("open marks", "==a "),
        ("open tags", "<b>"),
    ];
    for (name, unit) in cases {
        print!("{name:10}");
        for size in [1_000, 4_000, 16_000, 64_000] {
            let source = unit.repeat(size / unit.len());
            let started = Instant::now();
            let tokens = tokenize(&source, &options);
            print!(" {}KB={:>8.1?}", size / 1000, started.elapsed());
            drop(tokens);
        }
        println!();
    }
}
