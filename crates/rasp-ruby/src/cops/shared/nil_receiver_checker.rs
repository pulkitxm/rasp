use std::collections::HashSet;

use crate::ast::Node;
use crate::cops::shared::nil_methods::NIL_METHODS;
use crate::kind::Kind;

const SCOPES: &[Kind] = &[
    Kind::Def,
    Kind::Defs,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
];

struct Receiver<'a> {
    node: Node<'a>,
    binding: Option<(&'a str, Option<Node<'a>>)>,
}

#[must_use]
pub fn is_never_nil(receiver: Node<'_>, additional_nil_methods: &[String]) -> bool {
    let name = binding_name(receiver);
    let receiver = Receiver {
        node: receiver,
        binding: name.map(|name| (name, binding_scope(name, receiver))),
    };
    receiver.is_sole_condition_of_parent()
        || receiver.is_dereferenced_before(additional_nil_methods)
}

fn binding_name(node: Node<'_>) -> Option<&str> {
    if node.is(Kind::Lvar) {
        node.sym(0)
    } else {
        (node.is(Kind::Send) && node.child_count() == 2 && node.is_command("it")).then_some("it")
    }
}

fn binds_name(block: Node<'_>, name: &str) -> bool {
    match block.kind() {
        Kind::Block => {
            block
                .argument_list()
                .iter()
                .any(|argument| argument.sym(0) == Some(name))
                || (name == "it" && block.arguments().is_empty())
        }
        Kind::Numblock => {
            let count = block.child(1).int().unwrap_or(0);
            name == "it" || (1..=count).any(|index| name == format!("_{index}"))
        }
        _ => name == "it",
    }
}

fn binding_scope<'a>(name: &str, node: Node<'a>) -> Option<Node<'a>> {
    let mut node = node;
    while let Some(parent) = node.parent() {
        if parent.is_any(SCOPES)
            || (parent.is_any_block()
                && parent.body().is_some_and(|body| body.same(node))
                && binds_name(parent, name))
        {
            return Some(parent);
        }
        node = parent;
    }
    None
}

fn is_else_branch(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.is(Kind::If) && parent.else_branch() == Some(node))
}

fn is_reached_in_sequence(node: Node<'_>) -> bool {
    let is_ensure_branch = node.parent().is_some_and(|parent| {
        parent.is(Kind::Ensure) && parent.node(1).is_some_and(|branch| branch.same(node))
    });
    !node.is(Kind::Resbody)
        && !is_ensure_branch
        && (!is_else_branch(node) || (node.is(Kind::If) && !node.is_elsif()))
}

fn evaluated_parts(node: Node<'_>) -> Vec<Node<'_>> {
    match node.kind() {
        Kind::Send => {
            let mut parts = node.arguments();
            parts.extend(node.receiver());
            parts
        }
        Kind::Begin | Kind::If | Kind::Case | Kind::And | Kind::Or => {
            node.node(0).into_iter().collect()
        }
        Kind::Pair => node.child_nodes().collect(),
        Kind::When => node.conditions(),
        Kind::Lvasgn | Kind::Ivasgn | Kind::Cvasgn | Kind::Gvasgn | Kind::Casgn => {
            node.expression().into_iter().collect()
        }
        _ => Vec::new(),
    }
}

impl<'a> Receiver<'a> {
    fn is_same_binding(&self, node: Node<'a>) -> bool {
        self.binding.is_none_or(|(name, scope)| {
            binding_scope(name, node).map(Node::id) == scope.map(Node::id)
        })
    }

    fn is_dereferenced_before(&self, additional_nil_methods: &[String]) -> bool {
        let mut seen = HashSet::new();
        let mut pending: Vec<_> = self.node.parent().into_iter().collect();
        while let Some(node) = pending.pop() {
            if !seen.insert(node.id()) || node.is_any(SCOPES) {
                continue;
            }
            if node.is(Kind::Send)
                && let Some(receiver) = node.receiver()
                && receiver == self.node
                && self.is_same_binding(receiver)
            {
                let method = node.method_name();
                if !NIL_METHODS.contains(&method)
                    && !additional_nil_methods.iter().any(|name| name == method)
                {
                    return true;
                }
                continue;
            }
            pending.extend(evaluated_parts(node));
            if is_reached_in_sequence(node) {
                pending.extend(
                    node.left_siblings()
                        .into_iter()
                        .filter_map(|sibling| sibling.node()),
                );
            }
            pending.extend(node.parent());
        }
        false
    }

    fn is_sole_condition_of_parent(&self) -> bool {
        let mut child = self.node;
        while let Some(mut parent) = child.parent() {
            if parent.is(Kind::If) {
                if !parent.is_unless()
                    && let Some(condition) = parent.condition()
                    && !child.same(condition)
                    && self.is_checked_by(condition)
                {
                    return true;
                }
                while parent.is_elsif()
                    && let Some(outer) = parent.parent()
                {
                    parent = outer;
                }
            } else if is_else_branch(parent)
                && let Some(outer) = parent.parent()
            {
                parent = outer;
            }
            child = parent;
        }
        false
    }

    fn is_checked_by(&self, condition: Node<'a>) -> bool {
        if condition == self.node && self.is_same_binding(condition) {
            return true;
        }
        if !condition.is(Kind::Csend) {
            return false;
        }
        let mut root = condition.receiver();
        while let Some(inner) = root.filter(|node| node.is_call()).and_then(Node::receiver) {
            root = Some(inner);
        }
        root.is_some_and(|root| root == self.node && self.is_same_binding(root))
    }
}
