use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::align_let_brace::check_let_braces;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    incompatible: &["Layout/ExtraSpacing"],
    make: |_| Box::new(AlignLeftLetBrace),
    ..CopDef::new("RSpec/AlignLeftLetBrace")
};

struct AlignLeftLetBrace;

fn check(cx: &Cx<'_>) {
    check_let_braces(cx, "Align left let brace", Node::loc_begin);
}

impl<'a> Cop<'a> for AlignLeftLetBrace {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
