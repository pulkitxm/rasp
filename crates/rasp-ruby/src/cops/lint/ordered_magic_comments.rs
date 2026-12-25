use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::magic_comment::{is_encoding_comment, is_magic_comment};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(OrderedMagicComments),
    ..CopDef::new("Lint/OrderedMagicComments")
};

struct OrderedMagicComments;

const MSG: &str = "The encoding magic comment should precede all other magic comments.";

impl<'a> Cop<'a> for OrderedMagicComments {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let code_line = cx
            .lexed_tokens()
            .iter()
            .find(|token| !token.is_comment())
            .map_or(usize::MAX, |token| cx.token_line(token));
        let mut other = None;
        for (line, text) in cx.lines().take_while(|(line, _)| *line < code_line) {
            if is_encoding_comment(text) {
                let Some(other) = other else {
                    return;
                };
                let (encoding, other) = (cx.src.line_range(line), cx.src.line_range(other));
                cx.add(encoding, MSG, |fix| {
                    fix.replace(encoding, other.source());
                    fix.replace(other, encoding.source());
                });
                return;
            }
            if text.starts_with('#') && is_magic_comment(text) {
                other = Some(line);
            }
        }
    }
}
