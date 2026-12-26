//! Line-by-line block parser following the CommonMark container-stack algorithm.

use crate::Options;
use crate::block::{Block, BlockKind, Segment};
use crate::line::Line;
use crate::scan::{self, HtmlEnd, ListMarker};

/// Containers nested deeper than this are read as text, which bounds recursion everywhere.
const MAX_DEPTH: usize = 64;

/// Parser state of an open block that the finished tree does not need.
#[derive(Debug, Clone, Copy)]
enum State {
    Plain,
    Item {
        /// Columns a line must be indented by to belong to the item.
        width: usize,
    },
    Fence {
        marker: u8,
        length: usize,
        /// Columns the fence is indented by, which are taken off each line.
        indent: usize,
    },
    Html(HtmlEnd),
}

/// A block that can still grow.
struct Open {
    block: Block,
    state: State,
}

/// The state between two lines.
struct Parser<'a> {
    source: &'a str,
    options: Options,
    /// Open blocks, outermost first. `stack[0]` is the document.
    stack: Vec<Open>,
}

/// Parses the block structure of `source`. Never fails: every input is valid Markdown.
pub fn parse(source: &str, options: &Options) -> Block {
    let mut parser = Parser {
        source,
        options: *options,
        stack: Vec::new(),
    };
    parser.stack.push(Open {
        block: new_block(BlockKind::Document, 0, 0),
        state: State::Plain,
    });

    let mut lines = Lines {
        source,
        offset: if source.starts_with('\u{feff}') { 3 } else { 0 },
        number: 0,
    };
    if options.front_matter {
        parser.front_matter(&mut lines);
    }
    for line in lines {
        parser.line(line);
    }
    parser.close_to(1);
    let mut document = parser.stack.remove(0).block;
    document.span = 0..source.len();
    document
}

/// Splits at `\n`, `\r\n` and `\r`.
#[derive(Clone)]
struct Lines<'a> {
    source: &'a str,
    offset: usize,
    number: usize,
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Line<'a>> {
        if self.offset >= self.source.len() {
            return None;
        }
        let rest = &self.source[self.offset..];
        let length = rest.find(['\n', '\r']).unwrap_or(rest.len());
        let line = Line::new(&rest[..length], self.offset, self.number);
        let newline = if rest[length..].starts_with("\r\n") {
            2
        } else {
            usize::from(length < rest.len())
        };
        self.offset += length + newline;
        self.number += 1;
        Some(line)
    }
}

/// An empty block that starts at this offset and line.
fn new_block(kind: BlockKind, start: usize, line: usize) -> Block {
    Block {
        kind,
        span: start..start,
        first_line: line,
        last_line: line,
        text: Vec::new(),
        children: Vec::new(),
    }
}

/// Makes a block reach to the end of `line`.
fn extend(block: &mut Block, line: &Line) {
    block.span.end = block.span.end.max(line.end());
    block.last_line = block.last_line.max(line.number);
}

impl<'a> Parser<'a> {
    /// Takes front matter off the start; without a closing fence there is none.
    fn front_matter(&mut self, lines: &mut Lines<'a>) {
        let mut probe = lines.clone();
        let Some(first) = probe.next() else {
            return;
        };
        let fence = first.text.trim_end();
        if !matches!(fence, "---" | "+++" | ";;;") {
            return;
        }
        let mut block = new_block(BlockKind::FrontMatter, first.base, first.number);
        for line in probe.by_ref() {
            if line.text.trim_end() == fence {
                extend(&mut block, &line);
                self.stack[0].block.children.push(block);
                *lines = probe;
                return;
            }
            block.text.push(line.rest());
        }
    }

    /// The innermost open block. The document itself is never closed.
    fn top(&self) -> &Open {
        &self.stack[self.stack.len() - 1]
    }

    /// The innermost open block, to change it.
    fn top_mut(&mut self) -> &mut Open {
        let last = self.stack.len() - 1;
        &mut self.stack[last]
    }

    /// Whether the innermost open block is a paragraph.
    fn top_is_paragraph(&self) -> bool {
        self.top().block.kind == BlockKind::Paragraph
    }

    /// Closes blocks until only `depth` are open.
    fn close_to(&mut self, depth: usize) {
        while self.stack.len() > depth {
            self.close();
        }
    }

