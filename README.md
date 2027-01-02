<img src="crates/ferrumd/assets/ferrumd.svg" width="96" height="96" alt="Logo: a horseshoe magnet as the letter D around an M">

# FerruMD

**English** | [Deutsch](README.de.md)

A fast Markdown viewer and editor for Linux, Windows and macOS (preview), written in pure Rust and modelled on
[MarkText](https://github.com/marktext/marktext). No browser engine, no JavaScript: it starts in
a fraction of a second, needs little memory and is idle when you are.

![Source and formatted text side by side, with the file tree on the left](docs/screenshot.png)

> [!NOTE]
> This is an early version (0.4.0). It is developed and used on Linux. On Windows it is built and
> tested automatically, and has been tried briefly by hand. The macOS version is a **preview**: it is
> built and tested automatically, but nobody has worked with it yet. Reports are welcome.

Why another one? The viewers and editors I found were too slow, too big or too cumbersome. I wanted
a program that feels light-footed: *snappy*.

The name joins *ferrum*, Latin for iron, which is what rusts, and *MD* for Markdown.

## Features

- **Write in the formatted text**: Markdown markers appear only where the cursor is
- **Three views**: formatted text, Markdown source, or both side by side
- **Tabs**, which `Ctrl+Tab` switches in the order of their use, a **file tree** and an **outline** of the headings
- **Find and replace** in the text and **find in all files** of a folder, also with regular
  expressions
- **Your Markdown stays as you wrote it**: the program never reformats a file, and writes it only
  when you save
- **Continues where you stopped**: the files of the last run are open again
- **Copies of unsaved texts** that survive a crash
- **Notices changes by other programs** and shows them at once
- **Eleven themes**, light and dark, among them One, Ayu, Solarized and those of VS Code
- **Text size** separately for the formatted text and the source, and a font of your choice for the
  source

The preview understands GitHub Flavored Markdown (tables, task lists, strikethrough, bare links)
as well as footnotes, alerts such as `> [!TIP]`, `==highlights==` and front matter. Simple HTML is
shown too: centered text, headings, lists, tables, `<details>` (always open) and images with a
given width.

### Not supported yet

- **Images** are shown if they are PNG, JPEG or SVG files on your computer. GIF and WebP appear as
  their description, `🖼 text`. So do images from the web, on purpose: no server learns what you
  read.
- **Math and diagrams** appear as source text, and so do HTML blocks with anything beyond simple
  elements, for example forms, videos or merged table cells. `style` attributes have no effect.
- Syntax colors are simple: comments, strings, numbers, keywords and keys. Code within other code, such as
  scripts in HTML, has none.
- The language of a code block and the columns of a table can only be changed in the source.
- There is no export to HTML or PDF, and no spell checker.
- In the source view the cursor is misplaced in right-to-left text.

## Installation

Download the program from the [releases](https://github.com/klangme1ster/ferrumd/releases) and unpack
it; there is nothing to install.

- **Linux** (x86-64, Ubuntu 22.04, Mint 21, Debian 12 or later): `ferrumd-…-linux-x86_64.tar.gz`
- **Windows** (64 bit): `ferrumd-…-windows-x86_64.zip`. The program is not signed, so Windows may
  warn before the first start.
- **macOS** (11 or later, Apple and Intel processors; preview):
  `ferrumd-…-macos-universal.tar.gz`. Move `FerruMD.app` to your applications. The program is not
  signed with an Apple developer account, so macOS refuses the first start; allow it in *System
  Settings > Privacy & Security* with *Open Anyway*. The first start may take several seconds.

To build the program yourself you need
[Rust](https://rustup.rs) (`rustup` fetches the right version by itself) and a C toolchain for
linking: `build-essential` on Debian, Ubuntu and Mint, or the
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with
"Desktop development with C++" on Windows.

```sh
git clone https://github.com/klangme1ster/ferrumd.git
cd ferrumd
cargo build --release
```

The program is then a single file, `target/release/ferrumd` (`ferrumd.exe` on Windows), of about
11 MB. Copy it wherever you like, or run `cargo install --path crates/ferrumd` to put it into
Cargo's folder for programs.

On Linux it runs under Wayland and X11 and uses libraries every desktop has (`libxkbcommon`,
`libwayland-client` or `libX11`). Copy and paste goes through X11, so under Wayland it needs
XWayland. These two files add it to the application menu with its icon, which Wayland shows on the
window only then; `ferrumd` must be in a folder of your `PATH`:

```sh
install -Dm644 crates/ferrumd/assets/ferrumd.svg ~/.local/share/icons/hicolor/scalable/apps/ferrumd.svg
install -Dm644 crates/ferrumd/assets/ferrumd.desktop ~/.local/share/applications/ferrumd.desktop
```

## Getting started

```sh
ferrumd notes.md            # one file
ferrumd a.md b.md           # several files, each in its own tab
ferrumd ~/Notes             # a folder, shown in the sidebar
ferrumd --split notes.md    # source and preview side by side
ferrumd new.md              # a file that does not exist is created when you save
```

Everything can be reached through the menu **☰** in the top left corner (or `F10`). The switch
between **Preview**, **Split** and **Source** is in the top right corner. `F1` or the menu **Help**
shows a short version of the following in the program.

| Option | Effect |
| --- | --- |
| `--edit` | start in source mode (implied for a file that does not exist) |
| `--split` | start with source and preview side by side |
| `--sidebar` | start with the sidebar (implied by a folder) |
| `--dark` | start with the dark theme |
| `--theme NAME` | start with this theme of the menu, for example `"One Dark"` |
| `--size WxH` | window or image size in pixels; without it the last size, at first 1000x800 |
| `--at X,Y` | place of the window on the desktop in pixels; the next start does not remember it |
| `--screenshot OUT.ppm` | render the window to an image without opening it |
| `--timing` | print the time to the first frame and the memory use, then exit |
| `-h`, `--help` | show the help |

## Using it

### The idea

- **Read first, write anywhere.** A file opens formatted, and the keys scroll as in a viewer. A click
  into the text makes it an editor, right where you are, without another window or mode for writing.
- **Markdown stays visible where you work.** The markers appear at the cursor and are hidden
  elsewhere, so you see both what you write and how it will look. If you prefer the plain source, it
  is one key away, alone or beside the preview.
- **Your file belongs to you.** The text is the document: what you did not touch stays as it was, to
  the last space. It is written only when you save, and losing changes always takes a second
  confirmation.
- **Everything is in one menu**, with its key beside it. You need no key to find your way, and learn
  the ones you use often in passing.
- **Light and quiet.** The program starts at once, does nothing while you do nothing, and never
  connects to the internet by itself. Features that would make it heavy stay out.

### Writing

Click into the formatted text to edit it; `Esc` returns to reading, where the keys scroll. The
markers of bold text, links and so on appear when the cursor reaches them and can be edited like
any other text. Markdown is recognized while you type:

| Type | To get |
| --- | --- |
| `# `, `## ` … | a heading |
| `- `, `1. `, `- [ ] ` | a list, a numbered list, a task list |
| `> ` | a quote |
| three backticks | a code block |
| <code>&#124; a &#124; b &#124;</code> and `Enter` | a table |
| `---` | a line |

- `Enter` starts a new paragraph, list entry or table row; on an empty list entry it ends the
  list. `Shift+Enter` starts a new line in the same paragraph.
- `Backspace` at the start of a heading, list entry or quote makes it an ordinary paragraph.
- `Tab` and `Shift+Tab` move a list entry in or out, or go to the next or previous table cell.
- A click on a checkbox checks it, also while reading.
- An HTML block turns into its source while the cursor is in it.
- `Ctrl+C` copies the selection as Markdown while editing, `Ctrl+Shift+C` as plain text.

### Files and folders

*Open File*, *Open Folder* and *Save As* share one dialog: type a path or choose from the list.
`Tab` completes a name, the arrow keys select, `Enter` opens. *Open Recent* lists the last 30
files; type any part of the path to narrow the list.

Started without a file or folder, the program opens the files of the last run again, with the same
tab in front, and the folder of the sidebar. If you name files or a folder at the start, as a double
click on a file does, only those are open, and what was open before stays remembered. If several
windows without named files are open, the one used last to open or save a file, or closed last, counts.

The window comes back in its last size and place. Under Wayland only the size is kept, because
Wayland tells no program where its window is; started with `env -u WAYLAND_DISPLAY ferrumd`, the
program runs through XWayland and keeps the place too, but may look less sharp on scaled screens.

Files dropped on the window open in tabs, a folder in the sidebar.

The file tree shows folders, Markdown files (`.md`, `.markdown`, `.mdown`, `.mkd`, `.mkdn`, `.mdwn`,
`.mdx`, `.qmd`, `.rmd`), `.txt`, code, data and configuration files of common
languages, and images (PNG, JPEG, SVG), which open in a tab of their own. *View >
Only Markdown and Text* leaves the others out, in the searches too. Only Markdown has a preview; any other text file is shown and
edited as it is written, with all its line breaks.
New files appear after a few seconds.

Files and outline share the sidebar. **Files** and **Outline** at its top show and hide them, and
the line between them can be dragged. If there are more tabs than fit, the mouse wheel over them or
the arrows `‹` `›` scroll the bar.

Files that are not valid UTF-8 can be read but not changed, so that they are not damaged.

### Links

A click in the formatted text follows a link, while editing with `Ctrl`. Links to local text files open in a tab, links to a
heading scroll there, and web and mail addresses open in your usual program. Anything else is
not opened, for safety. `Alt+Left` goes back.

### Find and replace

`Ctrl+F` opens the find bar, `Ctrl+H` adds the field for the replacement. In the bar:

| Key | Effect |
| --- | --- |
| `Enter` / `Shift+Enter` | next / previous match |
| `Tab` | switch between the two fields |
| `Enter` in the replacement field | replace this match |
| `Ctrl+Enter` | replace all matches; one `Ctrl+Z` takes it back |
| `Alt+C` | match upper and lower case |
| `Alt+W` | whole words only |
| `Alt+R` | regular expression |
| `Esc` | close the bar |

In the replacement for a regular expression, `$1` or `${name}` stands for a group. The
[syntax](https://docs.rs/regex/latest/regex/#syntax) has no look-around and no back-references;
in return, no pattern can freeze the program.

Markdown joins the lines of a paragraph unless a line ends with two spaces or a `\`. *View > Keep Line
Breaks* shows every line break instead, for texts that were written that way. The file stays the same.

Code in a known language is colored, in code files and in code blocks that name their language behind
the fence, such as ` ```rust `. *View > Syntax Colors* switches that off. Known are Rust, Python, JavaScript
and TypeScript, C, C++, C#, Java, Kotlin, Go, shell, PowerShell, batch files, AutoHotkey, JSON, YAML, TOML,
INI, SQL, CSS, HTML and XML. You can [add your own](#own-languages).

`Ctrl+T`, or the field above the file tree, finds files of the open folder by a part of their name, or
of their path if you type a `/`. The arrow keys choose, `Enter` opens and shows the tree again, `Esc`
ends the search. Hidden folders, `target` and `node_modules` are left out.

`Ctrl+Shift+F` searches all text files of the open folder. It stops after 2 seconds, 5000 files
or 1000 matches (a `+` behind the count tells you) and leaves out hidden files, folders named
`target` or `node_modules`, and files over 4 MB.

### When another program changes a file

The file you are looking at is checked once a second.

- **Without unsaved changes** the new content is loaded. `Ctrl+Z` brings the old one back.
- **With unsaved changes** nothing is overwritten. A `⚠` notice stays until you decide:
  `Ctrl+S` twice keeps your version, `F5` twice loads the other one.

### Unsaved texts

Closing a tab or the window with unsaved changes needs a second confirmation. Until you save,
copies of the texts are written a few seconds after you type. If the program or the computer
crashes, they are opened again the next time you start it.

## Keys

| Key | Effect |
| --- | --- |
| `F1` | help |
| `F10` | menu |
| `Ctrl+N` | new text |
| `Ctrl+O` / `Ctrl+Shift+O` / `Ctrl+R` | open file / folder / recent file |
| `Ctrl+S` / `Ctrl+Shift+S` | save / save as |
| `F5` | load the file again |
| `Ctrl+W` or middle click | close tab; the program stays open after the last one |
| dragging a tab | moves it within the bar; released outside the window it opens in a new one |
| right click on a tab or in the file tree | copy name or path, show in the file manager, rename, open in a new window, close tabs |
| pointer resting on a tab or in the file tree | shows the whole path |
| `Ctrl+Q` | quit |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | the tab used before, and back; `Tab` again with `Ctrl` held goes further |
| `Ctrl+Page Down` / `Ctrl+Page Up` | next / previous tab in the bar |
| `Ctrl+E` | switch between preview and source |
| `Ctrl+P` | split view on and off |
| `Ctrl+J` | sidebar |
| `Ctrl+D` | switch between the light and the dark theme |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | larger / smaller / normal text in the view you work in |
| `Ctrl` and mouse wheel | text size of the view under the pointer |
| `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+F` | find / replace / find in folder |
| `F3` / `Shift+F3` | next / previous match |
| `Alt+Left` | back, after following a link (in the preview) |
| `Esc` | stop editing the formatted text |
| `Ctrl+B` / `Ctrl+I` / `` Ctrl+` `` | bold / italic / code, on and off |
| `Ctrl+Z` / `Ctrl+Y` | undo / redo, also `Ctrl+Shift+Z` |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` / `Ctrl+A` | cut / copy / paste / select all |
| `Ctrl+Shift+C` | copy without Markdown markers |
| `Tab` / `Shift+Tab` | indent / unindent |
| `Shift+Enter` | new line in the same paragraph (in the formatted text) |

**On a Mac** it is `Cmd` instead of `Ctrl`, except for `Ctrl+Tab` and `Ctrl+Page Up`/`Down`. These keys differ further:

| Key on a Mac | Effect |
| --- | --- |
| `Cmd+Option+F` | replace |
| `Cmd+G` / `Cmd+Shift+G` | next / previous match |
| `Cmd+Shift+Z` | redo |
| `Cmd+Option+C` / `W` / `R` | the options of the find bar |
| `Option` and arrows, `Cmd` and arrows | by words, to the ends of the line and the text |
| `Cmd+Left` | back, after following a link (while reading) |

The program does not open files by double click in the Finder yet: use `Cmd+O`, or the command
line with `FerruMD.app/Contents/MacOS/ferrumd FILE`.

Drag the edge of the sidebar or the line between the two views to resize them.

### Text size and font

Formatted text and source each have their own size, which the program remembers. *Source Font* in
the menu **View** lists the installed fonts with a fixed width; type a part of the name to narrow
the list. The font applies to the source and to code in the formatted text.

### Themes

The menu **Theme** offers five light and six dark themes. The program remembers one of each kind;
`Ctrl+D` switches between the two. Until you switch from light to dark or back yourself, the
setting of your system decides at the start which of them is shown.

### Own languages

Put a text file with any name into the folder `languages` beside the settings (see
[below](#where-things-are-stored)) and start the program again. It describes one or more languages, one property
per line:

```text
name lua
files lua
line --
block --[[ ]]
string " " \
words and do else end for function if local nil not or return then while
```

| Line | Meaning |
| --- | --- |
| `name` | starts a language |
| `files` | extensions of its files and other names for it |
| `line //` | a comment up to the end of the line; `line_spaced` only at the start of a line or after a space |
| `block /* */` | a comment with a beginning and an end |
| `string " " \` | a string within a line; the third part, if any, is the character that escapes the next one |
| `text """ """` | a string that may go on over several lines |
| `char ' \` | a quote around a single character |
| `words` | words to highlight; may be repeated |
| `letters $-` | more characters that belong to words |
| `case ignore` | upper and lower case are the same |
| `key :` | the character between a key and its value |
| `section [` | lines that start with `[` are headings |
| `tags yes` | markup like HTML |

Your languages go before those of the program if they have the same name. Files with an extension you
named appear in the file tree. The [languages of the program](crates/ferrumd/assets/languages.txt) are
written in the same way and serve as examples.

## Where things are stored

| | Linux | Windows | macOS |
| --- | --- | --- | --- |
| Settings, open and recent files | `~/.local/state/ferrumd/state` | `%APPDATA%\ferrumd\state` | `~/Library/Application Support/ferrumd/state` |
| Copies of unsaved texts | `~/.local/state/ferrumd/recovery` | `%APPDATA%\ferrumd\recovery` | `~/Library/Application Support/ferrumd/recovery` |

If `XDG_STATE_HOME` is set, it takes the place of `~/.local/state` on Linux. The settings are the themes,
the text sizes, the font, the sidebar, the widths and the window; delete the file to reset them and to forget the files. The program itself makes no
network connections.

## Helping with a debug report

If the program is slow or behaves oddly, use it for a while and then choose **Help > Debug Report**
in the menu. It opens a text with measurements: how long the start, each kind of input and drawing
took, which moments were slow, and facts such as system, processor, screens, memory and the sizes
of the open texts. After a crash it also names the place in the program where it happened.

The report contains no names and no content of files, and nothing is sent. Read it, write down
what you noticed, save it or copy it, and attach it to an
[issue](https://github.com/klangme1ster/ferrumd/issues).

## Speed

Measured with the release build on the developer's Linux computer; use `--timing` for your own.

| File | First frame | Memory (PSS) | One keystroke |
| --- | --- | --- | --- |
| small | about 70 ms | 14 MB | 0.6 ms |
| 1 MB | about 80 ms | 40 MB | 0.6 ms |
| 10 MB | about 350 ms | 290 MB | 0.9 ms |

The large files consist mostly of short list items, which is an unfavorable case. The keystrokes
are for the source; in the formatted text they take 0.5 ms, 2 ms and 21 ms.

## Development

| Crate | Content |
| --- | --- |
| `crates/ferrumd-syntax` | block parser without dependencies |
| `crates/ferrumd-inline` | parser for emphasis, links and so on, ported from MarkText |
| `crates/ferrumd-editor` | text, cursor, undo and search without a user interface |
| `crates/ferrumd` | the program |

```sh
git submodule update --init          # MarkText, whose test data one of the tests needs
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --workspace --no-deps --document-private-items --open
```

The reasons behind the architecture are in
[docs/adr/0001-native-rust-text-first.md](docs/adr/0001-native-rust-text-first.md), known
problems in [docs/known-issues.md](docs/known-issues.md).

## License and thanks

The themes One, Ayu, Solarized and Light/Dark Modern follow the originals by GitHub, Ike Ku, Ethan
Schoonover and Microsoft; [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) has their licenses.

[MIT](LICENSE). The inline parser is a port from [MarkText](https://github.com/marktext/marktext)
by Luo Ran and the MarkText contributors, also under the MIT license. This project is independent
of MarkText. Windows, text and clipboard rest on [winit](https://github.com/rust-windowing/winit),
[softbuffer](https://github.com/rust-windowing/softbuffer),
[cosmic-text](https://github.com/pop-os/cosmic-text),
[resvg](https://github.com/linebender/resvg) and [arboard](https://github.com/1Password/arboard).
