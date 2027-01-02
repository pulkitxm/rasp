use rustc_hash::FxHashSet;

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
        let mut seen: FxHashSet<_> = metadata.owner.receiver().into_iter().collect();
        seen.extend(metadata.owner.first_argument());
        let others = metadata
            .symbols
            .iter()
            .rposition(|symbol| !symbol.is(Kind::Sym));
        let tags = &metadata.symbols[others.map_or(0, |last| last + 1)..];
        let mut seen_tags = FxHashSet::default();
        for symbol in &metadata.symbols {
            let is_repeated_tag = tags
                .first()
                .is_some_and(|first| symbol.begin_pos() >= first.begin_pos())
                && !seen_tags.insert(*symbol);
            if !seen.insert(*symbol) {
                cx.add(*symbol, "Avoid duplicated metadata.", |fix| {
                    if is_repeated_tag || !cx.keeps_code() {
                        remove_with_preceding_comma(fix, *symbol);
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