    /// Finishes the innermost open block and attaches it to its parent.
    fn close(&mut self) {
        let Some(mut open) = self.stack.pop() else {
            return;
        };
        match open.block.kind {
            BlockKind::Paragraph => {
                self.finish_paragraph(open.block);
                return;
            }
            BlockKind::CodeBlock { fenced: false, .. } => {
                let source = self.source;
                while open
                    .block
                    .text
                    .last()
                    .is_some_and(|s| scan::trim(&source[s.start..s.end]).is_empty())
                {
                    open.block.text.pop();
                }
            }
            BlockKind::List { ref mut tight, .. } => {
                *tight = is_tight(&open.block.children);
            }
            BlockKind::ListItem { .. } => self.finish_task(&mut open.block),
            BlockKind::BlockQuote { .. } => self.finish_alert(&mut open.block),
            _ => {}
        }
        self.attach(open.block);
    }

    /// Adds a finished block to the innermost open one.
    fn attach(&mut self, mut block: Block) {
        // A vector reserves four places with its first entry, and most blocks have one. The
        // unused places would be several times the size of a large file.
        block.text.shrink_to_fit();
        block.children.shrink_to_fit();
        let parent = &mut self.top_mut().block;
        parent.span.end = parent.span.end.max(block.span.end);
        parent.last_line = parent.last_line.max(block.last_line);
        parent.children.push(block);
    }

    /// Splits leading link reference definitions off a paragraph.
    fn extract_definitions(&mut self, paragraph: &mut Block) {
        let starts_bracket = paragraph
            .text
            .first()
            .is_some_and(|s| self.source[s.start..s.end].starts_with('['));
        if !starts_bracket {
            return;
        }
        let joined = paragraph.content(self.source).into_owned();
        let mut at = 0;
        let mut used = 0;
        while let Some(found) = scan::reference_definition(&joined[at..]) {
            if self.options.footnotes && found.label.starts_with('^') {
                break;
            }
            let consumed = &joined[at..at + found.length];
            let count = consumed
                .strip_suffix('\n')
                .unwrap_or(consumed)
                .matches('\n')
                .count()
                + 1;
            let segments = paragraph.text[used..used + count].to_vec();
            let mut block = new_block(
                BlockKind::LinkReferenceDefinition {
                    label: found.label.to_owned(),
                    destination: found.destination.to_owned(),
                    title: found.title.to_owned(),
                },
                segments[0].start,
                paragraph.first_line + used,
            );
            block.span.end = segments[count - 1].end;
            block.last_line = block.first_line + count - 1;
            block.text = segments;
            self.attach(block);
            used += count;
            at += found.length;
        }
        if used > 0 {
            paragraph.text.drain(..used);
            paragraph.first_line += used;
            if let Some(first) = paragraph.text.first() {
                paragraph.span.start = first.start;
            }
        }
    }

    /// Attaches a paragraph without its link definitions, if anything is left of it.
    fn finish_paragraph(&mut self, mut paragraph: Block) {
        self.extract_definitions(&mut paragraph);
        let source = self.source;
        if let Some(last) = paragraph.text.last_mut() {
            last.end = last.start
                + source[last.start..last.end]
                    .trim_end_matches([' ', '\t'])
                    .len();
            self.attach(paragraph);
        }
    }

    /// Turns `[ ]` or `[x]` at the start of a list item into its checkbox state.
    fn finish_task(&self, item: &mut Block) {
        if !self.options.task_lists {
            return;
        }
        let Some(first) = item
            .children
            .first_mut()
            .filter(|c| c.kind == BlockKind::Paragraph)
        else {
            return;
        };
        let Some(segment) = first.text.first_mut() else {
            return;
        };
        let text = &self.source.as_bytes()[segment.start..segment.end];
        let checked = match text {
            [b'[', b' ', b']', b' ' | b'\t', ..] => false,
            [b'[', b'x' | b'X', b']', b' ' | b'\t', ..] => true,
            _ => return,
        };
        segment.start += 4;
        item.kind = BlockKind::ListItem {
            task: Some(checked),
        };
    }

    /// Turns a quote that starts with a line like `[!NOTE]` into an alert.
    fn finish_alert(&self, quote: &mut Block) {
        if !self.options.alerts {
            return;
        }
        let Some(first) = quote
            .children
            .first_mut()
            .filter(|c| c.kind == BlockKind::Paragraph)
        else {
            return;
        };
        let Some(alert) = first
            .text
            .first()
            .and_then(|s| scan::alert_marker(&self.source[s.start..s.end]))
        else {
            return;
        };
        first.text.remove(0);
        if first.text.is_empty() {
            quote.children.remove(0);
        }
        quote.kind = BlockKind::BlockQuote { alert: Some(alert) };
    }

