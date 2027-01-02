# Plan for 0.5.0 (everyday comfort and customization)

Planned on 2027-01-02; replaces the separate versions 0.5 and 0.6. Every step is one commit, usable on
its own and verified with all checks of CLAUDE.md. No new dependencies.

## Budget
Baseline of 0.4.0 (Windows 11, release build, `docs/demo.md`): first frame 92-98 ms, private memory about
7.5 MB, program 9.0 MB. Limits for the whole release: first frame +5 ms, memory +1 MB, program +0.3 MB,
no measurable change of `keystroke`. Nothing new runs at the start or while idle unless it is in use.

## Steps

### A. Corrections
- [x] **1. Session.** A start with files or a folder on the command line must not overwrite the stored
  session: such a window leaves `open`, `shown` and `folder` in the state file as they are (read again
  before writing) and only adds to the recent files. A session with a folder but no files is restored too.
  `state.rs`, `window.rs` (`reopen`, `store_memory`).
- [x] **2. Kinds of files.** A tab is Markdown, text or image, by extension; unknown text files are text.
  Text and code are shown as written, in the existing source view: line breaks, editing and large files
  work there already. The mode of the window is kept for Markdown tabs, the mode buttons are hidden for
  others. `.txt` is no longer read as Markdown. `tab.rs`, `window.rs`.

### B. Tabs and files
- [ ] **3. Menus from data.** Names as `String`, built when a menu opens; needed by steps 14 and 15 and
  done with the first of them. Context menus already share drawing and keys with the main menu.
- [x] **4. Context menus and tooltip.** (Rename and Open in New Window follow with steps 5 and 8.) Right
  click on a tab: Copy Name, Copy Path, Show in Folder, Rename…, Open in New Window, Close, Close Others. On a file of the tree: Open, and the same without
  closing. The tooltip shows the full path after 500 ms; its timer only exists while the pointer rests on
  a tab. Show in Folder: `explorer /select,`, `open -R`, `xdg-open` with the folder.
- [ ] **5. Rename.** A field with the name, the part before the extension selected. Files only. Refuses
  separators and existing names (`fs::rename` would replace them), allows a change of case only. An open
  tab follows with its undo history and unsaved text; recovery copy, recent files and project too.
  Links in other documents are not changed.
- [ ] **6. Renamed by other programs.** Only when an open file has vanished, its folder is listed once:
  exactly one file with the same identity (Unix: device and inode; Windows: time of creation), size, time
  of change and then the same content fingerprint is the renamed one, and the tab follows with a message.
  Anything else keeps today's ⚠. A copy must not be taken for the original (test). Moves to other folders
  are not followed. `file.rs`, `window/safety.rs`.
- [ ] **7. Moving tabs.** Dragging within the bar changes the order. Releasing a tab outside the window
  does the same as Open in New Window.
- [ ] **8. Open in New Window.** Starts the program again with the file and closes the tab here. A text with
  unsaved changes has to be saved first; the undo history is not taken along. Works on all systems.

### C. Finding and showing
- [ ] **9. Find files by name.** A field above the tree. Its first use reads the names below the folder in
  another thread (limits and skipped folders as in `folder.rs`, but 50000 files); typing filters in
  memory. Enter opens the selected one, Esc returns to the tree and frees the list.
- [ ] **10. More files in the tree.** Code files with a known language, common text formats (log, csv, json,
  …) and images (PNG, JPEG, SVG). Switch "Only Markdown and Text" in the View menu, off at first. The search
  through files follows it. What links in documents may open stays as it is (`links.rs`).
- [ ] **11. Images in tabs.** Shown at their size or as wide as the window, with the existing decoders and
  limits; read-only. No GIF or WebP: they would need new dependencies.
- [ ] **12. Keep Line Breaks.** Switch in the View menu, off at first and remembered: every line break of a
  paragraph is shown. Two spaces and `\` at the end of a line always work. The source is never changed.
  `content.rs` (`SoftLineBreak`); editing the preview has to pass its tests in both settings.

### D. Customization
- [ ] **13. Syntax colors.** One small lexer (comments, strings, numbers, keywords) driven by language files of
  `key value` lines; the state at the end of a line is passed on to the next. For code files and for
  fenced blocks in preview and source, only when shaped for the screen. Built in: Rust, Python,
  JavaScript/TypeScript, C/C++, C#, Java, Go, Shell, PowerShell, Batch, AutoHotkey, JSON, YAML, TOML, INI,
  SQL, CSS, HTML/XML. Own files in `languages/` beside the settings add to them or replace them; they are
  read when first needed. Switch in the View menu. Three new colors in each theme. No nested languages.
- [ ] **14. Theme files.** `themes/NAME` beside the settings: `based_on`, colors, text font, width of the
  text, line height. Damaged lines are ignored. Listed in the Theme menu. No CSS.
- [ ] **15. Projects.** A file per project in `projects/` beside the settings: folder, open files, shown file.
  Menu Project: Save As…, Close, Delete, and the list. The open project is kept up to date by itself and
  opened again at the next start. Switching asks about unsaved texts like quitting does.

### E. Release
- [ ] **16.** README (both languages), F1 help, usage text, `docs/known-issues.md`, ADR (language, theme and
  project files; windows as processes), measurements against the budget, `docs/releases/0.5.0.md`.

## Later
- Starting the program with a file opens a tab in the running window (decided 2027-01-02, for 0.6.0).
  Open in New Window then needs an option that prevents this.
- Two files side by side in one window: only if separate windows turn out not to be enough.
- Not planned: several windows in one process and docking tabs by dragging. It means splitting `App`, and
  Wayland does not tell where windows are.
