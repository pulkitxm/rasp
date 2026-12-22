use std::ops::Range;

use oxc_markdown_parser::{Span, ast::Block};

use crate::{format::ParsedMarkdown, snippets::has_snippet_line};

impl ParsedMarkdown<'_> {
    pub fn verbatim_lines(&self, is_fragment: impl Fn(&str) -> bool) -> Vec<Range<usize>> {
        let mut spans = Vec::new();
        collect_html(&self.root.children, &mut spans);
        let newlines: Vec<usize> = if spans.is_empty() {
            Vec::new()
        } else {
            memchr::memchr_iter(b'\n', self.source.as_bytes()).collect()
        };
        let line_of = |offset: usize| newlines.partition_point(|newline| *newline < offset);
        let mut kept: Vec<Range<usize>> = spans
            .into_iter()
            .map(|span| {
                let start = span.start as usize;
                let text = span.slice(self.source).trim_end_matches('\n');
                line_of(start)..line_of(start + text.len()) + 1
            })
            .collect();
        let fenced =
            fenced_lines(self.source, &kept, |code| has_snippet_line(code) || is_fragment(code));
        kept.extend(fenced);
        kept
    }
}

fn collect_html(blocks: &[Block<'_>], spans: &mut Vec<Span>) {
    for block in blocks {
        match block {
            Block::HtmlBlock(html) => spans.push(html.span),
            Block::Blockquote(quote) => collect_html(&quote.children, spans),
            Block::List(list) => {
                for item in &list.children {
                    collect_html(&item.children, spans);
                }
            }
            Block::FootnoteDefinition(footnote) => collect_html(&footnote.children, spans),
            Block::ContainerDirective(directive) => collect_html(&directive.children, spans),
            _ => {}
        }
    }
}

fn fence_of(line: &str) -> Option<(char, usize, &str)> {
    let line = line.trim_start();
    let marker = line.chars().next().filter(|first| matches!(first, '`' | '~'))?;
    let rest = line.trim_start_matches(marker);
    let length = line.len() - rest.len();
    (length >= 3).then_some((marker, length, rest))
}

/// The lines of every fenced block, at any indention, whose code `keeps` accepts.
fn fenced_lines(
    source: &str,
    html: &[Range<usize>],
    keeps: impl Fn(&str) -> bool,
) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut open: Option<(char, usize, usize, usize)> = None;
    let mut html = html.iter().peekable();
    let mut offset = 0;
    for (index, line) in source.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += line.len();
        while html.next_if(|range| range.end <= index).is_some() {}
        if html.peek().is_some_and(|range| range.contains(&index)) {
            continue;
        }
        let Some((marker, length, rest)) = fence_of(line) else { continue };
        match open {
            None => open = Some((marker, length, index, offset)),
            Some((opening, least, first, code)) => {
                if marker == opening && length >= least && rest.trim().is_empty() {
                    if keeps(&source[code..start]) {
                        found.push(first..index + 1);
                    }
                    open = None;
                }
            }
        }
    }
    found
}
