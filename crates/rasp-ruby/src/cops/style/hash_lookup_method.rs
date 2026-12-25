use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_receivers::is_allowed_receiver;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["[]", "fetch"],
    autocorrect: true,
    make: |_| Box::new(HashLookupMethod),
    ..CopDef::new("Style/HashLookupMethod")
};

struct HashLookupMethod;

fn is_forwarded_or_splatted(argument: Node<'_>) -> bool {
    if argument.is(Kind::Hash) && !argument.is_braces() {
        return argument.child_nodes().any(Node::is_kwsplat_like);
    }
    argument.is_any(&[
        Kind::ForwardedArgs,
        Kind::ForwardedRestarg,
        Kind::Splat,
        Kind::BlockPass,
    ])
}

fn has_comment_before_dot<'a>(cx: &Cx<'a>, node: Node<'a>, receiver: Node<'a>) -> bool {
    node.loc_dot()
        .is_some_and(|dot| cx.contains_comment(receiver.range().end().join(dot)))
}

fn is_env_fetch_preferred(cx: &Cx<'_>, receiver: Node<'_>) -> bool {
    receiver.is_global_const("ENV") && cx.all.status("Style/FetchEnvVar").is_true()
}

fn is_compound_assignment_target(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.kind().is_shorthand_asgn() && parent.node(0) == Some(node))
}

fn check_fetch<'a>(cx: &Cx<'a>, node: Node<'a>, receiver: Node<'a>, key: Node<'a>) {
    if node.is_block_literal()
        || node.is(Kind::Csend)
        || is_forwarded_or_splatted(key)
        || has_comment_before_dot(cx, node, receiver)
        || is_env_fetch_preferred(cx, receiver)
    {
        return;
    }
    let Some(selector) = node.loc_selector() else {
        return;
    };
    cx.ignore_node(key);
    cx.add(selector, "Use `Hash#[]` instead of `Hash#fetch`.", |fix| {
        let range = receiver.range().end().with_end(node.end_pos());
        fix.replace(range, format!("[{}]", key.source()));
    });
}

fn check_brackets<'a>(cx: &Cx<'a>, node: Node<'a>, receiver: Option<Node<'a>>, key: Node<'a>) {
    let is_literal_constructor = receiver.is_some_and(|receiver| {
        receiver.is_global_const("Array") || receiver.is_global_const("Hash")
    });
    if is_literal_constructor || is_compound_assignment_target(node) {
        return;
    }
    cx.ignore_node(key);
    cx.add(node, "Use `Hash#fetch` instead of `Hash#[]`.", |fix| {
        let dot = if node.loc_dot().is_some() { "" } else { "." };
        if let Some(selector) = node.loc_selector() {
            fix.replace(
                selector.join(node.range().end()),
                format!("{dot}fetch({})", key.source()),
            );
        }
    });
}

impl<'a> Cop<'a> for HashLookupMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let receiver = node.receiver();
        let (Some(key), 3) = (node.first_argument(), node.child_count()) else {
            return;
        };
        if receiver.is_some_and(|receiver| is_allowed_receiver(cx, receiver))
            || cx.is_part_of_ignored_node(node)
        {
            return;
        }
        match (cx.style(), node.method_name(), receiver) {
            ("brackets", "fetch", Some(receiver)) => check_fetch(cx, node, receiver, key),
            ("fetch", "[]", _) => check_brackets(cx, node, receiver, key),
            _ => {}
        }
    }
}
