use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::first_char;
use crate::cops::shared::magic_comment::is_magic_comment;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterMagicComment),
    ..CopDef::new("Layout/EmptyLineAfterMagicComment")
};

struct EmptyLineAfterMagicComment;

impl<'a> Cop<'a> for EmptyLineAfterMagicComment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let code_line = cx.root.map_or(usize::MAX, Node::first_line);
        let last = cx
            .comments
            .iter()
            .take_while(|comment| comment.line() < code_line)
            .filter(|comment| is_magic_comment(comment.text()))
            .last();
        let Some(line) = last.map(|comment| comment.line()) else {
            return;
        };
        let wanted = cx.config.int("NumberOfEmptyLines").unwrap_or(1);
        let wanted = usize::try_from(wanted).unwrap_or(0);
        let Some(code) =
            (line + 1..=cx.line_count()).find(|&number| !cx.line(number).strip_ws().is_empty())
        else {
            return;
        };
        let actual = code - line - 1;
        if actual >= wanted {
            return;
        }
        let lines = if wanted == 1 { "line" } else { "lines" };
        let message = format!(
            "Expected at least {wanted} empty {lines} after magic comments; found {actual}."
        );
        let range = first_char(cx, line + 1);
        cx.add(range, message, |fix| {
            fix.insert_before(range, "\n".repeat(wanted - actual));
        });
    }
}
