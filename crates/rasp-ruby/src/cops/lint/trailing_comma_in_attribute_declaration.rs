use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["attr_reader", "attr_writer", "attr_accessor", "attr"],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(TrailingCommaInAttributeDeclaration),
    ..CopDef::new("Lint/TrailingCommaInAttributeDeclaration")
};

struct TrailingCommaInAttributeDeclaration;

impl<'a> Cop<'a> for TrailingCommaInAttributeDeclaration {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_some() {
            return;
        }
        if let [.., previous, last] = node.arguments().as_slice()
            && last.is_any_def()
        {
            let comma = with_surrounding_space(*previous, Space::RIGHT)
                .end()
                .resize(1);
            let message = "Avoid leaving a trailing comma in attribute declarations.";
            cx.add(comma, message, |fix| fix.remove(comma));
        }
    }
}
