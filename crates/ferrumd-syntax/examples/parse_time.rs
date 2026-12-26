//! Parse time for large and pathological inputs: `cargo run --release -p ferrumd-syntax --example parse_time`.

use ferrumd_syntax::{Options, parse};
use std::time::Instant;

fn main() {
    let cases = [
        (
            "mixed",
            "# Head\n\nSome *text* with a [link](x).\n\n- a\n- b\n  > c\n\n```\ncode\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n",
        ),
        ("paragraph", "one long paragraph line after another\n"),
        ("definitions", "[a]: /url\n"),
        ("brackets", "[a\n"),
        ("quotes", "> > > > > > > > x\n"),
        ("list", "- item\n"),
    ];
    for (name, unit) in cases {
        print!("{name:12}");
        for size in [250_000, 1_000_000, 4_000_000] {
            let source = unit.repeat(size / unit.len());
            let started = Instant::now();
            let document = parse(&source, &Options::all());
            print!(" {}KB={:>8.1?}", size / 1000, started.elapsed());
            drop(document);
        }
        println!();
    }
}
