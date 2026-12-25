use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["include?", "member?"],
    autocorrect: true,
    make: |_| Box::new(RangeInclude),
    ..CopDef::new("Performance/RangeInclude")
};

crate::patterns! {
    INCLUDE = r"(call {range (begin range)} ...)";
}

struct RangeInclude;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if INCLUDE.matches(node) {
        let selector = node.loc_selector()?;
        let method = node.method_name();
        cx.add(
            selector,
            format!("Use `Range#cover?` instead of `Range#{method}`."),
            |fix| fix.replace(selector, "cover?"),
        );
    }
    Some(())
}

impl<'a> Cop<'a> for RangeInclude {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
