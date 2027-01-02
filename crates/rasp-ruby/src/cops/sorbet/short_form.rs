use rustc_hash::FxHashMap;

use super::signature::is_bare;
use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

crate::patterns! {
    EXTENSION = r"(send {nil? self} :extend (const (const {nil? cbase} :T) :Sig))";
}

const SCOPES: &[Kind] = &[
    Kind::Block,
    Kind::Class,
    Kind::Def,
    Kind::Defs,
    Kind::Itblock,
    Kind::Module,
    Kind::Numblock,
    Kind::Sclass,
];

#[derive(Default)]
pub(super) struct ShortForm {
    first_uses: Option<FxHashMap<Option<u32>, usize>>,
}

fn scope(node: Node<'_>) -> Option<u32> {
    node.ancestor_of(SCOPES).map(Node::id)
}

fn first_uses(cx: &Cx<'_>) -> FxHashMap<Option<u32>, usize> {
    let mut uses = FxHashMap::default();
    for node in cx.root.into_iter().flat_map(Node::each_node) {
        if (node.is(Kind::Send) && EXTENSION.matches(node)) || is_bare(node) {
            let first = uses.entry(scope(node)).or_insert(node.begin_pos());
            *first = node.begin_pos().min(*first);
        }
    }
    uses
}

impl ShortForm {
    pub(super) fn is_defined_for(&mut self, cx: &Cx<'_>, node: Node<'_>) -> bool {
        let uses = self.first_uses.get_or_insert_with(|| first_uses(cx));
        let first = uses.get(&scope(node));
        first.is_some_and(|first| *first <= node.begin_pos())
    }
}
