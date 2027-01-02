FerruMD is a light-footed viewer and editor for Markdown. The menu **☰** (`F10`) has all commands and shows their keys.

## The idea

- **Read first, write anywhere.** A file opens formatted, and the keys scroll. Click into the text to edit it right there; `Esc` returns to reading.
- **Markdown stays visible where you work.** Markers such as `**` appear when the cursor reaches them. For the whole source, choose **Source** or **Split** in the top right corner.
- **Your file belongs to you.** It is written only when you save, and never reformatted. Unsaved texts survive a crash, and the files of the last run are open again at the next start.
- **Quiet.** No connections to the internet, and nothing to do for your computer while you do nothing.

## Keys

| Files and tabs | |
| --- | --- |
| `Ctrl+O`, `Ctrl+Shift+O`, `Ctrl+R` | open file, folder, recent file |
| drop on the window | open files in tabs, a folder in the sidebar |
| `Ctrl+N`, `Ctrl+W` | new text, close tab (also with a middle click) |
| right click on a tab or file | copy name or path, show in the file manager, rename, open in a new window |
| dragging a tab | moves it; released outside the window it opens in a new one |
| `Ctrl+S`, `Ctrl+Shift+S` | save, save as |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | tab used before, and back; hold `Ctrl` to go further |
| `Ctrl+Page Down`, `Ctrl+Page Up` | next, previous tab in the bar |
| `F5` | load the file again |
| `Ctrl+Q` | quit |

| View | |
| --- | --- |
| `Ctrl+E` | formatted text or source |
| `Ctrl+P` | both side by side |
| `Ctrl+J` | sidebar with files and outline |
| `Ctrl` with `+`, `-`, `0` or the mouse wheel | text size |
| `Ctrl+D` | light or dark |
| `Alt+Left` | back, after following a link |

| Writing | |
| --- | --- |
| `Ctrl+B`, `Ctrl+I`, `` Ctrl+` `` | bold, italic, code |
| `Ctrl+Z`, `Ctrl+Y` | undo, redo |
| `Enter`, `Shift+Enter` | new paragraph or list entry, new line |
| `Tab`, `Shift+Tab` | indent list entry or go to the next table cell, and back |
| `Ctrl+Shift+C` | copy without Markdown markers |
| `Ctrl` and click | follow a link while editing |

| Finding | |
| --- | --- |
| `Ctrl+F`, `Ctrl+H` | find, replace |
| `F3`, `Shift+F3` | next, previous match |
| `Ctrl+T` | find a file by a part of its name |
| `Ctrl+Shift+F` | find in all files of the folder |
| `Alt+C`, `Alt+W`, `Alt+R` | in the find bar: case, whole words, regular expression |
| `Ctrl+Enter` | in the find bar: replace all |

## Typing Markdown

| Type at the start of a line | To get |
| --- | --- |
| `# `, `## ` | heading |
| `- `, `1. `, `- [ ] ` | list, numbered list, task list |
| `> ` | quote |
| three backticks | code block |

## If something is wrong

**Help > Debug Report** opens a text with measurements and facts about your system, without names or content of files. Nothing is sent: read it, add what you noticed, and attach it to an [issue](https://github.com/klangme1ster/ferrumd/issues).

More in the [documentation](https://github.com/klangme1ster/ferrumd#using-it).
