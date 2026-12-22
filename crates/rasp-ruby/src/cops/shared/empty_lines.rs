use crate::cop::Cx;
use crate::directive::Directive;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::is_comment_line;

#[must_use]
pub fn first_char<'a>(cx: &Cx<'a>, line: usize) -> Range<'a> {
    let begin = cx.src.line_start(line);
    cx.range(begin, begin + 1)
}

#[must_use]
pub fn is_blank_line(cx: &Cx<'_>, line: usize) -> bool {
    cx.line(line).is_blank()
}

#[must_use]
pub fn is_enable_directive(cx: &Cx<'_>, line: usize) -> bool {
    cx.comment_at_line(line)
        .is_some_and(|comment| Directive::new(comment).is_enabled())
}

#[must_use]
pub fn is_followed_by_blank_line(
    cx: &Cx<'_>,
    line: usize,
    is_allowed_comment: impl Fn(&Cx<'_>, usize) -> bool,
) -> bool {
    is_blank_line(cx, line + 1) || (is_allowed_comment(cx, line + 1) && is_blank_line(cx, line + 2))
}

pub fn insert_blank_line_after<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    range: Range<'a>,
    is_allowed_comment: impl Fn(&Cx<'_>, usize) -> bool,
) {
    let next = range.last_line() + 1;
    let after = cx
        .comment_at_line(next)
        .filter(|_| is_allowed_comment(cx, next))
        .map_or(range, |comment| comment.range);
    fix.insert_after(after, "\n");
}

#[must_use]
pub fn previous_line_ignoring_comments(cx: &Cx<'_>, line: usize) -> Option<usize> {
    (1..line)
        .rev()
        .find(|&number| !is_comment_line(cx.line(number)))
}
