use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::code_length::check_code_length;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Def,
        Kind::Block,
    ],
    make: |cx| Box::new(MethodLength(AllowedPatterns::new(cx))),
    ..CopDef::new("Metrics/MethodLength")
};

struct MethodLength(AllowedPatterns);

fn defined_name(node: Node<'_>) -> Option<&str> {
    let name = node.send_node()?.first_argument()?;
    name.sym(0)
        .or_else(|| name.str_value())
        .filter(|_| name.is_basic_literal())
}

impl<'a> Cop<'a> for MethodLength {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = if node.is_any_def() {
            Some(node.method_name())
        } else if node.is_method("define_method") {
            defined_name(node)
        } else {
            return;
        };
        if !name.is_some_and(|name| is_allowed_method(cx.config, name) || self.0.matches(cx, name))
        {
            check_code_length(cx, node, "Method");
        }
    }
}
