use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::string_literals_help::{
    correct_quotes, is_inside_interpolation, is_wrong_quotes,
};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str],
    autocorrect: true,
    make: |_| Box::new(StringLiteralsInInterpolation),
    ..CopDef::new("Style/StringLiteralsInInterpolation")
};

struct StringLiteralsInInterpolation;

impl<'a> Cop<'a> for StringLiteralsInInterpolation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.loc_begin().is_none()
            || !is_wrong_quotes(cx, node.source())
            || !is_inside_interpolation(node)
        {
            return;
        }
        let kind = if cx.is_style("single_quotes") {
            "single"
        } else {
            "double"
        };
        let message = format!("Prefer {kind}-quoted strings inside interpolations.");
        cx.add(node, message, |fix| correct_quotes(cx, fix, node));
    }
}
