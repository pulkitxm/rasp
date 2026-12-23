use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::metadata::{metadata_of, remove_with_preceding_comma};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(DuplicatedMetadata),
    ..CopDef::new("RSpec/DuplicatedMetadata")
};

struct DuplicatedMetadata;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    for metadata in metadata_of(cx, node) {
        let mut seen: HashSet<_> = metadata.owner.receiver().into_iter().collect();
        seen.extend(metadata.owner.first_argument());
        for symbol in metadata.symbols {
            if !seen.insert(symbol) {
                let is_tag = metadata
                    .owner
                    .first_argument()
                    .is_none_or(|description| description != symbol);
                cx.add(symbol, "Avoid duplicated metadata.", |fix| {
                    if is_tag || !cx.keeps_code() {
                        remove_with_preceding_comma(fix, symbol);
                    }
                });
            }
        }
    }
}

impl<'a> Cop<'a> for DuplicatedMetadata {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