    /// Consumes the markers of open blocks and returns how many of them continue.
    fn match_open(&mut self, line: &mut Line) -> usize {
        for depth in 1..self.stack.len() {
            let open = &mut self.stack[depth];
            let (indent, rest) = line.indent();
            let blank = rest.is_empty();
            let continues = match (&open.block.kind, open.state) {
                (BlockKind::BlockQuote { .. }, _) => {
                    let quoted = indent < 4 && rest.starts_with('>');
                    if quoted {
                        line.skip_indent();
                        line.advance(1);
                        line.skip_columns(1);
                        extend(&mut open.block, line);
                    }
                    quoted
                }
                (BlockKind::List { .. }, _) => true,
                (BlockKind::ListItem { .. }, State::Item { width }) => {
                    if blank {
                        // An item whose first line is empty ends at a second empty line.
                        let has_content =
                            !open.block.children.is_empty() || depth + 1 < self.stack.len();
                        if has_content {
                            line.skip_indent();
                        }
                        has_content
                    } else if indent >= width {
                        line.skip_columns(width);
                        true
                    } else {
                        false
                    }
                }
                (BlockKind::FootnoteDefinition { .. }, _) => {
                    if indent >= 4 {
                        line.skip_columns(4);
                    }
                    blank || indent >= 4
                }
                (BlockKind::CodeBlock { fenced: false, .. }, _) => {
                    if indent >= 4 || blank {
                        line.skip_columns(4);
                    }
                    indent >= 4 || blank
                }
                (BlockKind::HtmlBlock, State::Html(HtmlEnd::Blank)) => !blank,
                (BlockKind::Paragraph | BlockKind::Table { .. }, _) => !blank,
                (BlockKind::CodeBlock { fenced: true, .. } | BlockKind::MathBlock, _)
                | (BlockKind::HtmlBlock, _) => true,
                _ => false,
            };
            if !continues {
                return depth;
            }
        }
        self.stack.len()
    }

    /// Feeds a line to a block that takes its content literally.
    fn literal_line(&mut self, line: &mut Line) -> bool {
        let state = self.top().state;
        match self.top().block.kind {
            BlockKind::CodeBlock { fenced: true, .. } => {
                let State::Fence {
                    marker,
                    length,
                    indent,
                } = state
                else {
                    return false;
                };
                let (found, rest) = line.indent();
                let block = &mut self.top_mut().block;
                extend(block, line);
                if found < 4 && scan::closes_fence(rest, marker, length) {
                    self.close();
                } else {
                    line.skip_columns(indent);
                    block.text.push(line.rest());
                }
            }
            BlockKind::CodeBlock { fenced: false, .. } => {
                let blank = line.is_blank();
                let block = &mut self.top_mut().block;
                block.text.push(line.rest());
                if !blank {
                    extend(block, line);
                }
            }
            BlockKind::MathBlock => {
                let closes = scan::trim(line.indent().1) == "$$";
                let block = &mut self.top_mut().block;
                extend(block, line);
                if closes {
                    self.close();
                } else {
                    block.text.push(line.rest());
                }
            }
            BlockKind::HtmlBlock => self.html_line(line),
            _ => return false,
        }
        true
    }

    /// Adds a line to an HTML block, which may end with it.
    fn html_line(&mut self, line: &Line) {
        let state = self.top().state;
        let block = &mut self.top_mut().block;
        extend(block, line);
        let segment = line.rest();
        block.text.push(segment);
        if let State::Html(HtmlEnd::Contains(ends)) = state {
            let lower = line.text.to_ascii_lowercase();
            if ends.iter().any(|end| lower.contains(end)) {
                self.close();
            }
        }
    }

    /// Opens a block below the first `depth` open blocks.
    fn open(&mut self, depth: usize, kind: BlockKind, state: State, line: &Line) {
        self.close_to(depth);
        // Paragraphs and tables cannot contain blocks: a new block ends them.
        if matches!(
            self.top().block.kind,
            BlockKind::Paragraph | BlockKind::Table { .. }
        ) {
            self.close();
        }
        if !matches!(kind, BlockKind::ListItem { .. }) {
            while matches!(self.top().block.kind, BlockKind::List { .. }) {
                self.close();
            }
        }
        let mut block = new_block(kind, line.offset(), line.number);
        extend(&mut block, line);
        self.stack.push(Open { block, state });
    }

