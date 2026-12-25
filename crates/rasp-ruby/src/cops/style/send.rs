use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["send"],
    make: |_| Box::new(Send),
    ..CopDef::new("Style/Send")
};

struct Send;

impl<'a> Cop<'a> for Send {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(selector) = node.loc_selector().filter(|_| node.has_arguments()) {
            let message = "Prefer `Object#__send__` or `Object#public_send` to `send`.";
            cx.offense(selector, message);
        }
    }
}
