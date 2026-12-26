use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::{Found, Source};
use crate::lint::checkstyle::tree::{Kind, Ref};
use crate::lint::checkstyle::whitespace::{generic_spaces, single_spaces};

pub fn generic_whitespace(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        found.run(generic_spaces);
        for at in source.tree.walk() {
            if is_bracket(source, at) && is_second_on_line(source, source.start(at)) {
                found.node(source, at, "Remove the space before this");
            }
        }
    })
}

fn is_bracket(source: &Source<'_, '_>, at: Ref) -> bool {
    match source.kind(at) {
        Kind::GenericStart => source.parent_kind(at) == Some(Kind::TypeArguments),
        Kind::GenericEnd => source.char_before(source.start(at)) != Some('>'),
        _ => false,
    }
}

fn is_second_on_line(source: &Source<'_, '_>, at: u32) -> bool {
    source.is_spaced_before(at) && source.char_before(at - 1).is_none()
}

pub fn single_space_separator(options: &mut Options<'_>) -> Check {
    let checks_comments = options.flag("validateComments", false);
    Box::new(move |source, found| {
        found.run(single_spaces);
        if checks_comments {
            comment_gaps(source, found);
        }
    })
}

fn comment_gaps(source: &Source<'_, '_>, found: &mut Found<'_>) {
    let text = source.file.source.as_bytes();
    let comments = source.file.single_comments(0, u32::MAX);
    let mut comments = comments.iter().peekable();
    while let Some(comment) = comments.next() {
        if is_wide_gap(source, comment.start) {
            found.token(comment.start, "Use one space here");
        }
        if source
            .file
            .text(comment.start, comment.end)
            .starts_with("/*")
        {
            let is_line = source.file.line(comment.start) == source.file.line(comment.end);
            let close = comment.end - 2 - u32::from(is_line);
            if close > comment.start && is_wide_gap(source, close) {
                found.token(close, "Use one space here");
            }
        }
        let rest = text.get(comment.end as usize..).unwrap_or_default();
        let gap = rest.iter().take_while(|byte| is_blank(**byte));
        let at = gap.fold(comment.end, |at, _| at + 1);
        let is_comment = comments.peek().is_some_and(|next| next.start == at);
        let after = text.get(at as usize);
        if !is_comment
            && after.is_some_and(|byte| !matches!(byte, b'\n' | b'\r'))
            && is_wide_gap(source, at)
        {
            found.token(at, "Use one space here");
        }
    }
}

fn is_wide_gap(source: &Source<'_, '_>, at: u32) -> bool {
    let line = source.file.line_start(source.file.line_index(at));
    let before = source.file.source.as_bytes().get(line..at as usize);
    let before = before.unwrap_or_default();
    let width = before.iter().rev().take_while(|byte| is_blank(**byte));
    let width = width.count();
    let is_wide = width > 1 || before.last() != Some(&b' ') && before.len() > 2;
    width > 0 && width < before.len() && is_wide
}

const fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0b | 0x0c)
}
