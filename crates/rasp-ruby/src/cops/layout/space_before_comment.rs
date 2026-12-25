use crate::cop::{Cop, CopDef, Cx};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(SpaceBeforeComment),
    ..CopDef::new("Layout/SpaceBeforeComment")
};

struct SpaceBeforeComment;

impl<'a> Cop<'a> for SpaceBeforeComment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for pair in cx.tokens.windows(2) {
            let range = pair[1].range(cx.src);
            if pair[1].is_comment()
                && pair[0].end == pair[1].begin
                && cx.token_line(&pair[0]) == range.line()
            {
                cx.add(range, "Put a space before an end-of-line comment.", |fix| {
                    fix.insert_before(range, " ")
                });
            }
        }
    }
}
