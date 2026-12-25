use super::sources;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Or, Kind::And],
    autocorrect: true,
    make: |_| Box::new(DoubleStartEndWith),
    ..CopDef::new("Performance/DoubleStartEndWith")
};

struct DoubleStartEndWith;

const VALUES: &[Kind] = &[
    Kind::Lvar,
    Kind::Ivar,
    Kind::Cvar,
    Kind::Gvar,
    Kind::Const,
    Kind::Self_,
    Kind::Str,
    Kind::Sym,
];

fn operand(node: Node<'_>, is_negated: bool) -> Option<Node<'_>> {
    let call = if is_negated {
        let is_not = node.is(Kind::Send) && node.is_method("!") && !node.has_arguments();
        is_not.then(|| node.receiver()).flatten()?
    } else {
        node
    };
    call.is_call().then_some(call)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let is_negated = node.is(Kind::And);
    let left = operand(node.node(0)?, is_negated)?;
    let right = operand(node.node(1)?, is_negated)?;
    let receiver = left.receiver()?;
    let method = left.method_name();
    let is_known = matches!(method, "start_with?" | "end_with?")
        || (matches!(method, "starts_with?" | "ends_with?")
            && cx.config.truthy("IncludeActiveSupportAliases"));
    let (first, second) = (left.arguments(), right.arguments());
    if !is_known
        || right.method_name() != method
        || right.receiver() != Some(receiver)
        || !second.iter().all(|argument| argument.is_pure())
    {
        return None;
    }
    let arguments = sources(&[&first[..], &second[..]].concat());
    let dot = if left.is(Kind::Send) { "." } else { "&." };
    let bang = if left.parent().is_some_and(Node::is_prefix_bang) {
        "!"
    } else {
        ""
    };
    let better = format!("{bang}{}{dot}{method}({arguments})", receiver.source());
    let range = first.first()?.range().join(second.last()?.range());
    cx.add(
        node,
        format!("Use `{better}` instead of `{}`.", node.source()),
        |fix| {
            if !cx.keeps_code() || receiver.is_any(VALUES) {
                fix.replace(range, &arguments);
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for DoubleStartEndWith {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
