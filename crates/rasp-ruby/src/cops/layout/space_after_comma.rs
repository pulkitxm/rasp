use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::punctuation::check_after;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(SpaceAfterComma),
    ..CopDef::new("Layout/SpaceAfterComma")
};

struct SpaceAfterComma;

impl<'a> Cop<'a> for SpaceAfterComma {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check_after(
            cx,
            |token, next| (token.is_comma() && !next.is_semicolon()).then_some("comma"),
            "Layout/SpaceInsideHashLiteralBraces",
        );
    }
}
