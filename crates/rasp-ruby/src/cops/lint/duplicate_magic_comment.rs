use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::frozen_string_literal::leading_magic_comments;
use crate::cops::shared::magic_comment::Keyword;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(DuplicateMagicComment),
    ..CopDef::new("Lint/DuplicateMagicComment")
};

struct DuplicateMagicComment;

const MSG: &str = "Duplicate magic comment detected.";

impl<'a> Cop<'a> for DuplicateMagicComment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let mut encodings = Vec::new();
        let mut literals = Vec::new();
        for (index, comment) in leading_magic_comments(cx).enumerate() {
            if comment.is_specified(Keyword::Encoding) {
                encodings.push(index + 1);
            } else if comment.is_specified(Keyword::FrozenStringLiteral) {
                literals.push(index + 1);
            }
        }
        for line in encodings
            .into_iter()
            .skip(1)
            .chain(literals.into_iter().skip(1))
        {
            let range = cx.src.line_range(line);
            cx.add(range, MSG, |fix| fix.remove(by_whole_lines(range, true)));
        }
    }
}
