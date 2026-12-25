use crate::cop::{Cop, CopDef, Cx};
use crate::util::is_comment_line;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(InlineComment),
    ..CopDef::new("Style/InlineComment")
};

struct InlineComment;

const DIRECTIVES: &[&str] = &["# rubocop:enable", "# rubocop:disable", "# rubocop:todo"];

impl<'a> Cop<'a> for InlineComment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for comment in &cx.comments {
            let is_directive = DIRECTIVES
                .iter()
                .any(|directive| comment.text().starts_with(directive));
            if !is_directive && !is_comment_line(cx.line(comment.line())) {
                cx.offense(comment.range, "Avoid trailing inline comments.");
            }
        }
    }
}
