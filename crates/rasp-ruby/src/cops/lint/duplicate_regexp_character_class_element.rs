use rustc_hash::FxHashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_tree::{Class, RegexpTree};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(DuplicateRegexpCharacterClassElement),
    ..CopDef::new("Lint/DuplicateRegexpCharacterClassElement")
};

struct DuplicateRegexpCharacterClassElement;

const MSG: &str = "Duplicate element inside regexp character class";

impl<'a> Cop<'a> for DuplicateRegexpCharacterClassElement {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(begin), Some(tree)) = (node.loc_begin(), RegexpTree::of(node)) else {
            return;
        };
        let interpolations: Vec<_> = node
            .child_nodes()
            .filter(|child| child.is(Kind::Begin))
            .map(Node::range)
            .collect();
        let sets = tree
            .expressions()
            .filter(|set| matches!(set.class(), Class::Set | Class::SetRange));
        for set in sets {
            let mut seen = FxHashSet::default();
            for element in set.children() {
                let range = element.range(begin.end());
                let is_interpolated = interpolations.iter().any(|other| other.overlaps(range));
                if !is_interpolated && !seen.insert(element.text()) {
                    cx.add(range, MSG, |fix| fix.remove(range));
                }
            }
        }
    }
}
