use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    make: |cx| {
        Box::new(PredicateMethod {
            allowed: AllowedPatterns::new(cx),
            is_conservative: cx
                .config
                .str("Mode")
                .is_none_or(|mode| mode == "conservative"),
            wayward: cx.config.strings("WaywardPredicates"),
        })
    },
    ..CopDef::new("Naming/PredicateMethod")
};

struct PredicateMethod {
    allowed: AllowedPatterns,
    is_conservative: bool,
    wayward: Vec<String>,
}

#[derive(Clone, Copy)]
enum Returned<'a> {
    Node(Node<'a>),
    Literal,
}

fn returned_value(node: Node<'_>) -> Returned<'_> {
    if !node.is(Kind::Return) {
        return Returned::Node(node);
    }
    match *node.arguments() {
        [only] => Returned::Node(only),
        _ => Returned::Literal,
    }
}

fn last_value(node: Node<'_>) -> Returned<'_> {
    if node.is(Kind::Begin) {
        node.last_child()
            .node()
            .map_or(Returned::Literal, returned_value)
    } else {
        returned_value(node)
    }
}

fn collect<'a>(value: Returned<'a>, out: &mut Vec<Returned<'a>>) {
    let Returned::Node(node) = value else {
        out.push(value);
        return;
    };
    let branch_value = |branch: Option<Node<'a>>| branch.map_or(Returned::Literal, last_value);
    match node.kind() {
        Kind::And | Kind::Or => {
            for side in node.child_nodes() {
                collect(Returned::Node(side), out);
            }
        }
        Kind::While | Kind::Until => collect(branch_value(node.body()), out),
        Kind::If | Kind::Case | Kind::CaseMatch => {
            for branch in node.branches() {
                collect(branch_value(branch), out);
            }
            if node.else_branch().is_none() {
                out.push(Returned::Literal);
            }
        }
        _ => out.push(value),
    }
}

fn return_values(body: Node<'_>) -> Vec<Returned<'_>> {
    let mut out = Vec::new();
    if !body.is(Kind::Begin) {
        collect(returned_value(body), &mut out);
    }
    for node in body.descendants_of(&[Kind::Return]) {
        collect(returned_value(node), &mut out);
    }
    collect(last_value(body), &mut out);
    out
}

impl PredicateMethod {
    fn is_boolean_call(&self, node: Node<'_>) -> bool {
        node.is_call()
            && !self.wayward.iter().any(|name| node.is_method(name))
            && (node.is_comparison_method()
                || node.is_predicate_method()
                || node.is_negation_method())
    }

    fn is_boolean(&self, value: Returned<'_>) -> bool {
        matches!(value, Returned::Node(node)
            if node.kind().is_boolean() || self.is_boolean_call(node))
    }

    fn is_unknown(&self, value: Returned<'_>) -> bool {
        matches!(value, Returned::Node(node)
            if is_super(value) || (node.is_call() && !self.is_boolean_call(node)))
    }

    fn message(&self, node: Node<'_>, values: &[Returned<'_>]) -> Option<&'static str> {
        if self.is_conservative && values.iter().any(|value| self.is_unknown(*value)) {
            return None;
        }
        if !node.is_predicate_method() {
            let mut own = values.iter().filter(|value| !is_super(**value)).peekable();
            return (own.peek().is_some() && own.all(|value| self.is_boolean(*value)))
                .then_some("Predicate method names should end with `?`.");
        }
        if self.is_conservative && values.iter().any(|value| self.is_boolean(*value)) {
            return None;
        }
        values
            .iter()
            .any(|value| match value {
                Returned::Node(node) => node.is_literal() && !node.kind().is_boolean(),
                Returned::Literal => true,
            })
            .then_some("Non-predicate method names should not end with `?`.")
    }

    fn is_allowed(&self, node: Node<'_>, cx: &Cx<'_>) -> bool {
        let name = node.method_name();
        name == "initialize"
            || is_allowed_method(cx.config, name)
            || self.allowed.matches(cx, name)
            || (cx.config.truthy("AllowBangMethods") && node.is_bang_method())
            || node.is_operator_method()
    }
}

fn is_super(value: Returned<'_>) -> bool {
    matches!(value, Returned::Node(node) if node.is_any(&[Kind::Super, Kind::Zsuper]))
}

impl<'a> Cop<'a> for PredicateMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node.body() else {
            return;
        };
        if self.is_allowed(node, cx) {
            return;
        }
        if let Some(message) = self.message(node, &return_values(body))
            && let Some(name) = node.loc_name()
        {
            cx.offense(name, message);
        }
    }
}
