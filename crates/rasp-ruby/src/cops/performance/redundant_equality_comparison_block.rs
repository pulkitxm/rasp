use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    min_ruby: 25,
    autocorrect: true,
    make: |_| Box::new(RedundantEqualityComparisonBlock),
    ..CopDef::new("Performance/RedundantEqualityComparisonBlock")
};

struct RedundantEqualityComparisonBlock;

fn is_comparison(cx: &Cx<'_>, body: Node<'_>) -> bool {
    body.is(Kind::Send)
        && (body.is_method_in(&["==", "===", "is_a?", "kind_of?"])
            || (body.is_method_in(&["=~", "match?"])
                && cx.config.bool("AllowRegexpMatch") == Some(false)))
}

fn is_unsuitable(body: Node<'_>, name: &str) -> Option<bool> {
    let argument = body.first_argument()?;
    Some(if body.is_method("===") {
        argument.source() != name
    } else if body.is_method_in(&["is_a?", "kind_of?"]) {
        argument.source() == name
    } else {
        argument.receiver().map(Node::source) == Some(body.receiver()?.source())
    })
}

fn uses_in_arguments(name: &str, operand: Node<'_>) -> bool {
    operand.is(Kind::Send)
        && operand.arguments().iter().any(|argument| {
            let is_use = |child: Node<'_>| child.is(Kind::Lvar) && child.source() == name;
            argument.source() == name || argument.descendants().any(is_use)
        })
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let send = node.send_node()?;
    let [argument] = node.arguments()[..] else {
        return None;
    };
    if !send.is_method_in(&["all?", "any?", "one?", "none?"])
        || node.args_node()?.source().contains(',')
    {
        return None;
    }
    let (name, body) = (argument.source(), node.body()?);
    if !is_comparison(cx, body) || is_unsuitable(body, name)? {
        return None;
    }
    let (left, right) = (body.receiver()?, body.first_argument()?);
    let operand = if left.source() == name {
        right
    } else if right.source() == name {
        left
    } else {
        return None;
    };
    if uses_in_arguments(name, operand) {
        return None;
    }
    let better = format!("{}({})", send.method_name(), operand.source());
    let range = send.loc_selector()?.with_end(node.end_pos());
    cx.add(range, format!("Use `{better}` instead of block."), |fix| {
        fix.replace(range, &better);
    });
    Some(())
}

impl<'a> Cop<'a> for RedundantEqualityComparisonBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
