use super::affix;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_regexp;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["gsub", "gsub!", "sub", "sub!"],
    min_ruby: 25,
    autocorrect: true,
    make: |_| Box::new(DeletePrefix),
    ..CopDef::new("Performance/DeletePrefix")
};

struct DeletePrefix;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    affix::check(node, cx, "delete_prefix", literal_regexp::without_start)?;
    Some(())
}

impl<'a> Cop<'a> for DeletePrefix {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
