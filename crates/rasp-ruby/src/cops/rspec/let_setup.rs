use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::find_in_scope;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(LetSetup::default()),
    ..CopDef::new("RSpec/LetSetup")
};

#[derive(Default)]
struct LetSetup<'a> {
    declared: FxHashMap<u32, Vec<(Node<'a>, Child<'a>)>>,
}

fn eager_let(node: Node<'_>) -> Option<(Node<'_>, Child<'_>)> {
    let call = node.send_node().unwrap_or(node);
    if !is_own(call, &["let!"]) || call.arguments().len() > if call.same(node) { 2 } else { 1 } {
        return None;
    }
    let name = call.first_argument()?;
    name.is_any(&[Kind::Sym, Kind::Str])
        .then(|| (call, name.child(0)))
}

impl<'a> LetSetup<'a> {
    fn declared_in(&mut self, language: &Language, group: Node<'a>) -> &[(Node<'a>, Child<'a>)] {
        self.declared.entry(group.id()).or_insert_with(|| {
            find_in_scope(language, group, |node| language.is_let(node))
                .into_iter()
                .filter_map(eager_let)
                .collect()
        })
    }

    fn overrides_outer(&mut self, language: &Language, group: Node<'a>, name: Child<'a>) -> bool {
        group.ancestors().any(|outer| {
            language.is_scope_change(outer)
                && self
                    .declared_in(language, outer)
                    .iter()
                    .any(|(_, other)| *other == name)
        })
    }
}

fn called_names(group: Node<'_>) -> FxHashSet<&str> {
    group
        .each_node()
        .filter(|node| node.is(Kind::Send) && node.receiver().is_none() && !node.has_arguments())
        .map(Node::method_name)
        .collect()
}

impl<'a> Cop<'a> for LetSetup<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let language = Language::of(cx);
        if !language.is_scope_change(node) {
            return;
        }
        let mut declared = self.declared_in(language, node).to_vec();
        declared.retain(|(_, name)| !self.overrides_outer(language, node, *name));
        if declared.is_empty() {
            return;
        }
        let called = called_names(node);
        for (call, name) in declared {
            let name = name.sym().or_else(|| name.str()).unwrap_or_default();
            if !called.contains(name) {
                cx.offense(
                    call,
                    "Do not use `let!` to setup objects not referenced in tests.",
                );
            }
        }
    }
}
