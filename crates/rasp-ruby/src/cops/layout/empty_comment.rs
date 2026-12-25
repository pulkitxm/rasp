use crate::cop::{Cop, CopDef, Cx};
use crate::file::Comment;
use crate::source::{Range, RubyStr};
use crate::util::{Space, by_whole_lines, with_surrounding_space};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(EmptyComment),
    ..CopDef::new("Layout/EmptyComment")
};

struct EmptyComment;

fn is_empty_comment(cx: &Cx<'_>, comment: Comment<'_>) -> bool {
    let text = comment.text().strip_ws();
    text == "#"
        || (!cx.config.truthy("AllowBorderComment")
            && !text.is_empty()
            && text.chars().all(|c| c == '#'))
}

fn is_continued(first: &Comment<'_>, second: &Comment<'_>) -> bool {
    first.line() + 1 == second.line() && first.range.column() == second.range.column()
}

fn removed_range<'a>(cx: &Cx<'a>, comment: Range<'a>) -> Range<'a> {
    let line_start = cx.src.line_start(comment.line());
    if cx.src.slice(line_start, comment.begin_pos()).is_blank() {
        by_whole_lines(comment, true)
    } else {
        with_surrounding_space(comment, Space::BOTH.no_newlines())
    }
}

impl<'a> Cop<'a> for EmptyComment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let is_margin_allowed = cx.config.truthy("AllowMarginComment");
        let groups = cx
            .comments
            .chunk_by(|first, second| is_margin_allowed && is_continued(first, second));
        for group in groups.filter(|group| group.iter().all(|&c| is_empty_comment(cx, c))) {
            for comment in group {
                cx.add(*comment, "Source code comment is empty.", |fix| {
                    fix.remove(removed_range(cx, comment.range));
                });
            }
        }
    }
}
