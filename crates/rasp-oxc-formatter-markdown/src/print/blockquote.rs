//! Blockquotes: `> ` before the first line, then before every line the body breaks into
//! (`prefix_align`; a blank line inside prints as `>`).

use oxc_formatter_core::{
    builders::{hard_line_break, mark_as_root, prefix_align, token},
    write,
};
use oxc_markdown_parser::ast::{Block, Blockquote};

use crate::context::Container;

use super::{MarkdownFormatter, block, format_with};

pub fn write_blockquote<'a>(
    quote: &'a Blockquote<'a>,
    siblings: &'a [Block<'a>],
    index: usize,
    f: &mut MarkdownFormatter<'_, 'a>,
) {
    // An empty one is `>`: the printer never trims a trailing space
    if quote.children.is_empty() {
        write!(f, ">");
        return;
    }
    let body = format_with(|f| {
        block::write_blocks(&quote.children, block::Parent::Container { top_level: false }, f);
    });
    let source = f.context().source_text().as_str();
    let starts_blank = index.checked_sub(1).is_some_and(|above| {
        tag_line(&siblings[above], source).is_some_and(|(tag, _, below)| {
            let end = below + line_at(source, below).len();
            quote.children[0].span().start as usize >= end
                && is_blank_quote_line(line_at(source, below), tag)
        })
    });
    let ends_blank = siblings.get(index + 1).is_some_and(|below| {
        tag_line(below, source).is_some_and(|(tag, start, _)| {
            let above = source[..start.saturating_sub(1)].rfind('\n').map_or(0, |at| at + 1);
            quote.children.last().is_some_and(|last| last.span().end as usize <= above)
                && is_blank_quote_line(line_at(source, above), tag)
        })
    });
    if starts_blank {
        write!(f, [token(">"), hard_line_break()]);
    }
    f.context().enter_container(Container::Quote);
    // The prefixed column is the root that verbatim continuation lines return to
    write!(f, ["> ", prefix_align(&"> ", &mark_as_root(&body))]);
    f.context().leave_container();
    if ends_blank {
        write!(f, [hard_line_break(), token(">")]);
    }
}

fn tag_line<'s>(block: &Block<'_>, source: &'s str) -> Option<(&'s str, usize, usize)> {
    let Block::Liquid(tag) = block else { return None };
    let start = source[..tag.span.start as usize].rfind('\n').map_or(0, |at| at + 1);
    let below = tag.span.end as usize + line_at(source, tag.span.end as usize).len();
    Some((&source[start..tag.span.start as usize], start, below))
}

fn line_at(source: &str, start: usize) -> &str {
    source[start..].split_inclusive('\n').next().unwrap_or_default()
}

fn is_blank_quote_line(line: &str, tag: &str) -> bool {
    line.trim_matches([' ', '\t', '>', '\n']).is_empty()
        && line.matches('>').count() > tag.matches('>').count()
}
