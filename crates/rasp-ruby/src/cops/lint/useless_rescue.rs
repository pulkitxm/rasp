use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Rescue],
    make: |_| Box::new(UselessRescue),
    ..CopDef::new("Lint/UselessRescue")
};

struct UselessRescue;

fn is_used_in_ensure(node: Node<'_>, exception: Node<'_>) -> bool {
    node.ancestor_of(&[Kind::Ensure])
        .and_then(|ensure| ensure.node(1))
        .is_some_and(|body| {
            body.descendants()
                .any(|n| n.is(Kind::Lvar) && n.source() == exception.source())
        })
}

fn is_only_reraising(node: Node<'_>) -> bool {
    let exception = node.node(1);
    if exception.is_some_and(|exception| is_used_in_ensure(node, exception)) {
        return false;
    }
    let Some(raise) = node
        .body()
        .filter(|body| body.is(Kind::Send) && body.is_command("raise"))
    else {
        return false;
    };
    match *raise.arguments() {
        [] => true,
        [argument] => {
            let name = argument.source();
            matches!(name, "$!" | "$ERROR_INFO")
                || exception.is_some_and(|exception| exception.source() == name)
        }
        _ => false,
    }
}

impl<'a> Cop<'a> for UselessRescue {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(&last) = node.resbody_branches().last()
            && is_only_reraising(last)
        {
            cx.offense(last, "Useless `rescue` detected.");
        }
    }
}
