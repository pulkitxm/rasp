use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::metadata::{metadata_of, remove_with_preceding_comma};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyMetadata),
    ..CopDef::new("RSpec/EmptyMetadata")
};

struct EmptyMetadata;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let empty = metadata_of(cx, node)
        .into_iter()
        .filter_map(|metadata| metadata.hash)
        .filter(|hash| hash.pairs().is_empty())
        .filter(|hash| !hash.child_nodes().any(|child| child.is(Kind::Kwsplat)));
    for hash in empty {
        cx.add(hash, "Avoid empty metadata hash.", |fix| {
            if hash.child_count() == 0 {
                remove_with_preceding_comma(fix, hash);
            }
        });
    }
}

impl<'a> Cop<'a> for EmptyMetadata {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
