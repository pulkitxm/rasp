use super::{is_bound_by_a_match, is_shadowed, sources};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(RedundantBlockCall),
    ..CopDef::new("Performance/RedundantBlockCall")
};

crate::patterns! {
    CALL = r"(send (lvar $_) :call ...)";
}

struct RedundantBlockCall;

fn is_rescued(call: Node<'_>, method: Node<'_>) -> bool {
    call.ancestors()
        .take_while(|ancestor| !ancestor.same(method))
        .filter(|ancestor| ancestor.is(Kind::Rescue))
        .flat_map(Node::child_nodes)
        .any(|part| part.is(Kind::Resbody) && part.node(0).is_some())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let block = node.arguments().last().copied();
    let name = block.filter(|block| block.is(Kind::Blockarg))?.sym(0)?;
    let body = node.body()?;
    let is_assigned = |child: Node<'_>| child.is(Kind::Lvasgn) && child.sym(0) == Some(name);
    let is_rebound = body.is(Kind::Block)
        && body
            .arguments()
            .iter()
            .any(|argument| argument.source() == name);
    if is_rebound || body.each_node().any(is_assigned) {
        return None;
    }
    let calls: Vec<_> = body
        .each_node()
        .filter(|child| {
            CALL.captures(*child)
                .is_some_and(|found| found[0].sym() == name)
        })
        .collect();
    let passes_block = |call: &Node<'_>| {
        let arguments = call.arguments();
        arguments
            .iter()
            .any(|argument| argument.is(Kind::BlockPass))
    };
    if calls.iter().any(passes_block) {
        return None;
    }
    let is_bound = cx.keeps_code() && !calls.is_empty() && is_bound_by_a_match(name, node);
    for call in calls.into_iter().filter(|call| !call.is_block_literal()) {
        let is_other = is_bound
            || cx.keeps_code() && (is_shadowed(name, call, node) || is_rescued(call, node));
        cx.add(
            call,
            format!("Use `yield` instead of `{name}.call`."),
            |fix| {
                if is_other {
                    return;
                }
                let arguments = sources(&call.arguments());
                let text = if arguments.is_empty() {
                    "yield".to_owned()
                } else if call.is_parenthesized() {
                    format!("yield({arguments})")
                } else {
                    format!("yield {arguments}")
                };
                fix.replace(call, text);
            },
        );
    }
    Some(())
}

impl<'a> Cop<'a> for RedundantBlockCall {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
