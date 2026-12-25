use std::cell::OnceCell;

use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::encoding_names::find_encoding;
use crate::cops::shared::magic_comment::{Keyword, MagicComment};
use crate::file::Comment;
use crate::rewriter::Corrector;
use crate::util::{Space, by_whole_lines, is_comment_line, with_surrounding_space};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(MisplacedMagicComment),
    ..CopDef::new("Lint/MisplacedMagicComment")
};

struct MisplacedMagicComment;

const MSG_ENCODING: &str = "The `encoding` magic comment is ignored unless placed on the first \
                            line (or below a shebang on the first line).";
const MSG_AFTER_CODE: &str = "The `frozen_string_literal` magic comment is ignored after any code.";
const MSG_ABOVE_SHEBANG: &str = "A magic comment above a shebang renders the shebang ineffective.";

fn known_encoding(comment: &MagicComment<'_>) -> Option<&'static str> {
    find_encoding(&comment.value(Keyword::Encoding)?)
}

fn encoding_of(comment: Comment<'_>) -> Option<&'static str> {
    known_encoding(&MagicComment::parse(comment.text())).filter(|name| *name != "internal")
}

fn is_magic_comment_shaped(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|rest| !rest.contains('#'))
}

fn effective_encoding_line(cx: &Cx<'_>) -> usize {
    if cx.line(1).starts_with("#!") { 2 } else { 1 }
}

fn starts_line(cx: &Cx<'_>, comment: Comment<'_>) -> bool {
    is_comment_line(cx.line(comment.line()))
}

fn first_other_line(cx: &Cx<'_>) -> usize {
    (1..=cx.src.line_count())
        .find(|&number| {
            let text = cx.line(number);
            !(number == 1 && text.starts_with("#!")) && !MagicComment::parse(text).is_valid()
        })
        .unwrap_or(usize::MAX)
}

fn is_misplaced_encoding(cx: &Cx<'_>, comment: Comment<'_>, first_other: usize) -> bool {
    let is_effective = comment.line() == effective_encoding_line(cx) && starts_line(cx, comment);
    !is_effective && comment.line() > first_other
}

fn effective_encoding_comment<'a>(cx: &Cx<'a>) -> Option<Comment<'a>> {
    let line = effective_encoding_line(cx);
    let mut first = cx
        .comments
        .iter()
        .copied()
        .take_while(|comment| comment.line() <= line);
    first.find(|&comment| {
        comment.line() == line
            && starts_line(cx, comment)
            && MagicComment::parse(comment.text()).is_specified(Keyword::Encoding)
    })
}

fn is_encoding_moving_in(cx: &Cx<'_>, first_other: usize) -> bool {
    effective_encoding_comment(cx).is_none()
        && cx.comments.iter().any(|&comment| {
            is_magic_comment_shaped(comment.text())
                && known_encoding(&MagicComment::parse(comment.text())).is_some()
                && is_misplaced_encoding(cx, comment, first_other)
        })
}

fn remove<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, comment: Comment<'a>) {
    fix.remove(if starts_line(cx, comment) {
        by_whole_lines(comment.range, true)
    } else {
        with_surrounding_space(comment.range, Space::LEFT)
    });
}

fn move_to<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, comment: Comment<'a>, line: usize) {
    remove(cx, fix, comment);
    let target = cx.src.line_range(line);
    if comment.line() < line {
        fix.insert_after(target, format!("\n{}", comment.text()));
    } else {
        fix.insert_before(target, format!("{}\n", comment.text()));
    }
}

fn check_encoding<'a>(cx: &Cx<'a>, comment: Comment<'a>, first_other: usize) {
    if !is_misplaced_encoding(cx, comment, first_other) {
        return;
    }
    cx.add(
        comment.range,
        MSG_ENCODING,
        |fix| match effective_encoding_comment(cx) {
            None => move_to(cx, fix, comment, effective_encoding_line(cx)),
            Some(effective) if encoding_of(effective) == encoding_of(comment) => {
                remove(cx, fix, comment);
            }
            Some(_) => {}
        },
    );
}

fn check_frozen_string_literal<'a>(
    cx: &Cx<'a>,
    comment: Comment<'a>,
    is_encoding_moving_in: impl Fn() -> bool,
) {
    cx.add(comment.range, MSG_AFTER_CODE, |fix| {
        if !is_encoding_moving_in() {
            let line =
                effective_encoding_line(cx) + usize::from(effective_encoding_comment(cx).is_some());
            move_to(cx, fix, comment, line);
        }
    });
}

impl<'a> Cop<'a> for MisplacedMagicComment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let first_other = first_other_line(cx);
        let moving_in = OnceCell::new();
        let is_moving_in = || *moving_in.get_or_init(|| is_encoding_moving_in(cx, first_other));
        let code = cx.tokens.iter().find(|token| !token.is_comment());
        let is_after_code = |comment: Comment<'a>| {
            code.is_some_and(|token| comment.range.begin_pos() > token.begin as usize)
        };
        let shebang = cx.comments.iter().copied().find(|comment| {
            comment.line() > 1 && comment.text().starts_with("#!") && comment.range.column() == 0
        });
        if let Some(shebang) = shebang
            && shebang.line() <= first_other
        {
            cx.offense(shebang.range, MSG_ABOVE_SHEBANG);
        }
        for &comment in &cx.comments {
            if !is_magic_comment_shaped(comment.text()) {
                continue;
            }
            let magic_comment = MagicComment::parse(comment.text());
            if magic_comment.is_specified(Keyword::Encoding) {
                if known_encoding(&magic_comment).is_some() {
                    check_encoding(cx, comment, first_other);
                }
            } else if magic_comment.is_specified(Keyword::FrozenStringLiteral)
                && is_after_code(comment)
            {
                check_frozen_string_literal(cx, comment, is_moving_in);
            }
        }
    }
}
