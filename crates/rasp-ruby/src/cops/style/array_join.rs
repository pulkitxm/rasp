use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["*"],
    autocorrect: true,
    make: |_| Box::new(ArrayJoin),
    ..CopDef::new("Style/ArrayJoin")
};

struct ArrayJoin;

impl<'a> Cop<'a> for ArrayJoin {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(array), &[separator], Some(selector)) = (
            node.receiver().filter(|r| r.is(Kind::Array)),
            node.arguments().as_slice(),
            node.loc_selector(),
        ) else {
            return;
        };
        if separator.is(Kind::Str) {
            cx.add(selector, "Favor `Array#join` over `Array#*`.", |fix| {
                fix.replace(
                    node,
                    format!("{}.join({})", array.source(), separator.source()),
                );
            });
        }
    }
}
