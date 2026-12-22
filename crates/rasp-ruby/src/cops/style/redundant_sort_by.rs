use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(RedundantSortBy),
    ..CopDef::new("Style/RedundantSortBy")
};

struct RedundantSortBy;

fn returned_argument(node: Node<'_>) -> Option<&str> {
    let body = node.body().filter(|body| body.is(Kind::Lvar))?.sym(0)?;
    let is_returned = match node.kind() {
        Kind::Block => {
            matches!(*node.arguments(), [argument] if argument.is(Kind::Arg) && argument.sym(0) == Some(body))
        }
        Kind::Numblock => node.child(1).int() == Some(1) && body == "_1",
        _ => body == "it",
    };
    is_returned.then_some(body)
}

impl<'a> Cop<'a> for RedundantSortBy {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(send) = node
            .send_node()
            .filter(|send| send.is_call() && send.is_method("sort_by") && !send.has_arguments())
        else {
            return;
        };
        let (Some(name), Some(selector), Some(end)) =
            (returned_argument(node), send.loc_selector(), node.loc_end())
        else {
            return;
        };
        let block = if node.is(Kind::Block) {
            format!("|{name}| {name}")
        } else {
            name.to_owned()
        };
        let range = selector.join(end);
        let message = format!("Use `sort` instead of `sort_by {{ {block} }}`.");
        cx.add(range, message, |fix| fix.replace(range, "sort"));
    }
}
