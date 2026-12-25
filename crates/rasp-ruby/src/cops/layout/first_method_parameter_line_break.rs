use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::first_element_line_break::check_method;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    incompatible: &["Style/MethodDefParentheses"],
    make: |_| Box::new(FirstMethodParameterLineBreak),
    ..CopDef::new("Layout/FirstMethodParameterLineBreak")
};

struct FirstMethodParameterLineBreak;

impl<'a> Cop<'a> for FirstMethodParameterLineBreak {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_method(
            cx,
            node,
            &node.arguments(),
            "Add a line break before the first parameter of a multi-line method parameter list.",
        );
    }
}
