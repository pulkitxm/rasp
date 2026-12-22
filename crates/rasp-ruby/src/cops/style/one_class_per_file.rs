use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Class],
    make: |cx| {
        Box::new(OneClassPerFile {
            allowed: cx.config.strings("AllowedClasses"),
            has_definition: false,
        })
    },
    ..CopDef::new("Style/OneClassPerFile")
};

struct OneClassPerFile {
    allowed: Vec<String>,
    has_definition: bool,
}

fn is_top_level(node: Node<'_>) -> bool {
    node.parent()
        .is_none_or(|parent| parent.is(Kind::Begin) && parent.is_root())
}

impl<'a> Cop<'a> for OneClassPerFile {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(name) = node.node(0).filter(|name| {
            is_top_level(node)
                && !self
                    .allowed
                    .iter()
                    .any(|allowed| allowed == name.short_name())
        }) else {
            return;
        };
        if std::mem::replace(&mut self.has_definition, true) {
            cx.offense(
                node.range().with_end(name.end_pos()),
                "Do not define multiple classes/modules at the top level in a single file.",
            );
        }
    }
}
