//! Block dispatch and the blank-line policy between siblings.

use crate::parser::{
    Span,
    ast::{
        Block, CodeBlockKind, FootnoteDefinition, Heading, HeadingKind, HtmlBlock, Inline, Liquid,
        List, ListMarker, MathBlock, Paragraph,
    },
    lexical,
};
use oxc_formatter_core::{
    FormatElements, MemoizeFormat,
    builders::{
        exact_line_breaks, group, hard_line_break, literal_line_break, mark_as_root,
        soft_line_break_or_space, space, space_align, text, token,
    },
    format_args,
    spec::{is_suppression_marker, parse_page_front_matter},
    write,
};

use crate::{
    attribute_lines::{ends_in_attribute_line, is_attribute_list},
    context::{Container, DirectiveAround, MarkdownFormatContext},
    math_labels::{has_last_line, math_label},
    options::ProseWrap,
};

use super::{
    MarkdownFormatter, blockquote, code, column_of, ends_in_closing_hashes, format_with, inline,
    join_pieces, line_shape, link, list, python_block, table, tag_data::tag_data_end, with_depth,
    write_indented_lines, write_lines, write_verbatim,
};

/// What contains the blocks being written; the gap policy depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parent {
    Root,
    /// `loose`: spread, or a blank line before the next item.
    /// `after_checkbox`: the block follows a task checkbox on its line.
    ListItem {
        loose: bool,
        after_checkbox: bool,
    },
    /// Blockquote, footnote definition or container directive.
    /// `top_level`: no prefix / indent above (a directive at the root, or in such a directive).
    Container {
        top_level: bool,
    },
}

impl Parent {
    /// No prefix / indent above: the root, or a `top_level` container.
    const fn is_top_level(self) -> bool {
        matches!(self, Self::Root | Self::Container { top_level: true })
    }
}

