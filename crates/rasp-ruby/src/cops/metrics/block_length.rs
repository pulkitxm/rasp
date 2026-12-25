use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::{allowed_methods, is_allowed_method};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::code_length::check_code_length;
use crate::kind::Kind;
use crate::source::is_space;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    make: |cx| Box::new(BlockLength(AllowedPatterns::new(cx))),
    ..CopDef::new("Metrics/BlockLength")
};

struct BlockLength(AllowedPatterns);

fn is_receiver_allowed(node: Node<'_>, cx: &Cx<'_>) -> bool {
    let receiver = node
        .receiver()
        .map(|receiver| receiver.source().replace(is_space, ""));
    allowed_methods(cx.config).iter().any(|allowed| {
        let mut parts = allowed.split('.');
        match (parts.next(), parts.next()) {
            (Some(allowed_receiver), Some(method)) if !method.is_empty() => {
                node.is_method(method) && receiver.as_deref() == Some(allowed_receiver)
            }
            _ => false,
        }
    })
}

impl<'a> Cop<'a> for BlockLength {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.method_name();
        if !is_allowed_method(cx.config, name)
            && !self.0.matches(cx, name)
            && !is_receiver_allowed(node, cx)
            && !node.is_class_constructor()
        {
            check_code_length(cx, node, "Block");
        }
    }
}
