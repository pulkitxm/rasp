use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    methods: &["print", "puts", "warn"],
    autocorrect: true,
    make: |_| Box::new(RedundantStringCoercion),
    ..CopDef::new("Lint/RedundantStringCoercion")
};

struct RedundantStringCoercion;

fn is_heredoc_open_after(receiver: Node<'_>) -> bool {
    receiver.each_node().any(|part| {
        part.is_any_str()
            && part
                .loc(LocKey::HeredocEnd)
                .is_some_and(|end| end.end_pos() > receiver.end_pos())
    })
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>, context: &str) {
    if !node.is_call() || !node.is_method("to_s") || node.has_arguments() {
        return;
    }
    let (Some(selector), receiver) = (node.loc_selector(), node.receiver()) else {
        return;
    };
    let message = if receiver.is_some() {
        format!("Redundant use of `Object#to_s` in {context}.")
    } else {
        format!("Use `self` instead of `Object#to_s` in {context}.")
    };
    cx.add(selector, message, |fix| {
        let Some(receiver) = receiver else {
            fix.replace(node, "self");
            return;
        };
        let start = node
            .loc_dot()
            .filter(|_| is_heredoc_open_after(receiver))
            .unwrap_or_else(|| receiver.range().end());
        fix.remove(start.join(node.range().end()));
    });
}

impl<'a> Cop<'a> for RedundantStringCoercion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is(Kind::Send) {
            for interpolation in node.child_nodes().filter(|n| n.is(Kind::Begin)) {
                if let Some(value) = interpolation.last_child().node() {
                    check(cx, value, "interpolation");
                }
            }
        } else if node.receiver().is_none() {
            for argument in node.arguments() {
                check(cx, argument, &format!("`{}`", node.method_name()));
            }
        }
    }
}
