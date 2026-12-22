use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::punctuation::check_after;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(SpaceAfterSemicolon),
    ..CopDef::new("Layout/SpaceAfterSemicolon")
};

struct SpaceAfterSemicolon;

impl<'a> Cop<'a> for SpaceAfterSemicolon {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check_after(
            cx,
            |token, next| (token.is_semicolon() && !next.is_semicolon()).then_some("semicolon"),
            "Layout/SpaceInsideBlockBraces",
        );
    }
}
