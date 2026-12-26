use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Ensure],
    make: |_| Box::new(SkipEnsure),
    ..CopDef::new("Minitest/SkipEnsure")
};

struct SkipEnsure;

fn is_condition_repeated(skip: Node<'_>, cleanup: Node<'_>) -> Option<bool> {
    if !cleanup.is(Kind::If) {
        return Some(false);
    }
    let condition = skip.ancestor_of(&[Kind::If])?;
    let is_same_keyword = if cleanup.is_if() {
        condition.is_if()
    } else {
        condition.is_unless()
    };
    Some(is_same_keyword && cleanup.condition() == condition.condition())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let skip = node
        .node(0)?
        .descendants_of(&[Kind::Send])
        .find(|call| call.is_command("skip"))?;
    if skip.ancestor_of(&[Kind::Rescue]).is_none() && !is_condition_repeated(skip, node.node(1)?)? {
        let message = "`ensure` is called even though the test is skipped.";
        cx.offense(node.loc_keyword()?, message);
    }
    Some(())
}

impl<'a> Cop<'a> for SkipEnsure {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
