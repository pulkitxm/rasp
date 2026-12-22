use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["find", "detect"],
    min_ruby: 40,
    autocorrect: true,
    make: |_| Box::new(ReverseFind),
    ..CopDef::new("Style/ReverseFind")
};

struct ReverseFind;

impl<'a> Cop<'a> for ReverseFind {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let has_symbol_block = || {
            node.child_count() == 3
                && node.first_argument().is_some_and(|argument| {
                    argument.is(Kind::BlockPass)
                        && argument.node(0).is_some_and(|name| name.is(Kind::Sym))
                })
        };
        if node.has_arguments() && !has_symbol_block() {
            return;
        }
        let reversal = node.receiver().filter(|receiver| {
            receiver.is_call()
                && receiver.child_count() == 2
                && receiver.is_method_in(&["reverse", "reverse_each"])
        });
        let reversal = reversal.and_then(Node::loc_selector);
        if let (Some(reversal), Some(selector)) = (reversal, node.loc_selector()) {
            let range = reversal.join(selector);
            cx.add(range, "Use `rfind` instead.", |fix| {
                fix.replace(range, "rfind");
            });
        }
    }
}
