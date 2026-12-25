use std::cell::OnceCell;
use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

crate::patterns! {
    LAST_MATCH = r"{(send (const {nil? cbase} :Regexp) :last_match _?) ({back_ref nth_ref} _) (gvar {:$~ :$MATCH :$PREMATCH :$POSTMATCH :$LAST_PAREN_MATCH :$LAST_MATCH_INFO})}";
}

const SCOPES: &[Kind] = &[Kind::Def, Kind::Defs, Kind::Class, Kind::Module];

pub(super) fn scope_of(node: Node<'_>) -> Option<u32> {
    node.ancestor_of(SCOPES).map(Node::id)
}

pub(super) fn is_last_match(node: Node<'_>) -> bool {
    LAST_MATCH.matches(node)
}

#[derive(Default)]
pub(super) struct LastMatch {
    scopes: OnceCell<HashSet<Option<u32>>>,
}

impl LastMatch {
    pub(super) fn may_be_read(&self, node: Node<'_>, cx: &Cx<'_>) -> bool {
        let scopes = self.scopes.get_or_init(|| {
            let nodes = cx.root.into_iter().flat_map(Node::each_node);
            let uses = nodes.filter(|node| is_last_match(*node));
            uses.map(scope_of).collect()
        });
        scopes.contains(&scope_of(node))
    }
}
