use std::collections::HashMap;

use super::is_shadowed;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["block_given?"],
    autocorrect: true,
    incompatible: &["Lint/UnusedMethodArgument", "Naming/BlockForwarding"],
    make: |_| Box::new(BlockGivenWithExplicitBlock::default()),
    ..CopDef::new("Performance/BlockGivenWithExplicitBlock")
};

#[derive(Default)]
struct BlockGivenWithExplicitBlock<'a> {
    names: HashMap<u32, Option<&'a str>>,
}

fn block_name(method: Node<'_>) -> Option<&str> {
    let mut arguments = method.arguments().into_iter();
    let block = arguments.find(|argument| argument.is(Kind::Blockarg))?;
    let name = block.loc_name()?.source();
    let is_reassigned = method
        .each_node()
        .any(|child| child.is(Kind::Lvasgn) && child.sym(0) == Some(name));
    (!is_reassigned).then_some(name)
}

fn is_condition(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is_prefix_bang()
            || (parent.is(Kind::If) && parent.node(0).is_some_and(|first| first.same(node)))
    })
}

impl<'a> Cop<'a> for BlockGivenWithExplicitBlock<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(method) = node.ancestor_of(&[Kind::Def, Kind::Defs]) else {
            return;
        };
        let name = self.names.entry(method.id());
        let Some(name) = *name.or_insert_with(|| block_name(method)) else {
            return;
        };
        let message = "Check block argument explicitly instead of using `block_given?`.";
        cx.add(node, message, |fix| {
            if !cx.keeps_code() || (is_condition(node) && !is_shadowed(name, node, method)) {
                fix.replace(node, name);
            }
        });
    }
}