fn tagged_list_end(
    siblings: &[Block<'_>],
    index: usize,
    lists: &mut TaggedLists,
    ctx: &MarkdownFormatContext<'_>,
) -> Option<usize> {
    let end = lists.list_end(siblings, index, ctx);
    #[cfg(test)]
    before::compare_tagged_list_end(siblings, index, ctx, end);
    end
}

#[derive(Default)]
struct TaggedLists {
    chain: Option<(usize, Option<usize>)>,
    indented: Vec<IndentedRun>,
}

struct IndentedRun {
    column: usize,
    end: usize,
    last_inside: Option<usize>,
}

impl TaggedLists {
    fn list_end(
        &mut self,
        siblings: &[Block<'_>],
        index: usize,
        ctx: &MarkdownFormatContext<'_>,
    ) -> Option<usize> {
        let Block::List(list) = siblings.get(index)? else { return None };
        if let Some(next) = siblings.get(index + 1)
            && is_indented_code(next)
            && list.children.last().is_some_and(|item| !item.children.is_empty())
            && list.children.iter().any(|item| item.children.first().is_some_and(is_indented_code))
        {
            return Some(index + 1);
        }
        let (end, last_leaving) = match self.chain {
            Some(chain) if chain.0 >= index => chain,
            _ => *self.chain.insert(chain_from(siblings, index, ctx)),
        };
        if last_leaving.is_some_and(|at| at >= index) {
            return Some(end);
        }
        let column = indent_of(&siblings[index], ctx);
        let run = match self.indented.iter().position(|run| run.column == column) {
            Some(at) if self.indented[at].end >= index => &self.indented[at],
            known => {
                let run = indented_run_from(siblings, index, column, ctx);
                if let Some(at) = known {
                    self.indented[at] = run;
                    &self.indented[at]
                } else {
                    self.indented.push(run);
                    &self.indented[self.indented.len() - 1]
                }
            }
        };
        run.last_inside.is_some_and(|at| at >= index).then_some(run.end)
    }
}

fn indent_of(block: &Block<'_>, ctx: &MarkdownFormatContext<'_>) -> usize {
    let source = ctx.source_text().as_str();
    let start = block.span().start;
    let text = &source[start as usize..];
    column_of(source, start) + text.len() - text.trim_start_matches(' ').len()
}

fn chain_from(
    siblings: &[Block<'_>],
    index: usize,
    ctx: &MarkdownFormatContext<'_>,
) -> (usize, Option<usize>) {
    let source = ctx.source_text().as_str();
    let adjacent = siblings[index..]
        .windows(2)
        .take_while(|pair| !ctx.has_blank_between(pair[0].span().end, pair[1].span().start))
        .count();
    let chain = &siblings[index..=index + adjacent];
    let last_leaving = chain.windows(2).enumerate().rev().find(|(at, pair)| {
        let open_tag = matches!(pair, [Block::List(_), Block::HtmlBlock(html)] if html.kind == 7);
        if (open_tag && at + 2 < chain.len()) || ends_in_open_tag(&pair[0]) {
            return true;
        }
        matches!(pair[0], Block::Liquid(_))
            && match &pair[1] {
                Block::Paragraph(paragraph) => {
                    matches!(chain.get(at + 2), Some(Block::List(_)))
                        || paragraph.span.slice(source).lines().skip(1).any(starts_an_item)
                }
                html @ Block::HtmlBlock(_) => indent_of(html, ctx) >= 2,
                _ => false,
            }
    });
    (index + adjacent, last_leaving.map(|(at, _)| index + at))
}

fn indented_run_from(
    siblings: &[Block<'_>],
    index: usize,
    column: usize,
    ctx: &MarkdownFormatContext<'_>,
) -> IndentedRun {
    let inside = |block: &Block<'_>| indent_of(block, ctx) > column + 1;
    let pairs = siblings[index..]
        .windows(2)
        .take_while(|pair| {
            matches!(pair[1], Block::List(_) | Block::Liquid(_))
                || inside(&pair[1])
                || !ctx.has_blank_between(pair[0].span().end, pair[1].span().start)
        })
        .count();
    let last_inside = siblings[index..=index + pairs]
        .windows(2)
        .rposition(|pair| matches!(pair[0], Block::Liquid(_)) && inside(&pair[1]))
        .map(|at| index + at);
    IndentedRun { column, end: index + pairs, last_inside }
}

fn is_indented_code(block: &Block<'_>) -> bool {
    matches!(block, Block::CodeBlock(code) if matches!(code.kind, CodeBlockKind::Indented))
}

fn ends_in_open_tag(block: &Block<'_>) -> bool {
    let Block::List(list) = block else { return false };
    match list.children.last().and_then(|item| item.children.last()) {
        Some(Block::HtmlBlock(html)) => html.kind == 7,
        Some(list) => ends_in_open_tag(list),
        None => false,
    }
}

fn below_an_open_line(
    siblings: &[Block<'_>],
    index: usize,
    tags: bool,
    f: &MarkdownFormatter<'_, '_>,
) -> bool {
    let known = f.context().open_line(tags);
    let mut is_below = false;
    for at in (1..=index).rev() {
        let (above, block) = (&siblings[at - 1], &siblings[at]);
        let start = block.span().start;
        if let Some((_, answer)) = known.get().filter(|(known, _)| *known == start) {
            is_below = answer;
            break;
        }
        if f.context().has_blank_between(above.span().end, start) {
            break;
        }
        if tags && ends_in_liquid(above) || ends_in_open_row(above, f) {
            is_below = !ends_quote_with_a_blank(siblings, at, f);
            break;
        }
        let is_bare_marker = matches!(above, Block::List(_))
            && matches!(f.context().slice(above.span()).trim_end(), "*" | "+" | "-");
        if !matches!(above, Block::Definition(_)) && !is_indented_code(above) && !is_bare_marker {
            break;
        }
    }
    known.set(siblings.get(index).map(|block| (block.span().start, is_below)));
    is_below
}

fn is_behind_tag_below_list(above: &[Block<'_>]) -> bool {
    matches!(above.last(), Some(Block::Liquid(_)))
        && matches!(
            above.iter().rfind(|block| !matches!(block, Block::Liquid(_))),
            Some(Block::List(_))
        )
}

fn opens_below_its_marker(list: &List<'_>, f: &MarkdownFormatter<'_, '_>) -> bool {
    matches!(list.marker, ListMarker::Bullet { .. })
        && list.children.first().is_some_and(|item| {
            item.children.first().is_some_and(|child| {
                child.span().start > item.marker.end
                    && f.context().source_text().bytes_contain(
                        item.marker.end,
                        child.span().start,
                        b'\n',
                    )
            })
        })
}

fn lazily_continues(block: &Block<'_>) -> bool {
    match block {
        Block::Heading(heading) => matches!(heading.kind, HeadingKind::Setext { .. }),
        _ => matches!(block, Block::Paragraph(_) | Block::Definition(_)),
    }
}

fn ends_in_open_row(block: &Block<'_>, f: &MarkdownFormatter<'_, '_>) -> bool {
    match block {
        Block::Blockquote(quote) => quote.children.last().filter(|last| {
            let end = last.span().end;
            !f.context().source_text().slice_range(end, quote.span.end.max(end)).contains('>')
        }),
        Block::List(list) => list.children.last().and_then(|item| item.children.last()),
        Block::Table(table) => {
            return table
                .children
                .last()
                .is_some_and(|row| f.context().slice(row.span).trim() == "|");
        }
        _ => None,
    }
    .is_some_and(|last| ends_in_open_row(last, f))
}

fn without_quoted_blanks(span: Span, is_quoted: bool, f: &MarkdownFormatter<'_, '_>) -> Span {
    let mut raw = f.context().slice(span);
    while is_quoted
        && let Some((above, line)) = raw.rsplit_once('\n')
        && line.bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'>'))
        && line.matches('>').count() <= f.context().quotes()
    {
        raw = above;
    }
    u32::try_from(raw.len()).map_or(span, |len| Span::new(span.start, span.start + len))
}

fn starts_an_item(line: &str) -> bool {
    let line = line.trim_start_matches(' ');
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = if digits.len() < line.len() {
        digits.strip_prefix(['.', ')'])
    } else {
        line.strip_prefix(['-', '*', '+'])
    };
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

pub fn ends_quote_with_a_blank(
    siblings: &[Block<'_>],
    index: usize,
    f: &MarkdownFormatter<'_, '_>,
) -> bool {
    let above = &siblings[index - 1];
    if !ends_in_quote(above) {
        return false;
    }
    let before = f.context().source_text().slice_range(0, siblings[index].span().start);
    let mut lines = before.rsplit('\n').skip(1);
    lines.next().is_some_and(|line| {
        line.contains('>') && line.trim_matches([' ', '\t', '>', '\r']).is_empty()
    }) && (ends_in_paragraph(above) || ends_in_liquid(above))
}

fn ends_in_quote(block: &Block<'_>) -> bool {
    match block {
        Block::Blockquote(_) => true,
        Block::List(list) => {
            list.children.last().and_then(|item| item.children.last()).is_some_and(ends_in_quote)
        }
        _ => false,
    }
}

fn ends_in_paragraph(block: &Block<'_>) -> bool {
    match block {
        Block::Blockquote(quote) if quote.children.is_empty() => return false,
        Block::Blockquote(quote) => quote.children.last(),
        Block::List(list) => list.children.last().and_then(|item| item.children.last()),
        _ => return matches!(block, Block::Paragraph(_)),
    }
    .is_some_and(ends_in_paragraph)
}

fn ends_in_liquid(block: &Block<'_>) -> bool {
    match block {
        Block::Blockquote(quote) => quote.children.last(),
        Block::List(list) => list.children.last().and_then(|item| item.children.last()),
        _ => return matches!(block, Block::Liquid(_)),
    }
    .is_some_and(ends_in_liquid)
}

/// Emits sibling blocks with a blank line between them, except where one line break is the rule
/// (tight list items, adjacent HTML, consecutive definitions, ...).
///
/// `<!-- prettier-ignore -->` (or `oxfmt-ignore`) freezes the next block;
/// `-start` / `-end` pairs freeze the range between them.
pub fn write_blocks<'a>(
    blocks: &'a [Block<'a>],
    parent: Parent,
    f: &mut MarkdownFormatter<'_, 'a>,
) {
    let mut index = 0;
    let mut may_end_ignore = parent.is_top_level();
    let mut below_liquid = false;
    let mut list_above: Option<&List<'_>> = None;
    let mut passed = 0;
    let mut tagged_lists = TaggedLists::default();
    while index < blocks.len() {
        let block = &blocks[index];
        if index > 0 {
            write_gap(blocks, index, parent, f);
        }
        if parent == Parent::Root {
            for previous in passed..index {
                below_liquid = next_is_below_liquid(blocks, previous, below_liquid, f);
            }
            passed = index;
        }

        if parent == Parent::Root
            && let Some(end) = tagged_list_end(blocks, index, &mut tagged_lists, f.context())
        {
            if let Some(indent) = line_indent(block, f) {
                write!(f, text(indent));
            }
            write_verbatim(Span::new(block.span().start, blocks[end].span().end), f);
            index = end + 1;
            continue;
        }

        // `<!-- prettier-ignore-start -->` ... `<!-- prettier-ignore-end -->`: the range is source text.
        // Only at the document root and in directives with no prefix / indent above them
        // (top-level for Prettier, which has no directives); nested elsewhere, the comments are plain HTML.
        let ignored = if may_end_ignore && ignore_kind(block, f) == Some(IgnoreKind::Start) {
            let end = ignore_range_end(blocks, index, f);
            may_end_ignore = end.is_some();
            end
        } else {
            None
        };
        #[cfg(test)]
        before::compare_ignored_range(blocks, index, parent, f, ignored);
        if let Some(end) = ignored {
            let source = f.context().source_text();
            let start_comment = block.span();
            let end_comment = blocks[end].span();
            write_verbatim(start_comment, f);
            write!(f, text(source.slice_range(start_comment.end, end_comment.start)));
            write_verbatim(end_comment, f);
            index = end + 1;
            continue;
        }

        if is_ignored(blocks, index, f) {
            let end = list::last_of_split_list(blocks, index, f);
            if end > index {
                write_verbatim(Span::new(block.span().start, blocks[end].span().end), f);
                index = end + 1;
                continue;
            }
        }

        if let Some(end) = write_kept(blocks, index, f) {
            index = end + 1;
            continue;
        }
        if ends_in_open_math(block, f.context().source_text().as_str()) {
            let end = index + 1..blocks.len();
            let end = end
                .take_while(|&next| {
                    let previous = blocks[next - 1].span().end;
                    !f.context().has_blank_between(previous, blocks[next].span().start)
                })
                .last();
            if let Some(end) = end {
                write_verbatim(Span::new(block.span().start, blocks[end].span().end), f);
                index = end + 1;
                continue;
            }
        }

        if parent == Parent::Root
            && below_liquid
            && let Some(indent) =
                line_indent(block, f).filter(|indent| (2..=3).contains(&indent.len()))
            && !list_above.is_some_and(|list| would_join(list, indent.len(), f))
        {
            write!(f, text(indent));
            if matches!(block, Block::Liquid(_)) {
                write_verbatim(block.span(), f);
                index += 1;
                continue;
            }
            write!(
                f,
                space_align(
                    indent.len(),
                    &format_with(|f| write_block(block, blocks, index, parent, f))
                )
            );
        } else {
            if index == 0
                && parent == Parent::Root
                && block.span().start > 0
                && !is_indented_code(block)
                && f.context().slice(block.span()).trim_start().starts_with('\u{feff}')
            {
                write!(f, text(" "));
            }
            write_block(block, blocks, index, parent, f);
            let below_tag = index > 0
                && matches!(block, Block::Liquid(_))
                && !f.context().has_blank_between(blocks[index - 1].span().end, block.span().start);
            list_above = match block {
                Block::List(list) => Some(list),
                _ => list_above.filter(|_| below_tag),
            };
            index += 1;
            continue;
        }
        list_above = None;
        index += 1;
    }
}

fn would_join(list: &List<'_>, indent: usize, f: &MarkdownFormatter<'_, '_>) -> bool {
    let Some(item) = list.children.last() else { return false };
    let source = f.context().source_text().as_str();
    let marker = item.marker.end - item.marker.start;
    let written = column_of(source, item.marker.end) + usize::from(item.padding);
    indent < written && indent > marker as usize
}

fn line_indent<'a>(block: &Block<'_>, f: &MarkdownFormatter<'_, 'a>) -> Option<&'a str> {
    let before = f.context().source_text().slice_range(0, block.span().start);
    let line = &before[before.rfind('\n').map_or(0, |at| at + 1)..];
    line.bytes().all(|b| b == b' ').then_some(line)
}

/// Whether the blocks after `siblings[index]` stand below a template tag, when `below` says so for the block itself.
fn next_is_below_liquid(
    siblings: &[Block<'_>],
    index: usize,
    below: bool,
    f: &MarkdownFormatter<'_, '_>,
) -> bool {
    match &siblings[index] {
        Block::Heading(_) => false,
        block @ Block::Liquid(_) if !below => {
            line_indent(block, f) == Some("")
                && !is_attribute_list(f.context().slice(block.span()).trim_end())
                && siblings.get(index + 1).is_some_and(|next| {
                    f.context().has_blank_between(block.span().end, next.span().start)
                })
        }
        _ => below,
    }
}

pub fn write_kept(
    siblings: &[Block<'_>],
    index: usize,
    f: &mut MarkdownFormatter<'_, '_>,
) -> Option<usize> {
    let kept = kept(siblings, index, f)?;
    write_kept_blocks(&siblings[index..=kept.end()], &kept, f);
    Some(kept.end())
}

pub fn write_kept_blocks(blocks: &[Block<'_>], kept: &Kept, f: &mut MarkdownFormatter<'_, '_>) {
    match kept {
        Kept::Definition(list) => write_kept_definition(blocks, list.column, f),
        Kept::Directive { .. } => write_kept_directive(blocks, f),
    }
}

fn write_kept_definition(blocks: &[Block<'_>], column: usize, f: &mut MarkdownFormatter<'_, '_>) {
    let [first, ..] = blocks else { return };
    let span = Span::new(first.span().start, blocks[blocks.len() - 1].span().end);
    let mut start = span.start as usize;
    for (index, line) in f.context().slice(span).trim_end_matches('\n').split('\n').enumerate() {
        let body = line.trim_start_matches([' ', '\t', '>']);
        let before = f.context().moved_from(start + line.len() - body.len());
        start += line.len() + 1;
        let (padding, line) = match before {
            _ if index == 0 => (0, line),
            Some(before) if width(before) <= column => (0, body),
            Some(before) => (width(before) - column, body),
            None => without_prefix(line, column),
        };
        if index > 0 {
            write!(f, exact_line_breaks(1));
        }
        if !line.is_empty() {
            for _ in 0..padding {
                write!(f, token(" "));
            }
            write!(f, text(line));
        }
    }
}

fn write_kept_directive(blocks: &[Block<'_>], f: &mut MarkdownFormatter<'_, '_>) {
    let [first, ..] = blocks else { return };
    let span = Span::new(first.span().start, blocks[blocks.len() - 1].span().end);
    let source = f.context().source_text().as_str();
    let line = span.start as usize - column_of(source, span.start);
    let margin = Margin::of(&source[line..span.start as usize]);
    let mut start = span.start as usize;
    let mut lines = f.context().slice(span).trim_end_matches('\n').split('\n');
    let head = lines.next().unwrap_or_default();
    start += head.len() + 1;
    let body: Vec<&str> = lines
        .map(|line| {
            let text = line.trim_start_matches([' ', '\t', '>']);
            let before = f.context().moved_from(start + line.len() - text.len());
            start += line.len() + 1;
            let line =
                before.map_or(line, |before| f.allocator().alloc_concat_strs_array([before, text]));
            let (rest, spare) = margin.strip(line).unwrap_or((line, 0));
            if spare == 0 || rest.is_empty() {
                return rest;
            }
            f.allocator().alloc_concat_strs_array([&"   "[..spare], rest])
        })
        .collect();
    write_lines(std::iter::once(head).chain(body), exact_line_breaks(1), f);
}

struct Margin {
    quotes: Vec<usize>,
    last: usize,
}

impl Margin {
    fn of(prefix: &str) -> Self {
        let mut margin = Self { quotes: Vec::new(), last: 0 };
        let mut column = 0;
        let footnote = prefix
            .split_once("[^")
            .and_then(|(before, label)| Some((before, label.split_once("]:")?.1.trim_start())));
        let (before, indent, prefix) =
            footnote.map_or(("", "", prefix), |(before, inner)| (before, "    ", inner));
        let mut bytes = before.bytes().chain(indent.bytes()).chain(prefix.bytes()).peekable();
        while let Some(byte) = bytes.next() {
            let width = next_column(column, byte) - column;
            column += width;
            if byte == b'>' {
                let spaced = bytes.peek().is_some_and(|next| matches!(next, b' ' | b'\t'));
                let before = std::mem::take(&mut margin.last);
                margin.quotes.push(before);
                if spaced && let Some(next) = bytes.next() {
                    let width = next_column(column, next) - column;
                    column += width;
                    margin.last = width - 1;
                }
            } else {
                margin.last += width;
            }
        }
        margin
    }

    fn strip<'a>(&self, line: &'a str) -> Option<(&'a str, usize)> {
        let mut rest = Columns { text: line, column: 0, spare: 0 };
        for before in &self.quotes {
            rest.skip(before + 3);
            rest =
                Columns { text: rest.text.strip_prefix('>')?, column: rest.column + 1, spare: 0 };
            rest.skip(1);
        }
        rest.skip(self.last);
        Some((rest.text, rest.spare))
    }
}

struct Columns<'a> {
    text: &'a str,
    column: usize,
    spare: usize,
}

impl Columns<'_> {
    fn skip(&mut self, count: usize) {
        for _ in 0..count {
            if self.spare == 0 {
                let Some(rest) = self.text.strip_prefix([' ', '\t']) else { return };
                let next = next_column(self.column, self.text.as_bytes()[0]);
                self.spare = next - self.column;
                self.column = next;
                self.text = rest;
            }
            self.spare -= 1;
        }
    }
}

pub struct DefinitionList {
    end: usize,
    column: usize,
}

fn definition_list(siblings: &[Block<'_>], index: usize, source: &str) -> Option<DefinitionList> {
    let Block::Paragraph(paragraph) = &siblings[index] else { return None };
    let mut start = paragraph.span.start as usize;
    let marker = paragraph
        .span
        .slice(source)
        .split_inclusive('\n')
        .filter_map(|line| {
            let text = line.trim_start_matches([' ', '\t', '>']);
            let at = start + line.len() - text.len();
            start += line.len();
            text.strip_prefix(':')?.starts_with([' ', '\t']).then_some(at)
        })
        .last()?;
    let marker = line_before(source, marker);
    let inside = siblings[index + 1..]
        .iter()
        .take_while(|block| {
            if matches!(block, Block::FootnoteDefinition(note) if note.children.is_empty()) {
                return false;
            }
            let start = block.span().start as usize;
            let text = &source[start..];
            let indent = text.len() - text.trim_start_matches([' ', '\t']).len();
            width(line_before(source, start + indent)) > width(marker)
        })
        .count();
    let term = line_before(source, paragraph.span.start as usize);
    let quotes = |prefix: &str| prefix.bytes().filter(|&byte| byte == b'>').count();
    let column =
        if quotes(term) == quotes(marker) { width(term).min(width(marker)) } else { width(term) };
    (inside > 0).then_some(DefinitionList { end: index + inside, column })
}

fn line_before(source: &str, offset: usize) -> &str {
    &source[source[..offset].rfind('\n').map_or(0, |line| line + 1)..offset]
}

fn next_column(column: usize, byte: u8) -> usize {
    if byte == b'\t' { column / 4 * 4 + 4 } else { column + 1 }
}

fn width(prefix: &str) -> usize {
    prefix.bytes().fold(0, next_column)
}

fn without_prefix(line: &str, column: usize) -> (usize, &str) {
    let mut at = 0;
    let mut start = 0;
    for byte in line.bytes() {
        if at >= column || !matches!(byte, b' ' | b'\t' | b'>') {
            break;
        }
        at = next_column(at, byte);
        start += 1;
    }
    let rest = &line[start..];
    let text = rest.trim_start_matches([' ', '\t']);
    let indent = &rest[..rest.len() - text.len()];
    if at <= column && (column == 0 || !indent.contains('\t')) {
        return (0, rest);
    }
    (indent.bytes().fold(at, next_column).saturating_sub(column), text)
}

pub enum Kept {
    Definition(DefinitionList),
    Directive { end: usize },
}

impl Kept {
    pub fn end(&self) -> usize {
        match self {
            Self::Definition(list) => list.end,
            Self::Directive { end } => *end,
        }
    }
}

pub fn kept(blocks: &[Block<'_>], index: usize, f: &MarkdownFormatter<'_, '_>) -> Option<Kept> {
    let source = f.context().source_text().as_str();
    definition_list(blocks, index, source).map(Kept::Definition).or_else(|| {
        let end = directive_end(blocks, index, f)
            .or_else(|| yaml_options_end(blocks, index, f))
            .or_else(|| tag_data_end(blocks, index, f.context()))?;
        Some(Kept::Directive { end })
    })
}

fn yaml_options_end(
    blocks: &[Block<'_>],
    index: usize,
    f: &MarkdownFormatter<'_, '_>,
) -> Option<usize> {
    let Block::ThematicBreak(rule) = &blocks[index] else { return None };
    let source = f.context().source_text().as_str();
    if f.context().slice(rule.span).trim() != "---" || !is_below_directive(source, rule.span.start)
    {
        return None;
    }
    let mut end = rule.span.end as usize;
    let last = blocks.last()?.span().end as usize;
    let rest = &source[end..last];
    for line in rest.split_inclusive('\n') {
        end += line.len();
        if line.trim_matches([' ', '\t', '>', '\n']) == "---" {
            return (index..blocks.len()).find(|&at| blocks[at].span().end as usize >= end - 1);
        }
    }
    None
}

fn is_below_directive(source: &str, start: u32) -> bool {
    let above = &source[..start as usize - column_of(source, start)];
    let line = above.trim_end_matches('\n').rsplit('\n').next().unwrap_or_default();
    above.ends_with('\n')
        && !above.ends_with("\n\n")
        && line.find(":::").is_some_and(|at| directive_name(&line[at..]).is_some())
}

fn write_option_lines<'a>(
    paragraph: &'a Paragraph<'a>,
    f: &mut MarkdownFormatter<'_, 'a>,
) -> Option<&'a [Inline<'a>]> {
    let source = f.context().source_text().as_str();
    let start = paragraph.span.start;
    let mut lines = paragraph.span.slice(source).split_inclusive('\n').peekable();
    if !lines.peek().is_some_and(|line| is_option(line)) || !is_below_directive(source, start) {
        return None;
    }
    let length: usize = lines
        .take_while(|line| line.trim_start_matches([' ', '\t', '>']).starts_with(':'))
        .map(str::len)
        .sum();
    let options = source[start as usize..start as usize + length].trim_end();
    let end = start + u32::try_from(options.len()).unwrap_or(u32::MAX);
    let next = paragraph.children.iter().position(|child| {
        matches!(child, Inline::SoftBreak(_) | Inline::HardBreak(_)) && child.span().end >= end
    });
    let end =
        next.map_or(paragraph.span.end, |next| paragraph.children[next].span().start.max(end));
    let options = f.context().slice(Span::new(start, end)).trim_end_matches('\n').split('\n');
    write_lines(
        options.enumerate().map(|(index, line)| match index {
            0 => line.trim_end(),
            _ => line.trim_start_matches([' ', '\t', '>']).trim_end(),
        }),
        exact_line_breaks(1),
        f,
    );
    Some(next.map_or(&[], |next| &paragraph.children[next + 1..]))
}

fn is_option(line: &str) -> bool {
    let name = line.trim_start().strip_prefix(':').and_then(|line| line.split_once(':'));
    name.is_some_and(|(name, value)| {
        name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            && (value.is_empty() || value.starts_with([' ', '\t', '\n']))
    })
}

fn directive_end(
    blocks: &[Block<'_>],
    index: usize,
    f: &MarkdownFormatter<'_, '_>,
) -> Option<usize> {
    let Block::ContainerDirective(directive) = &blocks[index] else { return None };
    let source = f.context().source_text().as_str();
    let colons = kept_directive(directive.opening.slice(source))?;
    let last = blocks.last()?.span().end;
    let ends = f.context().directive_ends();
    let first = ends.partition_point(|&end| end < directive.opening.end);
    let line = directive.opening.start as usize - column_of(source, directive.opening.start);
    let margin = Margin::of(&source[line..directive.opening.start as usize]);
    let close = ends[first..].iter().take_while(|&&end| end < last).find(|&&end| {
        let line = &source[end as usize - column_of(source, end)..];
        let fence = &source[end as usize..];
        fence.bytes().take_while(|&byte| byte == b':').count() >= colons
            && margin
                .strip(line.lines().next().unwrap_or_default())
                .is_some_and(|(rest, _)| rest.trim_start().starts_with(':'))
    })?;
    (index..blocks.len()).find(|&i| blocks[i].span().end > *close)
}

const MARKDOWN_DIRECTIVES: &[&str] = &[
    "admonition",
    "applies-item",
    "applies-switch",
    "aside",
    "attention",
    "card",
    "card-carousel",
    "carousel",
    "caution",
    "container",
    "danger",
    "definition",
    "deprecated",
    "details",
    "div",
    "dropdown",
    "epigraph",
    "error",
    "example",
    "exercise",
    "figure",
    "grid",
    "grid-item",
    "grid-item-card",
    "group-tab",
    "highlights",
    "hint",
    "important",
    "lemma",
    "list-table",
    "margin",
    "note",
    "only",
    "proof",
    "pull-quote",
    "seealso",
    "sidebar",
    "solution",
    "step",
    "stepper",
    "tab",
    "tab-item",
    "tab-set",
    "table",
    "tabs",
    "theorem",
    "tip",
    "todo",
    "topic",
    "versionadded",
    "versionchanged",
    "versionremoved",
    "warning",
];

fn kept_directive(line: &str) -> Option<usize> {
    let (colons, name) = directive_name(line)?;
    (!MARKDOWN_DIRECTIVES.contains(&name)).then_some(colons)
}

fn directive_name(line: &str) -> Option<(usize, &str)> {
    let rest = line.trim_start_matches(':');
    let colons = line.len() - rest.len();
    let (name, _) = rest.trim_start().strip_prefix('{')?.split_once('}')?;
    let named = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && !name.contains(|c: char| c == '=' || c.is_whitespace());
    (colons >= 3 && named).then_some((colons, name))
}

fn ends_in_open_math(block: &Block<'_>, source: &str) -> bool {
    match block {
        Block::Blockquote(quote) => quote.children.last(),
        Block::List(list) => list.children.last().and_then(|item| item.children.last()),
        Block::MathBlock(math) => return is_open_math(math, source),
        _ => None,
    }
    .is_some_and(|last| ends_in_open_math(last, source))
}

fn is_open_math(math: &MathBlock<'_>, source: &str) -> bool {
    let text = math.span.slice(source).trim_end();
    let fence = text.len() - text.trim_start_matches('$').len();
    let last = text.rsplit_once('\n').map_or("", |(_, line)| line);
    let end = last.trim_start_matches([' ', '\t', '>']);
    let end = math_label(end).map_or(end, |label| &end[..end.len() - label.len()]);
    !has_last_line(math, source) || end.len() < fence || end.bytes().any(|byte| byte != b'$')
}

fn write_gap(
    siblings: &[Block<'_>],
    index: usize,
    parent: Parent,
    f: &mut MarkdownFormatter<'_, '_>,
) {
    if python_block::write_inner_gap(siblings, index, f) {
        return;
    }
    if write_hard_break_beside_tag(siblings, index, f) {
        return;
    }
    super::write_gap(double_gap(siblings, index, parent, f), f);
}

pub fn write_hard_break_beside_tag(
    siblings: &[Block<'_>],
    index: usize,
    f: &mut MarkdownFormatter<'_, '_>,
) -> bool {
    let (previous, node) = (&siblings[index - 1], &siblings[index]);
    let gap = f.context().source_text().slice_range(previous.span().end, node.span().start);
    let kept = matches!(
        (previous, node),
        (Block::Liquid(_), Block::Liquid(_) | Block::Paragraph(_))
            | (Block::Paragraph(_), Block::Liquid(_) | Block::ContainerDirective(_))
    ) && !f.context().has_blank_between(previous.span().end, node.span().start)
        && gap
            .split('\n')
            .next()
            .is_some_and(|end| end.len() > 1 && end.bytes().all(|b| b == b' '));
    if kept {
        write!(f, [token("  "), mark_as_root(&literal_line_break())]);
    }
    kept
}

/// Whether `siblings[index]` gets a blank line before it.
pub fn double_gap(
    siblings: &[Block<'_>],
    index: usize,
    parent: Parent,
    f: &MarkdownFormatter<'_, '_>,
) -> bool {
    let (previous, node) = (&siblings[index - 1], &siblings[index]);
    let ctx = f.context();
    let adjacent = !ctx.has_blank_between(previous.span().end, node.span().start);

    // ```
    // [a]: b
    // [c]: d
    // Text
    // ===
    // ```
    // mdast starts the heading at the first definition (they were the heading paragraph's first lines),
    // and Prettier keeps them together only when that start lies on an earlier line than the last definition's end:
    // the run has two definitions, or its one definition spans lines.
    if adjacent
        && matches!(previous, Block::Definition(_))
        && let Block::Heading(heading) = node
        && matches!(heading.kind, HeadingKind::Setext { .. })
    {
        let after_definition = index >= 2
            && matches!(siblings[index - 2], Block::Definition(_))
            && !ctx.has_blank_between(siblings[index - 2].span().end, previous.span().start);
        let multi_line =
            ctx.source_text().bytes_contain(previous.span().start, previous.span().end, b'\n');
        return !after_definition
            && !multi_line
            && !line_shape::first_line_opens_block(&heading.children, f);
    }

    // A nested list keeps its blank line after a block whose last line it would otherwise continue
    if matches!(node, Block::List(_))
        && matches!(parent, Parent::ListItem { .. })
        && matches!(
            previous,
            Block::CodeBlock(_)
                | Block::Paragraph(_)
                | Block::HtmlBlock(_)
                | Block::Liquid(_)
                | Block::MathBlock(_)
                | Block::Definition(_)
                | Block::ContainerDirective(_)
                | Block::List(_)
        )
        && !adjacent
    {
        return true;
    }

    let is_sibling_node = matches!((previous, node), (Block::Definition(_), Block::Definition(_)))
        && (adjacent || !below_an_open_line(siblings, index - 1, true, f));
    let in_tight_list_item = match parent {
        Parent::ListItem { loose, .. } => matches!(node, Block::List(_)) || !loose,
        _ => false,
    };
    let is_only_gap = || {
        let parts = |at: usize| {
            ctx.has_blank_between(siblings[at - 1].span().end, siblings[at].span().start)
        };
        matches!(parent, Parent::ListItem { loose: true, .. })
            && !(1..index).any(parts)
            && !(index + 1..siblings.len()).any(|at| !is_ignored(siblings, at, f) && parts(at))
    };
    let prev_is_ignore = ignore_kind(previous, f) == Some(IgnoreKind::Next)
        && (adjacent || !is_only_gap() || is_ignored(siblings, index - 1, f));
    let html_after_html = matches!((previous, node), (Block::HtmlBlock(_), Block::HtmlBlock(_)));
    // A type 7 HTML block can only follow a paragraph without a blank line as a lazy line of a container
    // (a micromark quirk, oxc-markdown-parser DIVERGENCES.md);
    // printed with the container's prefix it needs the blank line to stay a block.
    // Prettier prints it adjacent, where it becomes paragraph text (DIVERGENCES.md#lazy-html-block).
    let html_after_paragraph =
        matches!((previous, node), (Block::Paragraph(_), Block::HtmlBlock(h)) if h.kind != 7);
    let list_in_python_paragraph = f.options().python_markdown
        && matches!((previous, node), (Block::Paragraph(_), Block::List(_)));
    let text_of_python_footnote = f.options().python_markdown
        && matches!((previous, node),
            (Block::FootnoteDefinition(note), Block::Paragraph(_)) if note.children.is_empty());
    let text_around_python_comment = f.options().python_markdown
        && matches!((previous, node), (Block::HtmlBlock(h), Block::Paragraph(_)) if h.kind == 2)
        && !ctx.source_text().slice_range(0, previous.span().end).trim_end().ends_with("-->");
    let rule_below_attributes = matches!(node, Block::ThematicBreak(_))
        && ends_in_attribute_line(ctx.source_text().slice_range(0, previous.span().end));
    let attributes_above_underline = matches!(node, Block::Heading(h) if matches!(h.kind, HeadingKind::Setext { .. }))
        && crate::attribute_lines::starts_with_attribute_line(
            ctx.source_text().slice_range(node.span().start, node.span().end),
        );
    let liquid = !rule_below_attributes
        && (ends_in_liquid(previous) || matches!(node, Block::Liquid(_)))
        && !ends_quote_with_a_blank(siblings, index, f);
    let directive_in_text = matches!(
        (previous, node),
        (Block::ContainerDirective(_) | Block::Paragraph(_), Block::ContainerDirective(_))
            | (Block::ContainerDirective(_), Block::Paragraph(_) | Block::HtmlBlock(_))
    );
    let code_below_tag = matches!(previous, Block::CodeBlock(code) if matches!(code.kind, CodeBlockKind::Indented))
        && matches!(node, Block::Paragraph(_))
        && ctx
            .source_text()
            .slice_range(0, previous.span().start)
            .rsplit('\n')
            .nth(1)
            .map(|above| above.trim_start_matches([' ', '>']))
            .is_some_and(|above| above.starts_with(":::") || above.trim_end().ends_with(['}']));
    // The rest of a paragraph a definition was split from,
    // whose first line would open a block at a block start (`<Badge />`):
    // kept on the definition's next line, a continuation as in the source
    let remainder_after_definition = || {
        matches!((previous, node),
            (Block::Definition(_), Block::Paragraph(p)) if line_shape::first_line_opens_block(&p.children, f))
    };

    !(is_sibling_node
        || in_tight_list_item
        || prev_is_ignore
        || (adjacent
            && (html_after_html
                || html_after_paragraph
                || list_in_python_paragraph
                || text_of_python_footnote
                || text_around_python_comment
                || liquid
                || attributes_above_underline
                || directive_in_text
                || code_below_tag
                || (matches!(node, Block::Paragraph(_) | Block::Definition(_))
                    && below_an_open_line(siblings, index, true, f))
                || (matches!((previous, node), (Block::Paragraph(_), Block::Blockquote(_)))
                    && below_an_open_line(siblings, index - 1, true, f))
                || (matches!(node, Block::List(_))
                    && ctx.slice(node.span()).trim_end() == "-"
                    && ends_in_open_row(previous, f))
                || ((lazily_continues(node) || is_indented_code(node))
                    && below_an_open_line(siblings, index, false, f))
                || remainder_after_definition())))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IgnoreKind {
    Next,
    Start,
    End,
}

/// `<!-- prettier-ignore -->` / `<!-- oxfmt-ignore -->` and their `-start` / `-end` forms as a whole HTML block.
/// Asked several times per block, so it bails on the first byte before joining anything.
fn ignore_kind(block: &Block<'_>, f: &MarkdownFormatter<'_, '_>) -> Option<IgnoreKind> {
    let Block::HtmlBlock(html) = block else { return None };

    let source = f.context().source_text().as_str();
    let (first, last) = (html.lines.first()?, html.lines.last()?);
    if !first.span.slice(source).starts_with("<!--") || !last.span.slice(source).ends_with("-->") {
        return None;
    }
    let value = join_pieces(&html.lines, f);
    let inner = value.strip_circumfix("<!--", "-->")?.trim();
    if is_suppression_marker(inner) {
        return Some(IgnoreKind::Next);
    }
    if let Some(marker) = inner.strip_suffix("-start")
        && is_suppression_marker(marker)
    {
        return Some(IgnoreKind::Start);
    }
    if let Some(marker) = inner.strip_suffix("-end")
        && is_suppression_marker(marker)
    {
        return Some(IgnoreKind::End);
    }
    None
}

/// The index of the `-end` comment closing the ignore range opened at `index`, if any.
fn ignore_range_end(
    blocks: &[Block<'_>],
    index: usize,
    f: &MarkdownFormatter<'_, '_>,
) -> Option<usize> {
    (index + 1..blocks.len()).find(|&i| ignore_kind(&blocks[i], f) == Some(IgnoreKind::End))
}

/// `<!-- prettier-ignore -->` right before `siblings[index]`: the block is printed as source text.
pub fn is_ignored(siblings: &[Block<'_>], index: usize, f: &MarkdownFormatter<'_, '_>) -> bool {
    index > 0 && ignore_kind(&siblings[index - 1], f) == Some(IgnoreKind::Next)
}

/// `siblings[index]` is `block`; some blocks look at their neighbors.
pub fn write_block<'a>(
    block: &'a Block<'a>,
    siblings: &'a [Block<'a>],
    index: usize,
    parent: Parent,
    f: &mut MarkdownFormatter<'_, 'a>,
) {
    let is_empty_note =
        matches!(block, Block::FootnoteDefinition(note) if note.children.is_empty());
    if !is_empty_note && is_ignored(siblings, index, f) {
        if matches!(block, Block::CodeBlock(code) if matches!(code.kind, CodeBlockKind::Indented)) {
            write!(f, text("    "));
        }
        if parent == Parent::Root
            && (matches!(block, Block::List(_))
                || matches!(block, Block::CodeBlock(_)) && !is_indented_code(block))
            && f.context().slice(block.span()).trim_end().contains('\n')
            && let Some(indent) = line_indent(block, f)
        {
            write!(f, text(indent));
        }
        let is_quoted = matches!(parent, Parent::Container { .. });
        write_verbatim(without_quoted_blanks(block.span(), is_quoted, f), f);
        return;
    }
    match block {
        Block::Paragraph(p) if python_block::is_python_block(p, f) => {
            python_block::write_python_block(p, f);
        }
        Block::Paragraph(p) => {
            let below_definition = index > 0
                && matches!(siblings[index - 1], Block::Definition(_))
                && !f.context().has_blank_between(siblings[index - 1].span().end, p.span.start);
            if below_definition
                && !matches!(p.children.first(), Some(Inline::Text(_)))
                && line_shape::line_opens_block(
                    f.context().slice(p.span).lines().next().unwrap_or_default(),
                    true,
                )
            {
                write!(f, text("    "));
            }
            let after_checkbox = matches!(parent, Parent::ListItem { after_checkbox: true, .. });
            let parent = inline::InlineParent {
                paragraph: true,
                first_in_container: matches!(parent, Parent::Container { .. }) && index == 0,
                first_in_document: front_matter_risk(parent, siblings, index, f),
                after_checkbox,
                ..inline::InlineParent::default()
            };
            if let Some(rest) = write_option_lines(p, f) {
                if !rest.is_empty() {
                    write!(f, hard_line_break());
                    inline::write_inlines(
                        rest,
                        inline::InlineParent { first_in_container: false, ..parent },
                        f,
                    );
                }
                return;
            }
            f.context().behind_checkbox().set(after_checkbox);
            inline::write_inlines(&p.children, parent, f);
            f.context().behind_checkbox().set(false);
        }
        Block::Heading(h)
            if index > 0
                && matches!(h.kind, HeadingKind::Setext { .. })
                && matches!(siblings[index - 1], Block::Definition(_))
                && !f.context().has_blank_between(siblings[index - 1].span().end, h.span.start)
                && line_shape::first_line_opens_block(&h.children, f) =>
        {
            write!(f, text("    "));
            write_heading(h, false, f);
        }
        Block::Heading(h) => write_heading(h, front_matter_risk(parent, siblings, index, f), f),
        Block::ThematicBreak(rule)
            if index > 0
                && matches!(siblings[index - 1], Block::Liquid(_))
                && !f.context().slice(rule.span).trim().trim_matches('-').is_empty()
                && !f
                    .context()
                    .has_blank_between(siblings[index - 1].span().end, rule.span.start) =>
        {
            let lines = f.context().slice(rule.span).trim_start().starts_with('_');
            write!(f, token(if lines { "___" } else { "***" }));
        }
        Block::ThematicBreak(_) => write_thematic_break(siblings, index, parent, f),
        Block::List(list)
            if index > 0
                && matches!(siblings[index - 1], Block::Liquid(_))
                && opens_below_its_marker(list, f)
                && !f
                    .context()
                    .has_blank_between(siblings[index - 1].span().end, list.span.start) =>
        {
            write_kept_directive(&siblings[index..=index], f);
        }
        Block::HtmlBlock(h) if is_behind_tag_below_list(&siblings[..index]) => {
            write_html_block(h, parent == Parent::Root && index + 1 == siblings.len(), 1, f);
        }
        Block::CodeBlock(code)
            if index > 0
                && is_indented_code(block)
                && below_an_open_line(siblings, index, false, f) =>
        {
            write!(f, text("    "));
            write_verbatim(code.span, f);
        }
        Block::CodeBlock(c) => code::write_code_block(c, f),
        Block::HtmlBlock(h) => {
            let is_last_in_root = parent == Parent::Root && index + 1 == siblings.len();
            let max_indent = match (index.checked_sub(1), parent) {
                (None, Parent::ListItem { .. }) => 0,
                (Some(previous), _) if matches!(siblings[previous], Block::List(_)) => 1,
                _ => usize::MAX,
            };
            write_html_block(h, is_last_in_root, max_indent, f);
        }
        Block::Blockquote(q) => blockquote::write_blockquote(q, siblings, index, f),
        Block::List(l) => list::write_list(l, siblings, index, f),
        Block::Definition(d) if below_an_open_line(siblings, index, true, f) => {
            write_verbatim(d.span, f);
        }
        Block::Definition(d) => link::write_definition(d, f),
        Block::MathBlock(m) => write_math_block(m, f),
        Block::Liquid(l) => write_liquid_block(l, f),
        Block::ContainerDirective(d) => {
            // Fence lines are verbatim (dialects disagree on their grammar); children are markdown.
            // A blank line after the opener / before the closer stays (Docusaurus style).
            let blank_between = |a: u32, b: u32| f.context().has_blank_between(a, b);
            // A list item without empty lines gets none from a directive in it
            let tight = match parent {
                Parent::ListItem { loose, .. } => !loose,
                Parent::Container { .. } => f.context().in_tight_item().get(),
                Parent::Root => false,
            } && !blank_between(d.opening.end, d.span.end);
            let after_opening = d.children.first().is_some_and(|first| {
                blank_between(d.opening.end, first.span().start)
                    || !tight && ends_directive_line(first, f)
            });
            let before_closing = d.closing.is_some_and(|closing| {
                let before = d.children.last().map_or(d.opening.end, |last| last.span().end);
                let continues_opening = !after_opening
                    && matches!(d.children.as_slice(), [Block::CodeBlock(code)] if matches!(code.kind, CodeBlockKind::Indented));
                blank_between(before, closing.start)
                    || !tight && !continues_opening && ends_before_directive_line(&d.children)
            });
            let lazy = d
                .closing
                .filter(|_| !before_closing)
                .and_then(|closing| Some((last_list_paragraph_end(&d.children)?, closing)));
            let enclosing = f.context().lazy_closing_fence().replace(lazy);
            let ends = f.context().directive_ends();
            let next = ends.get(ends.partition_point(|&end| end < d.opening.end));
            let before_end = d.children.is_empty()
                && !before_closing
                && next.is_some_and(|&end| {
                    let gap = f.context().source_text().slice_range(d.opening.end, end);
                    gap.matches('\n').count() == 1
                });
            write_directive_line(d.opening, d.children.first(), before_end, f);
            if !d.children.is_empty() {
                super::write_gap(after_opening, f);
                let inner = Parent::Container { top_level: parent.is_top_level() };
                let source = &f.context().source_text().as_str()[..d.opening.start as usize];
                let line = &source[source.rfind('\n').map_or(0, |at| at + 1)..];
                let column = line.bytes().fold(0, |column, byte| {
                    column + if byte == b'\t' { 4 - column % 4 } else { 1 }
                });
                let outer = f.context().in_directive().get();
                let opening = f.context().slice(d.opening);
                let colons = opening.len() - opening.trim_start_matches(':').len();
                f.context().in_directive().set(Some(DirectiveAround {
                    column,
                    quotes: f.context().quotes(),
                    colons: outer.map_or(colons, |outer| outer.colons.min(colons)),
                }));
                let outer_tight = f.context().in_tight_item().replace(tight);
                write_blocks(&d.children, inner, f);
                f.context().in_directive().set(outer);
                f.context().in_tight_item().set(outer_tight);
            }
            let unprinted = f.context().lazy_closing_fence().replace(enclosing);
            let printed_in_list = lazy.is_some() && unprinted.is_none();
            if let Some(closing) = d.closing.filter(|_| !printed_in_list) {
                super::write_gap(before_closing, f);
                write_directive_line(closing, siblings.get(index + 1), false, f);
            }
        }
        Block::Table(t) => table::write_table(t, f),
        Block::FootnoteDefinition(d) => write_footnote_definition(d, f),
        // MDX stays verbatim
        Block::MdxEsm(_) | Block::MdxExpression(_) | Block::MdxJsx(_) => {
            write_verbatim(block.span(), f);
        }
    }
}

fn ends_directive_line(first: &Block<'_>, f: &MarkdownFormatter<'_, '_>) -> bool {
    match first {
        Block::Blockquote(_) | Block::Table(_) | Block::MathBlock(_) => true,
        Block::CodeBlock(code) => matches!(code.kind, CodeBlockKind::Fenced { .. }),
        Block::Heading(heading) => matches!(heading.kind, HeadingKind::Atx),
        Block::ThematicBreak(rule) => !f.context().slice(rule.span).trim_start().starts_with('-'),
        Block::List(list) => list.children.first().is_some_and(|item| {
            !item.children.is_empty()
                && (matches!(list.marker, ListMarker::Bullet { .. })
                    || lexical::ordered_number(f.context().slice(item.marker)) == Some(1))
        }),
        _ => false,
    }
}

fn ends_before_directive_line(blocks: &[Block<'_>]) -> bool {
    let Some((last, before)) = blocks.split_last() else { return false };
    match last {
        Block::CodeBlock(_) | Block::Heading(_) | Block::ThematicBreak(_) | Block::MathBlock(_) => {
            true
        }
        Block::ContainerDirective(d) => {
            d.closing.is_none() && ends_before_directive_line(&d.children)
        }
        Block::Definition(_) => {
            before.last().is_some_and(|block| !matches!(block, Block::Definition(_)))
        }
        _ => false,
    }
}

/// `line` as written, apart from its trailing spaces: two or more stay where a reader without directives
/// sees a hard break, before a line that continues the paragraph (`before_end`: the directive's own end).
fn write_directive_line(
    line: Span,
    next: Option<&Block<'_>>,
    before_end: bool,
    f: &mut MarkdownFormatter<'_, '_>,
) {
    let raw = f.context().slice(line).trim_end_matches('\n');
    let printed = raw.trim_end_matches([' ', '\t']);
    write!(f, text(printed));
    let breaks = raw[printed.len()..].len() > 1
        && raw[printed.len()..].bytes().all(|b| b == b' ')
        && (before_end
            || next.is_some_and(|next| {
                let is_text = match next {
                    Block::Paragraph(_) | Block::Definition(_) | Block::ContainerDirective(_) => {
                        true
                    }
                    // Only a list from number 1 ends a paragraph
                    Block::List(list) => {
                        matches!(list.marker, ListMarker::Ordered { .. })
                            && list::marker_number(&list.children[0], f) != 1
                    }
                    Block::CodeBlock(code) => matches!(code.kind, CodeBlockKind::Indented),
                    Block::HtmlBlock(html) => html.kind == 7,
                    Block::Heading(heading) => !matches!(heading.kind, HeadingKind::Atx),
                    _ => false,
                };
                is_text && !f.context().has_blank_between(line.end, next.span().start)
            }));
    if breaks {
        write!(f, token("  "));
    }
}

fn last_list_paragraph_end(blocks: &[Block<'_>]) -> Option<u32> {
    let Block::List(list) = blocks.last()? else { return None };
    let item = list.children.last()?;
    match item.children.last()? {
        Block::Paragraph(paragraph) => Some(paragraph.span.end),
        _ => None,
    }
}

/// `siblings[index]` is the document's first block,
/// and printed from its first line on it would be read as front matter on the next parse:
/// `spec::parse_front_matter` closes it on the source's later lines,
/// or a `---` thematic break sibling closes it once printed.
fn front_matter_risk(
    parent: Parent,
    siblings: &[Block<'_>],
    index: usize,
    f: &MarkdownFormatter<'_, '_>,
) -> bool {
    if parent != Parent::Root || index != 0 || f.context().has_front_matter() {
        return false;
    }
    let source = f.context().source_text().as_str();
    let head = &source[siblings[0].span().start as usize..];
    let opens = head.starts_with("---") || head.starts_with("+++");
    let flat =
        || head.lines().map(|line| line.trim_start_matches(' ')).collect::<Vec<_>>().join("\n");
    parse_page_front_matter(head).is_some()
        || (opens && parse_page_front_matter(&flat()).is_some())
        || (head.starts_with("---")
            && siblings.iter().skip(1).any(|b| matches!(b, Block::ThematicBreak(_))))
}

/// ATX headings normalize to `#`s + one space;
/// setext headings keep their underline verbatim (length included).
fn write_heading<'a>(
    heading: &'a Heading<'a>,
    first_in_document: bool,
    f: &mut MarkdownFormatter<'_, 'a>,
) {
    match &heading.kind {
        HeadingKind::Atx => {
            const HASHES: &str = "######";
            // `space` dies at the line break, so an empty heading is just its `#`s
            write!(f, [text(&HASHES[..usize::from(heading.level)]), space()]);
            // An ATX heading never wraps
            with_depth(f, MarkdownFormatContext::no_wrap_depth, |f| {
                inline::write_inlines(&heading.children, inline::InlineParent::default(), f);
            });
            if let [first, .., last] | [first @ last] = heading.children.as_slice() {
                let source = f.context().source_text();
                let content = source.slice_range(first.span().start, last.span().end);
                if ends_in_closing_hashes(content) {
                    write!(f, token(" #"));
                }
            }
        }
        HeadingKind::Setext { underline, .. } => {
            // Multi-line like a paragraph: its source lines get the paragraph's line rules
            let parent = inline::InlineParent {
                paragraph: true,
                first_in_document,
                ..inline::InlineParent::default()
            };
            inline::write_inlines(&heading.children, parent, f);
            let raw = f.context().slice(*underline);
            write!(f, [hard_line_break(), text(raw.trim_end())]);
        }
    }
}

/// `[^label]: ` + content, aligned by 4.
/// A lone paragraph that prints as one line stays on the label's line (under `always` the group decides),
/// anything else starts on the next line (DIVERGENCES.md#footnote-kept-line-break).
fn write_footnote_definition<'a>(
    def: &'a FootnoteDefinition<'a>,
    f: &mut MarkdownFormatter<'_, 'a>,
) {
    write!(f, [token("[^"), text(f.context().slice(def.label)), token("]:")]);
    let children = &def.children;
    // `[^1]:` alone is a definition without content
    let [first_child, ..] = children.as_slice() else { return };
    let parent = Parent::Container { top_level: false };
    f.context().enter_container(Container::Footnote);
    let first_end = kept(children, 0, f).map_or(0, |kept| kept.end());
    let first = format_with(|f| {
        if write_kept(children, 0, f).is_none() {
            write_block(first_child, children, 0, parent, f);
        }
    })
    .memoized();
    let on_label_line = matches!(children.as_slice(), [Block::Paragraph(_)])
        && f.options().prose_wrap != ProseWrap::Always
        && !first.inspect(f).will_break();
    let body = format_with(|f| {
        if on_label_line {
            write!(f, [space(), first]);
        } else if is_indented_code(first_child) {
            write!(f, [hard_line_break(), first]);
        } else {
            write!(f, group(&format_args!(soft_line_break_or_space(), first)));
        }
        let mut index = first_end + 1;
        while index < children.len() {
            write_gap(children, index, parent, f);
            index = write_kept(children, index, f).unwrap_or_else(|| {
                write_block(&children[index], children, index, parent, f);
                index
            }) + 1;
        }
    });
    // Also on the label's line: the 4-space guard of a block-start-looking line counts from the content column
    write!(f, space_align(4, &mark_as_root(&body)));
    f.context().leave_container();
}

/// `---`, except inside a list
/// (alternating with `***` by the list's sibling parity so the marker never collides with a bullet)
/// and as the first block of a document without front matter (`***`, so it never reads as front matter).
fn write_thematic_break(
    siblings: &[Block<'_>],
    index: usize,
    parent: Parent,
    f: &mut MarkdownFormatter<'_, '_>,
) {
    let frame = f.context().lists().borrow().last().copied();
    let star = match frame {
        None => index == 0 && parent == Parent::Root && !f.context().has_front_matter(),
        Some(frame) => {
            !frame.alternate_marker
                || index > 0 && matches!(siblings[index - 1], Block::Paragraph(_))
        }
    };
    write!(f, token(if star { "***" } else { "---" }));
}

/// HTML blocks are verbatim, line by line.
///
/// Comments re-indent at the current indention;
/// anything else goes through literal lines anchored at the current indention, which keep a line's trailing whitespace.
fn write_html_block<'a>(
    html: &'a HtmlBlock<'a>,
    is_last_in_root: bool,
    max_indent: usize,
    f: &mut MarkdownFormatter<'_, 'a>,
) {
    let mut value = join_pieces(&html.lines, f);
    if is_last_in_root || value.ends_with('\n') && f.context().quotes() > 0 {
        value = value.trim_end_matches(['\n', ' ', '\t']);
    }
    let indent = value.len() - value.trim_start_matches(' ').len();
    value = &value[indent.saturating_sub(max_indent)..];
    if is_html_comment(value) {
        write_indented_lines(value, f);
        return;
    }
    value = value.trim_end_matches([' ', '\t']);
    // micromark keeps the closing line ending as content in a few shapes (`HtmlBlock::trailing_newline`);
    // Prettier prints it, and the block gains a line on every pass. It is not printed.
    write!(
        f,
        mark_as_root(&format_with(|f| {
            let lines: Vec<&str> = value.split('\n').collect();
            let last = lines.len() - 1;
            for (i, line) in lines.into_iter().enumerate() {
                if i > 0 {
                    write!(f, literal_line_break());
                }
                let is_blank = line.trim_matches([' ', '\t']).is_empty();
                if !(line.is_empty() || is_blank && f.context().in_footnote()) {
                    write!(f, text(line));
                } else if i < last {
                    write!(f, token(""));
                }
            }
        }))
    );
}

/// `$$` fences are normalized; the content is verbatim.
fn write_math_block<'a>(math: &'a MathBlock<'a>, f: &mut MarkdownFormatter<'_, 'a>) {
    if is_open_math(math, f.context().source_text().as_str()) {
        write_open_math(math, f);
        return;
    }
    write!(f, token("$$"));
    if let Some(meta) = math.meta {
        let raw = f.context().slice(meta);
        write!(f, [token(" "), text(raw)]);
    }
    write!(f, hard_line_break());
    if !math.lines.is_empty() {
        write_indented_lines(join_pieces(&math.lines, f), f);
        // As for code: a trailing blank line must survive
        // (`hard_line_break` would print nothing after it)
        write!(f, exact_line_breaks(1));
    }
    write!(f, [token("$$"), text(closing_label(math, f.context().source_text().as_str()))]);
}

fn closing_label<'a>(math: &MathBlock<'_>, source: &'a str) -> &'a str {
    let end = math.span.start as usize + math.span.slice(source).trim_end().len();
    let start = source[..end].rfind('\n').map_or(0, |at| at + 1);
    let line = source[start..].lines().next().unwrap_or_default();
    math_label(line.trim_start_matches([' ', '\t', '>'])).unwrap_or_default()
}

fn write_open_math<'a>(math: &'a MathBlock<'a>, f: &mut MarkdownFormatter<'_, 'a>) {
    let source = f.context().slice(math.span);
    let first = source.lines().next().unwrap_or(source);
    write!(f, text(first.trim_end()));
    let lines = join_pieces(&math.lines, f).trim_end();
    if !lines.is_empty() {
        write!(f, hard_line_break());
        write_indented_lines(lines, f);
    }
}

/// A `{% %}` / `{{ }}` tag standing alone is verbatim, line by line.
fn write_liquid_block<'a>(liquid: &'a Liquid<'a>, f: &mut MarkdownFormatter<'_, 'a>) {
    let tag = join_pieces(&liquid.pieces, f);
    if tag.lines().any(|line| line.ends_with("  ")) {
        write!(
            f,
            mark_as_root(&format_with(|f| write_lines(tag.split('\n'), literal_line_break(), f)))
        );
        return;
    }
    write_indented_lines(tag, f);
}

/// Prettier's comment test for HTML values: `<!--` ... `-->` as the whole value.
pub fn is_html_comment(value: &str) -> bool {
    value.starts_with("<!--") && value.ends_with("-->")
}

#[cfg(test)]
mod before {
    use super::*;
    use crate::generate::seen;

    pub fn compare_tagged_list_end(
        siblings: &[Block<'_>],
        index: usize,
        ctx: &MarkdownFormatContext<'_>,
        end: Option<usize>,
    ) {
        let source = ctx.source_text().as_str();
        let alone = TaggedLists::default().list_end(siblings, index, ctx);
        assert_eq!(end, alone, "block {index} of {source:?}");
        if let Some(old) = old_tagged_list_end(siblings, index, ctx) {
            assert!(end.is_some_and(|end| end <= old), "block {index} of {source:?}");
        }
        if end.is_some() {
            seen("tagged list");
        }
    }

    pub fn compare_ignored_range(
        blocks: &[Block<'_>],
        index: usize,
        parent: Parent,
        f: &MarkdownFormatter<'_, '_>,
        ignored: Option<usize>,
    ) {
        let old = if parent.is_top_level() { old_ignore_range_end(blocks, index, f) } else { None };
        let source = f.context().source_text().as_str();
        assert_eq!(ignored, old, "block {index} of {source:?}");
        if ignored.is_some() {
            seen("ignored range");
        }
    }

    fn old_tagged_list_end(
        siblings: &[Block<'_>],
        index: usize,
        ctx: &MarkdownFormatContext<'_>,
    ) -> Option<usize> {
        let source = ctx.source_text().as_str();
        let indent = |block: &Block<'_>| {
            let start = block.span().start;
            let text = &source[start as usize..];
            column_of(source, start) + text.len() - text.trim_start_matches(' ').len()
        };
        let list = indent(siblings.get(index).filter(|block| matches!(block, Block::List(_)))?);
        let inside = |block: &Block<'_>| indent(block) > list + 1;
        let pairs = siblings[index..]
            .windows(2)
            .take_while(|pair| {
                matches!(pair[1], Block::List(_) | Block::Liquid(_))
                    || inside(&pair[1])
                    || !ctx.has_blank_between(pair[0].span().end, pair[1].span().start)
            })
            .count();
        siblings[index..=index + pairs]
            .windows(2)
            .any(|pair| matches!(pair[0], Block::Liquid(_)) && inside(&pair[1]))
            .then_some(index + pairs)
    }

    fn old_ignore_range_end(
        blocks: &[Block<'_>],
        index: usize,
        f: &MarkdownFormatter<'_, '_>,
    ) -> Option<usize> {
        if ignore_kind(&blocks[index], f) != Some(IgnoreKind::Start) {
            return None;
        }
        (index + 1..blocks.len()).find(|&i| ignore_kind(&blocks[i], f) == Some(IgnoreKind::End))
    }
}
