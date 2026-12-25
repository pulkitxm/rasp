use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::element_line_breaks::arguments_with_pairs;
use crate::cops::shared::first_element_line_break::check_method;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Super, Kind::Csend, Kind::Send],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(FirstMethodArgumentLineBreak),
    ..CopDef::new("Layout/FirstMethodArgumentLineBreak")
};

struct FirstMethodArgumentLineBreak;

impl<'a> Cop<'a> for FirstMethodArgumentLineBreak {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_allowed_method(cx.config, node.method_name()) {
            check_method(
                cx,
                node,
                &arguments_with_pairs(node),
                "Add a line break before the first argument of a multi-line method argument list.",
            );
        }
    }
}
