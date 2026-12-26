use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::align_let_brace::check_let_braces;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    incompatible: &["Layout/ExtraSpacing"],
    make: |_| Box::new(AlignRightLetBrace),
    ..CopDef::new("RSpec/AlignRightLetBrace")
};

struct AlignRightLetBrace;

fn check(cx: &Cx<'_>) {
    check_let_braces(cx, "Align right let brace", Node::loc_end);
}

impl<'a> Cop<'a> for AlignRightLetBrace {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
