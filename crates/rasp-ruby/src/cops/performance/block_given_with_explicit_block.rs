use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["block_given?"],
    autocorrect: true,
    incompatible: &["Lint/UnusedMethodArgument", "Naming/BlockForwarding"],
    make: |_| Box::new(BlockGivenWithExplicitBlock),
    ..CopDef::new("Performance/BlockGivenWithExplicitBlock")
};

struct BlockGivenWithExplicitBlock;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let method = node.ancestor_of(&[Kind::Def, Kind::Defs])?;
    let block = method
        .arguments()
        .into_iter()
        .find(|argument| argument.is(Kind::Blockarg))?;
    let name = block.loc_name()?.source();
    let is_reassigned = method
        .each_node()
        .any(|child| child.is(Kind::Lvasgn) && child.sym(0) == Some(name));
    if !is_reassigned {
        let message = "Check block argument explicitly instead of using `block_given?`.";
        cx.add(node, message, |fix| fix.replace(node, name));
    }
    Some(())
}

impl<'a> Cop<'a> for BlockGivenWithExplicitBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
