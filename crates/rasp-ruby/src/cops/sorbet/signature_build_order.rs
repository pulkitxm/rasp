use super::signature::{builders, is_signature};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |cx| {
        Box::new(SignatureBuildOrder {
            order: cx.config.strings("Order"),
        })
    },
    ..CopDef::new("Sorbet/SignatureBuildOrder")
};

struct SignatureBuildOrder {
    order: Vec<String>,
}

impl SignatureBuildOrder {
    fn position(&self, call: Node<'_>) -> Option<usize> {
        self.order.iter().rposition(|name| call.is_method(name))
    }

    fn sorted<'a>(&self, calls: &[Node<'a>]) -> Vec<Node<'a>> {
        let is_known = |call: &Node<'a>| self.position(*call).is_some();
        let mut sorted: Vec<_> = calls.iter().copied().filter(is_known).collect();
        sorted.sort_by_key(|call| self.position(*call));
        for (index, call) in calls.iter().enumerate() {
            if !is_known(call) {
                sorted.insert(index, *call);
            }
        }
        sorted
    }
}

fn names<'a>(calls: &[Node<'a>]) -> Vec<&'a str> {
    calls.iter().map(|call| call.method_name()).collect()
}

fn call_source(call: Node<'_>) -> String {
    let arguments: Vec<_> = call.arguments().into_iter().map(Node::source).collect();
    if arguments.is_empty() {
        call.method_name().to_owned()
    } else {
        format!("{}({})", call.method_name(), arguments.join(", "))
    }
}

fn is_movable<'a>(cx: &Cx<'a>, body: Node<'a>, calls: &[Node<'a>]) -> bool {
    let is_kept = |begin: usize| {
        let mut arguments = calls.iter().flat_map(|call| call.arguments());
        arguments.any(|argument| (argument.begin_pos()..argument.end_pos()).contains(&begin))
    };
    calls[0].receiver().is_none()
        && cx
            .comments_in_lines(body.first_line(), body.last_line())
            .iter()
            .map(|comment| comment.range.begin_pos())
            .filter(|begin| (body.begin_pos()..body.end_pos()).contains(begin))
            .all(is_kept)
}

impl<'a> Cop<'a> for SignatureBuildOrder {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node.body().filter(|_| is_signature(node)) else {
            return;
        };
        let mut calls = builders(node);
        calls.reverse();
        let sorted = self.sorted(&calls);
        let expected = names(&sorted);
        if expected == names(&calls) {
            return;
        }
        let message = format!(
            "Sig builders must be invoked in the following order: {}.",
            expected.join(", ")
        );
        cx.add(body, message, |fix| {
            if is_movable(cx, body, &calls) {
                let sources: Vec<_> = sorted.iter().map(|call| call_source(*call)).collect();
                fix.replace(body, sources.join("."));
            }
        });
    }
}
