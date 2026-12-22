use oxc_formatter_core::{builders::exact_line_breaks, write};
use oxc_markdown_parser::ast::{Block, CodeBlock, CodeBlockKind, Paragraph};

use super::{MarkdownFormatter, column_of, join_pieces, write_lines};

const CONTENT_INDENT: usize = 4;

pub fn is_python_block(paragraph: &Paragraph<'_>, f: &MarkdownFormatter<'_, '_>) -> bool {
    let lines = lines(paragraph, f);
    lines
        .array_windows()
        .any(|[(outer, title), (inner, _)]| opens_block(title) && *inner >= outer + CONTENT_INDENT)
}

pub fn nests_python_block(markdown: &str) -> bool {
    let mut title = None;
    let mut fence: Option<&str> = None;
    let mut in_item = false;
    let mut after_blank = true;
    for line in markdown.lines() {
        let (indent, text) = indent_after_quotes(line, 0);
        if text.is_empty() {
            after_blank = true;
            continue;
        }
        if let Some(open) = fence {
            if text.starts_with(open)
                && text.trim_end().bytes().all(|byte| byte == open.as_bytes()[0])
            {
                fence = None;
            }
            continue;
        }
        if title.is_some_and(|outer| indent >= outer + CONTENT_INDENT) {
            return true;
        }
        if indent < CONTENT_INDENT && (after_blank || starts_item(text)) {
            in_item = starts_item(text);
        }
        title = (in_item && indent >= CONTENT_INDENT && opens_block(text)).then_some(indent);
        fence = opening_fence(text);
        after_blank = false;
    }
    false
}

fn starts_item(line: &str) -> bool {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = match digits {
        0 => line.strip_prefix(['-', '*', '+']),
        _ => line[digits..].strip_prefix(['.', ')']),
    };
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

fn opening_fence(line: &str) -> Option<&str> {
    let first = line.bytes().next().filter(|byte| matches!(byte, b'`' | b'~'))?;
    let length = line.bytes().take_while(|byte| *byte == first).count();
    (length >= 3 && (first == b'~' || !line[length..].contains('`'))).then(|| &line[..length])
}

pub fn write_python_block<'a>(paragraph: &'a Paragraph<'a>, f: &mut MarkdownFormatter<'_, 'a>) {
    let lines: Vec<&'a str> = lines(paragraph, f)
        .into_iter()
        .map(|(indent, line)| f.allocator().alloc_str(&format!("{}{line}", " ".repeat(indent))))
        .collect();
    write_lines(lines, exact_line_breaks(1), f);
}

pub fn inner_code<'a>(
    siblings: &'a [Block<'a>],
    index: usize,
    f: &MarkdownFormatter<'_, '_>,
) -> Option<&'a CodeBlock<'a>> {
    match (&siblings[index - 1], &siblings[index]) {
        (Block::Paragraph(title), Block::CodeBlock(code))
            if matches!(code.kind, CodeBlockKind::Indented) && is_python_block(title, f) =>
        {
            Some(code)
        }
        _ => None,
    }
}

pub fn write_inner_gap(
    siblings: &[Block<'_>],
    index: usize,
    f: &mut MarkdownFormatter<'_, '_>,
) -> bool {
    let Some(code) = inner_code(siblings, index, f) else {
        return false;
    };
    let between =
        f.context().source_text().slice_range(siblings[index - 1].span().end, code.span.start);
    let breaks = between.bytes().filter(|byte| *byte == b'\n').count();
    write!(f, exact_line_breaks(breaks));
    true
}

pub fn write_inner_code<'a>(
    code: &'a CodeBlock<'a>,
    before: usize,
    after: usize,
    f: &mut MarkdownFormatter<'_, 'a>,
) {
    let lines: Vec<&'a str> = join_pieces(&code.lines, f)
        .split('\n')
        .map(|line| {
            let text = line.trim_start_matches(' ');
            let indent = (CONTENT_INDENT + line.len() - text.len() + after).saturating_sub(before);
            if text.is_empty() {
                text
            } else {
                f.allocator().alloc_str(&format!("{}{text}", " ".repeat(indent)))
            }
        })
        .collect();
    write_lines(lines, exact_line_breaks(1), f);
}

fn lines<'a>(paragraph: &Paragraph<'_>, f: &MarkdownFormatter<'_, 'a>) -> Vec<(usize, &'a str)> {
    let source = f.context().source_text().as_str();
    let column = column_of(source, paragraph.span.start);
    let quotes = source[..paragraph.span.start as usize]
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .matches('>')
        .count();
    f.context()
        .slice(paragraph.span)
        .split('\n')
        .enumerate()
        .map(|(index, line)| {
            if index == 0 {
                return (0, line);
            }
            let (indent, text) = indent_after_quotes(line, quotes);
            (indent.saturating_sub(column), text)
        })
        .collect()
}

fn indent_after_quotes(line: &str, quotes: usize) -> (usize, &str) {
    let mut column = 0;
    let mut open = quotes;
    for (at, byte) in line.bytes().enumerate() {
        match byte {
            b' ' => column += 1,
            b'\t' => column += 4 - column % 4,
            b'>' if open > 0 => {
                open -= 1;
                column += 1;
            }
            _ => return (column, &line[at..]),
        }
    }
    (column, "")
}

fn opens_block(line: &str) -> bool {
    let Some((marker, rest)) = ["!!!", "???+", "???", "///", "===!", "===+", "==="]
        .iter()
        .find_map(|marker| line.strip_prefix(marker).map(|rest| (*marker, rest)))
    else {
        return false;
    };
    let rest = rest.trim_start_matches(' ');
    if marker.starts_with('=') {
        rest.starts_with('"')
    } else {
        rest.starts_with(|first: char| first.is_ascii_alphabetic() || first == '"')
    }
}