    /// Processes one line: continue open blocks, open new ones, add the text.
    fn line(&mut self, mut line: Line) {
        let mut matched = self.match_open(&mut line);
        if matched == self.stack.len() && self.literal_line(&mut line) {
            return;
        }
        // A literal block that did not continue must be closed before anything else.
        if matches!(
            self.top().block.kind,
            BlockKind::CodeBlock { .. } | BlockKind::HtmlBlock | BlockKind::MathBlock
        ) {
            self.close_to(matched);
        }

        let mut opened = false;
        loop {
            let (indent, rest) = line.indent();
            if rest.is_empty() {
                break;
            }
            let in_paragraph = matched == self.stack.len() && self.top_is_paragraph();
            if indent >= 4 {
                if !self.top_is_paragraph() {
                    line.skip_columns(4);
                    let kind = BlockKind::CodeBlock {
                        fenced: false,
                        info: 0..0,
                    };
                    self.open(matched, kind, State::Plain, &line);
                    let segment = line.rest();
                    self.top_mut().block.text.push(segment);
                    return;
                }
                break;
            }
            let mut start = line;
            start.skip_indent();
            let at = start.offset();

            if rest.starts_with('>') && matched < MAX_DEPTH {
                let kind = BlockKind::BlockQuote { alert: None };
                self.open(matched, kind, State::Plain, &start);
                line = start;
                line.advance(1);
                line.skip_columns(1);
            } else if let Some((level, from, to)) = scan::atx_heading(rest) {
                let kind = BlockKind::Heading {
                    level,
                    setext: false,
                };
                self.open(matched, kind, State::Plain, &start);
                self.top_mut().block.text.push(Segment {
                    start: at + from,
                    end: at + to,
                    pad: 0,
                });
                self.close();
                return;
            } else if let Some((marker, length)) = scan::open_fence(rest) {
                let info = scan::trim(&rest[length..]);
                let info_at =
                    at + length + (rest[length..].len() - rest[length..].trim_start().len());
                let kind = BlockKind::CodeBlock {
                    fenced: true,
                    info: info_at..info_at + info.len(),
                };
                let state = State::Fence {
                    marker,
                    length,
                    indent,
                };
                self.open(matched, kind, state, &start);
                return;
            } else if let Some((end, interrupts)) = scan::html_block(rest)
                && (interrupts || !self.top_is_paragraph())
            {
                self.open(matched, BlockKind::HtmlBlock, State::Html(end), &line);
                self.html_line(&line);
                return;
            } else if in_paragraph
                && let Some(level) = scan::setext_underline(rest)
                && self.setext_heading(level, &line)
            {
                return;
            } else if scan::thematic_break(rest) {
                self.open(matched, BlockKind::ThematicBreak, State::Plain, &start);
                self.close();
                return;
            } else if self.options.footnotes
                && matched < MAX_DEPTH
                && let Some((label, length)) = scan::footnote_marker(rest)
            {
                let kind = BlockKind::FootnoteDefinition {
                    label: label.to_owned(),
                };
                self.open(matched, kind, State::Plain, &start);
                line = start;
                line.advance(length.min(rest.len()));
                line.skip_indent();
            } else if let Some(marker) = scan::list_marker(rest)
                && matched < MAX_DEPTH
                && (!in_paragraph
                    || (!scan::trim(&rest[marker.length..]).is_empty()
                        && marker.start.is_none_or(|n| n == 1)))
            {
                line = self.open_item(matched, marker, indent, start);
            } else if in_paragraph && self.options.tables && self.open_table(rest, &line) {
                return;
            } else if self.options.math && scan::trim(rest) == "$$" {
                self.open(matched, BlockKind::MathBlock, State::Plain, &start);
                return;
            } else {
                break;
            }
            matched = self.stack.len();
            opened = true;
        }
        self.text_line(line, matched, opened);
    }

