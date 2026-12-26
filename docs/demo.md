# Demo

A file for trying out the viewer and editor. Press `Ctrl+E` to switch between the two.

## Links

- A web link: [CommonMark](https://commonmark.org)
- A bare address: https://www.rust-lang.org
- A heading in this file: [down to the table](#table)
- Another file: [the architecture decision](adr/0001-native-rust-text-first.md), back with `Alt+Left`
- A footnote[^1]

## Text

**Bold**, *italic*, ~~struck~~, ==marked==, H~2~O, an emoji 😀, 漢字 and a very long line that has to be wrapped in both modes so that moving the cursor up and down through it can be tried out.

- [x] a finished task
- [ ] an open task: press Enter at the end of this line

> [!TIP]
> Enter continues quotes and lists, and ends them on an empty line.

```rust
fn main() {
	println!("this line is indented with a tab");
}
```

## Table

| Key | Action |
|-----|-------:|
| `Ctrl+S` | save |
| `Ctrl+Z` | undo |

[^1]: The footnote itself.
