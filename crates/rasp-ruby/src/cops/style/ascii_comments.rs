use crate::cop::{Cop, CopDef, Cx};

pub static COP: CopDef = CopDef {
    make: |_| Box::new(AsciiComments),
    ..CopDef::new("Style/AsciiComments")
};

struct AsciiComments;

impl<'a> Cop<'a> for AsciiComments {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let allowed = cx.config.strings("AllowedChars");
        let is_allowed = |c: char| {
            c.is_ascii()
                || allowed
                    .iter()
                    .any(|item| item.chars().eq(std::iter::once(c)))
        };
        for comment in &cx.comments {
            let text = comment.text();
            if text.chars().all(is_allowed) {
                continue;
            }
            let skipped = text.chars().take_while(char::is_ascii).count();
            let length = text
                .chars()
                .skip(skipped)
                .take_while(|c| !c.is_ascii())
                .count();
            let begin = comment.range.begin_pos() + skipped;
            cx.offense(
                cx.range(begin, begin + length),
                "Use only ascii symbols in comments.",
            );
        }
    }
}
