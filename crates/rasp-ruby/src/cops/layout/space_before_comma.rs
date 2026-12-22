use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::punctuation::check_before;
use crate::tokens::Token;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(SpaceBeforeComma),
    ..CopDef::new("Layout/SpaceBeforeComma")
};

struct SpaceBeforeComma;

impl<'a> Cop<'a> for SpaceBeforeComma {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check_before(cx, Token::is_comma, "comma");
    }
}
