use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(RedundantMinMaxBy),
    ..CopDef::new("Style/RedundantMinMaxBy")
};

struct RedundantMinMaxBy;

fn identity_block(node: Node<'_>) -> Option<String> {
    let name = node.body().filter(|body| body.is(Kind::Lvar))?.sym(0)?;
    match node.kind() {
        Kind::Block => {
            let argument = node
                .args_node()
                .filter(|args| args.child_count() == 1)?
                .node(0)
                .filter(|argument| argument.is(Kind::Arg))?;
            (argument.sym(0) == Some(name)).then(|| format!("{{ |{name}| {name} }}"))
        }
        Kind::Numblock => {
            (name == "_1" && node.child(1).int() == Some(1)).then(|| "{ _1 }".to_owned())
        }
        _ => (name == "it").then(|| "{ it }".to_owned()),
    }
}

impl<'a> Cop<'a> for RedundantMinMaxBy {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let method = node.method_name();
        let replacement = match method {
            "max_by" => "max",
            "min_by" => "min",
            "minmax_by" => "minmax",
            _ => return,
        };
        let Some(selector) = node
            .send_node()
            .filter(|send| send.is_call() && !send.has_arguments())
            .and_then(Node::loc_selector)
        else {
            return;
        };
        let Some(block) = identity_block(node) else {
            return;
        };
        let range = selector.with_end(node.end_pos());
        let message = format!("Use `{replacement}` instead of `{method} {block}`.");
        cx.add(range, message, |fix| fix.replace(range, replacement));
    }
}
