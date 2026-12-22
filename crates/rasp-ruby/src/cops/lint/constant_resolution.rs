use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Const],
    make: |cx| {
        Box::new(ConstantResolution {
            only: cx.config.strings("Only"),
            ignore: cx.config.strings("Ignore"),
        })
    },
    ..CopDef::new("Lint/ConstantResolution")
};

struct ConstantResolution {
    only: Vec<String>,
    ignore: Vec<String>,
}

const MSG: &str = "Fully qualify this constant to avoid possibly ambiguous resolution.";

impl<'a> Cop<'a> for ConstantResolution {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.short_name();
        let has_name = |names: &[String]| names.iter().any(|known| known == name);
        if node.namespace().is_none()
            && (self.only.is_empty() || has_name(&self.only))
            && !has_name(&self.ignore)
            && node
                .parent()
                .is_none_or(|parent| parent.defined_module_name().is_none())
            && node.expr().is_some()
        {
            cx.offense(node, MSG);
        }
    }
}
