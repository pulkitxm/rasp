use crate::cop::{Cop, CopDef, Cx};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(LeadingEmptyLines),
    ..CopDef::new("Layout/LeadingEmptyLines")
};

struct LeadingEmptyLines;

impl<'a> Cop<'a> for LeadingEmptyLines {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let Some(token) = cx.tokens.first().map(|token| token.range(cx.src)) else {
            return;
        };
        if token.line() > 1 {
            let message = "Unnecessary blank line at the beginning of the source.";
            cx.add(token, message, |fix| {
                fix.remove(cx.range(0, token.begin_pos()));
            });
        }
    }
}
