use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["is_a?", "kind_of?"],
    autocorrect: true,
    make: |_| Box::new(ClassCheck),
    ..CopDef::new("Style/ClassCheck")
};

struct ClassCheck;

impl<'a> Cop<'a> for ClassCheck {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let current = node.method_name();
        let Some(selector) = node.loc_selector().filter(|_| !cx.is_style(current)) else {
            return;
        };
        let prefer = if current == "is_a?" {
            "kind_of?"
        } else {
            "is_a?"
        };
        let message = format!("Prefer `Object#{prefer}` over `Object#{current}`.");
        cx.add(selector, message, |fix| fix.replace(selector, prefer));
    }
}
