use std::cell::OnceCell;

use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

crate::patterns! {
    LAST_MATCH = r"{(send (const _ :Regexp) :last_match ...) (gvar {:$~ :$MATCH :$PREMATCH :$POSTMATCH :$LAST_PAREN_MATCH :$LAST_MATCH_INFO})}";
}

const SCOPES: &[Kind] = &[
    Kind::Def,
    Kind::Defs,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
];

#[derive(Default)]
pub(super) struct LastMatch {
    reads: OnceCell<Vec<usize>>,
}

fn is_read(node: Node<'_>) -> bool {
    node.is_any(&[Kind::NthRef, Kind::BackRef]) || LAST_MATCH.matches(node)
}

impl LastMatch {
    pub(super) fn is_read_after(&self, node: Node<'_>, cx: &Cx<'_>) -> bool {
        let reads = self.reads.get_or_init(|| {
            let nodes = cx.root.into_iter().flat_map(Node::each_node);
            let mut reads: Vec<_> = nodes
                .filter(|node| is_read(*node))
                .map(Node::begin_pos)
                .collect();
            reads.sort_unstable();
            reads
        });
        let next = reads.partition_point(|read| *read < node.end_pos());
        let scope = node.ancestor_of(SCOPES);
        reads
            .get(next)
            .is_some_and(|read| scope.is_none_or(|scope| *read < scope.end_pos()))
    }
}
