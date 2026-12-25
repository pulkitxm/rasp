use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::min_branches_count::has_min_branches_count;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case],
    make: |_| Box::new(HashLikeCase),
    ..CopDef::new("Style/HashLikeCase")
};

struct HashLikeCase;

fn entry(when: Node<'_>) -> Option<(Kind, Kind)> {
    let (condition, body) = (when.node(0)?, when.node(1)?);
    let is_match = when.child_count() == 2
        && condition.is_any(&[Kind::Str, Kind::Sym])
        && body.is_recursive_basic_literal();
    is_match.then_some((condition.kind(), body.kind()))
}

fn is_hash_like(node: Node<'_>) -> bool {
    let entries: Option<Vec<_>> = node.when_branches().into_iter().map(entry).collect();
    node.last_child().is_none()
        && entries.is_some_and(|entries| entries.windows(2).all(|pair| pair[0] == pair[1]))
}

impl<'a> Cop<'a> for HashLikeCase {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if has_min_branches_count(cx, node) && is_hash_like(node) {
            cx.offense(node, "Consider replacing `case-when` with a hash lookup.");
        }
    }
}
