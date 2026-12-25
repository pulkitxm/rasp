use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::nil_methods::is_nil_method;
use crate::cops::shared::rescue_node::is_rescue_modifier;
use crate::kind::Kind;
use crate::source::{Range, is_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    min_ruby: 23,
    autocorrect: true,
    make: |_| Box::new(SafeNavigationChain),
    ..CopDef::new("Lint/SafeNavigationChain")
};

const MSG: &str = "Do not chain ordinary method call after safe navigation operator.";

struct SafeNavigationChain;

fn safe_navigation(node: Node<'_>) -> Option<Node<'_>> {
    node.receiver().filter(|receiver| {
        let is_safe = |call: Option<Node<'_>>| call.is_some_and(|n| n.is(Kind::Csend));
        match receiver.kind() {
            Kind::Csend => true,
            Kind::Block | Kind::Numblock | Kind::Itblock => is_safe(receiver.send_node()),
            Kind::Begin => receiver.child_count() == 1 && is_safe(receiver.node(0)),
            _ => false,
        }
    })
}

fn requires_safe_navigation(node: Node<'_>) -> bool {
    let Some(parent) = node.parent().filter(|parent| parent.is(Kind::And)) else {
        return true;
    };
    parent.rhs() != Some(node)
        || parent.lhs().and_then(Node::receiver) != parent.rhs().and_then(Node::receiver)
}

fn is_guarded_branch<'a>(
    node: Node<'a>,
    safe: Node<'a>,
    branch: fn(Node<'a>) -> Option<Node<'a>>,
) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is(Kind::If) && is_node(branch(parent), node) && parent.condition() == Some(safe)
    })
}

fn is_node(found: Option<Node<'_>>, node: Node<'_>) -> bool {
    found.is_some_and(|n| n.same(node))
}

fn is_brackets(node: Node<'_>) -> bool {
    node.is_method_in(&["[]", "[]="])
}

fn replacement(node: Node<'_>, range: Range<'_>) -> String {
    if is_brackets(node) {
        let arguments: Vec<_> = node.arguments().into_iter().map(Node::source).collect();
        return format!("&.{}({})", node.method_name(), arguments.join(", "));
    }
    let source = range.source();
    let dot = if source.starts_with('.') { "" } else { "." };
    format!("&{dot}{source}")
}

fn takes_arguments(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Yield | Kind::Super | Kind::Return | Kind::Break | Kind::Next => true,
        kind => kind.is_call() && !node.is_assignment() && !node.is_operator_method(),
    }
}

fn is_sole_argument(node: Node<'_>, parent: Node<'_>) -> bool {
    parent.arguments().len() == 1
        && is_node(parent.first_argument(), node)
        && !(parent.is_parenthesized() && parent.is_multiline())
        && !node
            .src()
            .from(node.end_pos())
            .trim_start_matches(is_space)
            .starts_with(',')
}

fn is_condition(node: Node<'_>, parent: Node<'_>) -> bool {
    match parent.kind() {
        Kind::And | Kind::Or => parent.is_semantic_operator(),
        Kind::If => !parent.is_ternary() && is_node(parent.condition(), node),
        Kind::While
        | Kind::Until
        | Kind::WhilePost
        | Kind::UntilPost
        | Kind::Case
        | Kind::CaseMatch => is_node(parent.condition(), node),
        _ => false,
    }
}

fn is_statement<'a>(cx: &Cx<'a>, node: Node<'a>, parent: Node<'a>) -> bool {
    match parent.kind() {
        Kind::Begin | Kind::Kwbegin | Kind::Rescue | Kind::Ensure => true,
        Kind::Block
        | Kind::Numblock
        | Kind::Itblock
        | Kind::When
        | Kind::InPattern
        | Kind::While
        | Kind::Until
        | Kind::Class
        | Kind::Module
        | Kind::Sclass => is_node(parent.body(), node),
        Kind::If | Kind::Case | Kind::CaseMatch => {
            !parent.is_ternary() && !is_node(parent.condition(), node)
        }
        Kind::Def | Kind::Defs => !parent.is_endless(),
        Kind::Resbody => is_node(parent.body(), node) && !is_rescue_modifier(cx, parent),
        _ => {
            parent.is_assignment()
                && is_node(parent.last_child().node(), node)
                && parent
                    .parent()
                    .is_none_or(|outer| is_statement(cx, parent, outer))
        }
    }
}

fn requires_parentheses<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    if node.loc_dot().is_some() || is_brackets(node) {
        return false;
    }
    let Some(parent) = node.parent() else {
        return false;
    };
    if takes_arguments(parent) {
        return !is_sole_argument(node, parent);
    }
    !is_condition(node, parent) && !is_statement(cx, node, parent)
}

impl<'a> Cop<'a> for SafeNavigationChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(safe) = safe_navigation(node) else {
            return;
        };
        if !requires_safe_navigation(node)
            || is_nil_method(cx, node.method_name())
            || node.is_method_in(&["+@", "-@"])
            || is_guarded_branch(node, safe, Node::if_branch)
        {
            return;
        }
        let begin = node.loc_dot().unwrap_or_else(|| safe.range().end());
        let range = begin.join(node.range().end());
        cx.add(range, MSG, |fix| {
            if is_guarded_branch(node, safe, Node::else_branch) {
                return;
            }
            fix.replace(range, replacement(node, range));
            if requires_parentheses(cx, node) {
                fix.wrap(node, "(", ")");
            }
        });
    }
}