    /// Opens a list item (and its list if needed) and returns the line behind the marker.
    fn open_item<'l>(
        &mut self,
        matched: usize,
        marker: ListMarker,
        indent: usize,
        mut line: Line<'l>,
    ) -> Line<'l> {
        let interrupts = matches!(
            self.stack[matched - 1].block.kind,
            BlockKind::Paragraph | BlockKind::Table { .. }
        );
        let matched = matched - usize::from(interrupts);
        // `matched` ends at the list if the previous item did not continue.
        let same_list = |kind: &BlockKind| {
            matches!(kind, BlockKind::List { start, marker: delimiter, .. }
                if *delimiter == marker.delimiter && start.is_some() == marker.start.is_some())
        };
        if same_list(&self.stack[matched - 1].block.kind) {
            self.close_to(matched);
        } else {
            let list = BlockKind::List {
                start: marker.start,
                marker: marker.delimiter,
                tight: true,
            };
            self.open(matched, list, State::Plain, &line);
        }
        let item = line;
        line.advance(marker.length);
        let (spaces, rest) = line.indent();
        let padding = if rest.is_empty() || spaces > 4 {
            line.skip_columns(1);
            1
        } else {
            line.skip_columns(spaces);
            spaces
        };
        let state = State::Item {
            width: indent + marker.length + padding,
        };
        let depth = self.stack.len();
        self.open(depth, BlockKind::ListItem { task: None }, state, &item);
        line
    }

    /// Turns the open paragraph into a heading; false if only link definitions are in it.
    fn setext_heading(&mut self, level: u8, line: &Line) -> bool {
        let Some(mut open) = self.stack.pop() else {
            return false;
        };
        self.extract_definitions(&mut open.block);
        let source = self.source;
        let Some(last) = open.block.text.last_mut() else {
            // Only definitions: the underline is ordinary text.
            open.block.span = line.offset()..line.offset();
            open.block.first_line = line.number;
            self.stack.push(open);
            return false;
        };
        last.end = last.start
            + source[last.start..last.end]
                .trim_end_matches([' ', '\t'])
                .len();
        open.block.kind = BlockKind::Heading {
            level,
            setext: true,
        };
        extend(&mut open.block, line);
        self.attach(open.block);
        true
    }

    /// Turns the last paragraph line into a table header if `delimiter` fits it.
    fn open_table(&mut self, delimiter: &str, line: &Line) -> bool {
        let Some(aligns) = scan::table_delimiter(delimiter) else {
            return false;
        };
        let Some(&header) = self.top().block.text.last() else {
            return false;
        };
        let header_text = &self.source[header.start..header.end];
        if scan::table_cells(header_text).len() != aligns.len() {
            return false;
        }
        let Some(mut paragraph) = self.stack.pop() else {
            return false;
        };
        paragraph.block.text.pop();
        let header_line = line.number - 1;
        if !paragraph.block.text.is_empty() {
            paragraph.block.last_line = header_line - 1;
            paragraph.block.span.end = paragraph.block.text.last().map_or(header.start, |s| s.end);
            self.finish_paragraph(paragraph.block);
        }
        let mut table = new_block(BlockKind::Table { aligns }, header.start, header_line);
        extend(&mut table, line);
        table
            .children
            .push(self.table_row(header, header_line, true));
        self.stack.push(Open {
            block: table,
            state: State::Plain,
        });
        true
    }

    /// Splits a line into the cells of a table row.
    fn table_row(&self, segment: Segment, line: usize, header: bool) -> Block {
        let text = &self.source[segment.start..segment.end];
        let mut row = new_block(BlockKind::TableRow { header }, segment.start, line);
        row.span.end = segment.end;
        for (start, end) in scan::table_cells(text) {
            let mut cell = new_block(BlockKind::TableCell, segment.start + start, line);
            cell.span.end = segment.start + end;
            cell.text = vec![Segment {
                start: segment.start + start,
                end: segment.start + end,
                pad: 0,
            }];
            row.children.push(cell);
        }
        row.children.shrink_to_fit();
        row
    }

    /// Handles a line that starts no new block: blank, continuation or new paragraph.
    fn text_line(&mut self, mut line: Line, matched: usize, opened: bool) {
        if line.is_blank() {
            if !opened {
                self.close_to(matched);
            }
            return;
        }
        line.skip_indent();
        // Lazy continuation: the paragraph goes on although container markers are missing.
        if !(!opened && self.top_is_paragraph()) {
            if !opened {
                self.close_to(matched);
            }
            if matches!(self.top().block.kind, BlockKind::Table { .. }) {
                let columns = match &self.top().block.kind {
                    BlockKind::Table { aligns } => aligns.len(),
                    _ => 0,
                };
                let mut row = self.table_row(line.rest(), line.number, false);
                let end = line.end();
                row.children.truncate(columns);
                while row.children.len() < columns {
                    let mut cell = new_block(BlockKind::TableCell, end, line.number);
                    cell.text.push(Segment {
                        start: end,
                        end,
                        pad: 0,
                    });
                    row.children.push(cell);
                }
                self.attach(row);
                return;
            }
            let depth = self.stack.len();
            self.open(depth, BlockKind::Paragraph, State::Plain, &line);
        }
        let segment = line.rest();
        let block = &mut self.top_mut().block;
        extend(block, &line);
        block.text.push(segment);
    }
}

/// A list is loose if a blank line separates its items or two blocks of one item.
fn is_tight(items: &[Block]) -> bool {
    let adjacent = |blocks: &[Block]| {
        blocks
            .windows(2)
            .all(|pair| pair[1].first_line <= pair[0].last_line + 1)
    };
    adjacent(items) && items.iter().all(|item| adjacent(&item.children))
}
