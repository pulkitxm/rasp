use crate::alignment::correct;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::is_blank_line;
use crate::file::Comment;
use crate::source::RubyStr;
use crate::util::{is_comment_line, signed};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(CommentIndentation),
    ..CopDef::new("Layout/CommentIndentation")
};

struct CommentIndentation;

crate::regexes! {
    LESS_INDENTED = r"\A\s*(end\b|[)}\]])";
    ACCESS_MODIFIER = r"\A\s*(private|protected|public)\s*(#.*)?\z";
    TWO_ALTERNATIVES = r"^\s*(else|elsif|when|in|rescue|ensure)\b";
}

fn is_own_line(cx: &Cx<'_>, comment: Comment<'_>) -> bool {
    is_comment_line(cx.line(comment.line()))
}

fn wanted_column(cx: &Cx<'_>, next_line: &str) -> usize {
    let modifiers = cx.all.for_cop("Layout/AccessModifierIndentation");
    let is_outdented = modifiers.str("EnforcedStyle") == Some("outdent");
    let is_less_indented =
        LESS_INDENTED.is_match(next_line) || (is_outdented && ACCESS_MODIFIER.is_match(next_line));
    let width = if is_less_indented {
        cx.indentation_width()
    } else {
        0
    };
    next_line.indentation() + width
}

fn is_aligned_with_preceding(cx: &Cx<'_>, index: usize, column: usize) -> bool {
    cx.config.truthy("AllowForAlignment")
        && cx.comments[..index]
            .iter()
            .rfind(|&&comment| !is_own_line(cx, comment))
            .is_some_and(|comment| comment.range.column() == column)
}

fn is_same_block(cx: &Cx<'_>, above: Comment<'_>, below: Comment<'_>) -> bool {
    above.range.column() == below.range.column()
        && is_own_line(cx, above)
        && (above.line() + 1..below.line()).all(|line| is_blank_line(cx, line))
}

fn check<'a>(cx: &Cx<'a>, index: usize) {
    let comment = cx.comments[index];
    if !is_own_line(cx, comment) {
        return;
    }
    let next_line = (comment.line() + 1..=cx.line_count())
        .map(|line| cx.line(line))
        .find(|line| !line.is_blank());
    let column = comment.range.column();
    let mut wanted = next_line.map_or(0, |line| wanted_column(cx, line));
    let delta = signed(wanted) - signed(column);
    if delta == 0 {
        return;
    }
    if next_line.is_some_and(|line| TWO_ALTERNATIVES.is_match(line)) {
        wanted += cx.indentation_width();
    }
    if column == wanted || is_aligned_with_preceding(cx, index, column) {
        return;
    }
    let message = format!("Incorrect indentation detected (column {column} instead of {wanted}).");
    cx.add(comment, message, |fix| {
        for pair in cx.comments[..=index].windows(2).rev() {
            if !is_same_block(cx, pair[0], pair[1]) {
                break;
            }
            correct(cx, fix, pair[0].range, delta);
        }
        correct(cx, fix, comment.range, delta);
    });
}

impl<'a> Cop<'a> for CommentIndentation {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for index in 0..cx.comments.len() {
            check(cx, index);
        }
    }
}
