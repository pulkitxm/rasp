use std::ops::Range;

use oxc_markdown_parser::ast::{Block, Root};

pub fn join_tag_lines(
    root: &Root<'_>,
    source: &str,
    outside: &[usize],
) -> Option<(String, Vec<usize>)> {
    let mut tags = Vec::new();
    visit(&root.children, None, &mut |block, _| {
        if let Block::HtmlBlock(html) = block
            && html.kind == 7
        {
            tags.push(html.span.start as usize);
        }
    });
    if tags.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    visit(&root.children, None, &mut |block, outermost| {
        let Block::Paragraph(paragraph) = block else { return };
        let Some(line_end) = source[paragraph.span.end as usize..].find('\n') else { return };
        let next = paragraph.span.end as usize + line_end + 1;
        let next_end = source[next..].find('\n').map_or(source.len(), |at| next + at);
        if let Some(&tag) = tags.iter().find(|&&tag| (next..next_end).contains(&tag)) {
            let start = paragraph.span.start as usize;
            let line_start = source[..start].rfind('\n').map_or(0, |at| at + 1);
            let before_text = &source[line_start..start];
            let before_tag = &source[next..tag];
            let opens_nothing = before_tag.chars().all(|c| matches!(c, ' ' | '\t' | '>'))
                && before_tag.matches('>').count() <= before_text.matches('>').count();
            if opens_nothing {
                let is_outside = match outermost {
                    Some(Block::Blockquote(_)) => !before_tag.contains('>'),
                    Some(Block::List(_)) => before_tag.is_empty(),
                    _ => false,
                };
                lines.push((next, tag, before_text, is_outside));
            }
        }
    });
    let mut joined = String::with_capacity(source.len());
    let mut moved = Vec::new();
    let copy = |joined: &mut String, moved: &mut Vec<usize>, part: Range<usize>| {
        let known = outside.iter().filter(|tag| part.contains(tag));
        moved.extend(known.map(|tag| joined.len() + tag - part.start));
        joined.push_str(&source[part]);
    };
    let mut copied = 0;
    for (next, tag, before_text, is_outside) in lines {
        copy(&mut joined, &mut moved, copied..next);
        joined.extend(before_text.chars().map(|c| if matches!(c, '>' | '\t') { c } else { ' ' }));
        if is_outside {
            moved.push(joined.len());
        }
        copied = tag;
    }
    copy(&mut joined, &mut moved, copied..source.len());
    (joined != source).then_some((joined, moved))
}

pub fn visit<'b, 'a>(
    blocks: &'b [Block<'a>],
    outermost: Option<&'b Block<'a>>,
    on_block: &mut impl FnMut(&'b Block<'a>, Option<&'b Block<'a>>),
) {
    for block in blocks {
        on_block(block, outermost);
        let outermost = outermost.or(Some(block));
        match block {
            Block::Blockquote(quote) => visit(&quote.children, outermost, on_block),
            Block::List(list) => {
                for item in &list.children {
                    visit(&item.children, outermost, on_block);
                }
            }
            Block::ContainerDirective(directive) => visit(&directive.children, outermost, on_block),
            Block::FootnoteDefinition(definition) => {
                visit(&definition.children, outermost, on_block);
            }
            _ => {}
        }
    }
}
