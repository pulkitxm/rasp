use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new"],
    autocorrect: true,
    make: |_| Box::new(BigDecimalNew),
    ..CopDef::new("Lint/BigDecimalNew")
};

struct BigDecimalNew;

impl<'a> Cop<'a> for BigDecimalNew {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(constant) = node
            .receiver()
            .filter(|receiver| receiver.is_global_const("BigDecimal"))
        else {
            return;
        };
        let (Some(selector), Some(dot)) = (node.loc_selector(), node.loc_dot()) else {
            return;
        };
        cx.add(
            selector,
            "`BigDecimal.new()` is deprecated. Use `BigDecimal()` instead.",
            |fix| {
                fix.remove(selector);
                fix.remove(dot);
                if let Some(cbase) = constant.namespace() {
                    fix.remove(cbase);
                }
            },
        );
    }
}
