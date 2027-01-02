use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::find_in_scope;
use crate::cops::rspec::variable::variable_name;
use crate::kind::Kind;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(MultipleMemoizedHelpers::default()),
    ..CopDef::new("RSpec/MultipleMemoizedHelpers")
};

#[derive(Default)]
struct MultipleMemoizedHelpers<'a> {
    names: FxHashMap<u32, Vec<Option<Node<'a>>>>,
}

fn helper_names<'a>(cx: &Cx<'a>, group: Node<'a>) -> Vec<Option<Node<'a>>> {
    let language = Language::of(cx);
    let allows_subject = cx.config.truthy("AllowSubject");
    let name_of = |helper: Node<'a>| variable_name(cx, helper.send_node().unwrap_or(helper));
    let mut helpers = find_in_scope(language, group, |node| language.is_let(node));
    if !allows_subject {
        helpers.extend(find_in_scope(language, group, |node| {
            language.is_subject(node)
        }));
    }
    helpers.into_iter().map(name_of).collect()
}

impl<'a> Cop<'a> for MultipleMemoizedHelpers<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !Language::of(cx).is_spec_group(node) {
            return;
        }
        let mut names = FxHashSet::default();
        let outer = node.ancestors().filter(|outer| outer.is(Kind::Block));
        for block in std::iter::once(node).chain(outer) {
            let own = self
                .names
                .entry(block.id())
                .or_insert_with(|| helper_names(cx, block));
            names.extend(own.iter().copied());
        }
        let (count, max) = (names.len(), cx.config.int("Max").unwrap_or(5));
        if signed(count) > max {
            let message = format!("Example group has too many memoized helpers [{count}/{max}]");
            cx.offense(node, message);
        }
    }
}
