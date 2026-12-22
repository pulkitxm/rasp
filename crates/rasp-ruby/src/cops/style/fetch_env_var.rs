use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["[]"],
    autocorrect: true,
    make: |_| Box::new(FetchEnvVar),
    ..CopDef::new("Style/FetchEnvVar")
};

struct FetchEnvVar;

fn is_allowed_variable(cx: &Cx<'_>, key: Node<'_>) -> bool {
    key.is(Kind::Str)
        && key.str_value().is_some_and(|name| {
            cx.config
                .strings("AllowedVariables")
                .iter()
                .any(|allowed| allowed == name)
        })
}

fn is_partially_matched(node: Node<'_>, condition: Node<'_>) -> bool {
    let children: Vec<_> = node.child_nodes().collect();
    children.iter().enumerate().all(|(index, child)| {
        !children[..index].contains(child) && condition.child_nodes().any(|c| c == *child)
    })
}

fn is_used_in_condition(node: Node<'_>, condition: Node<'_>) -> bool {
    if condition.is(Kind::Send) {
        if condition.is_assignment_method() && is_partially_matched(node, condition) {
            return true;
        }
        if !condition.is_comparison_method() && !condition.is_predicate_method() {
            return false;
        }
    }
    condition.child_nodes().any(|child| child == node)
}

fn is_if_condition_in_body(node: Node<'_>) -> bool {
    node.ancestor_of(&[Kind::If])
        .and_then(Node::condition)
        .is_some_and(|condition| {
            (condition.is(Kind::Send) && condition.child_nodes().eq(node.child_nodes()))
                || is_used_in_condition(node, condition)
        })
}

fn is_allowed_use(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let is_first = parent.node(0) == Some(node);
    is_if_condition_in_body(node)
        || (parent.is(Kind::Send) && (parent.is_prefix_bang() || parent.is_comparison_method()))
        || (parent.is_call() && is_first && (parent.is_dot() || parent.is_safe_navigation()))
        || (parent.is_assignment() && is_first)
        || (parent.is(Kind::Or)
            && (is_first || parent.parent().is_some_and(|outer| outer.is(Kind::Or))))
}

impl<'a> Cop<'a> for FetchEnvVar {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(receiver), Some(key), 3) =
            (node.receiver(), node.first_argument(), node.child_count())
        else {
            return;
        };
        if !receiver.is_global_const("ENV") || is_allowed_variable(cx, key) || is_allowed_use(node)
        {
            return;
        }
        let key = key.source();
        let default = if cx.config.get("DefaultToNil").is_none_or(Value::truthy) {
            ", nil"
        } else {
            ""
        };
        let message = format!("Use `ENV.fetch({key}{default})` instead of `ENV[{key}]`.");
        cx.add(node, message, |fix| {
            fix.replace(node, format!("{}.fetch({key}{default})", receiver.source()));
        });
    }
}
