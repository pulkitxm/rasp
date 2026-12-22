use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    incompatible: &["Style/RedundantSelf"],
    make: |_| Box::new(ColonMethodCall),
    ..CopDef::new("Style/ColonMethodCall")
};

struct ColonMethodCall;

fn is_java_interop(receiver: Node<'_>) -> bool {
    let root = std::iter::successors(Some(receiver), |node| node.receiver()).last();
    root.is_some_and(|node| {
        node.is(Kind::Const) && node.child(0).is_none() && node.short_name() == "Java"
    })
}

impl<'a> Cop<'a> for ColonMethodCall {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(dot), Some(receiver)) =
            (node.loc_dot().filter(|dot| dot.is("::")), node.receiver())
        else {
            return;
        };
        if !node.is_camel_case_method() && !is_java_interop(receiver) {
            cx.add(dot, "Do not use `::` for method calls.", |fix| {
                fix.replace(dot, ".");
            });
        }
    }
}
