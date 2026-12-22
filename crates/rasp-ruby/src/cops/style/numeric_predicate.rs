use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==", ">", "<", "positive?", "negative?", "zero?"],
    autocorrect: true,
    make: |cx| Box::new(NumericPredicate(AllowedPatterns::new(cx))),
    ..CopDef::new("Style/NumericPredicate")
};

const REPLACEMENTS: &[(&str, &str)] = &[("zero?", "=="), ("positive?", ">"), ("negative?", "<")];

struct NumericPredicate(AllowedPatterns);

fn is_zero(node: Node<'_>) -> bool {
    node.is(Kind::Int) && node.child(0).int() == Some(0)
}

fn comparison(node: Node<'_>) -> Option<(Node<'_>, &str)> {
    if !node.is_method_in(&["==", ">", "<"]) || node.child_count() != 3 {
        return None;
    }
    let (left, right) = node.receiver().zip(node.first_argument())?;
    if !left.is(Kind::Gvar) && is_zero(right) {
        return Some((left, node.method_name()));
    }
    let inverted = match node.method_name() {
        ">" => "<",
        "<" => ">",
        name => name,
    };
    (is_zero(left) && !right.is(Kind::Gvar)).then_some((right, inverted))
}

fn to_predicate(node: Node<'_>) -> Option<(&str, String)> {
    let (numeric, operator) = comparison(node)?;
    let (predicate, _) = REPLACEMENTS.iter().find(|(_, op)| *op == operator)?;
    let source = numeric.source();
    let needs_parentheses =
        numeric.is(Kind::Send) && numeric.is_operator_method() && !numeric.is_parenthesized();
    Some((
        operator,
        if needs_parentheses {
            format!("({source}).{predicate}")
        } else {
            format!("{source}.{predicate}")
        },
    ))
}

fn to_comparison(node: Node<'_>) -> Option<(&str, String)> {
    let numeric = node.receiver().filter(|_| node.child_count() == 2)?;
    let (_, operator) = REPLACEMENTS.iter().find(|(name, _)| node.is_method(name))?;
    let needs_parentheses = node.parent().is_some_and(|parent| {
        parent.is_call()
            && (parent.receiver().is_some_and(|r| r.same(node))
                || (parent.is_operator_method() && !parent.is_method_in(&["[]", "[]="])))
    });
    let source = numeric.source();
    Some((
        node.method_name(),
        if needs_parentheses {
            format!("({source} {operator} 0)")
        } else {
            format!("{source} {operator} 0")
        },
    ))
}

fn is_handled_by_bitwise_predicate(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let is_bitwise = node.receiver().is_some_and(|receiver| {
        let inner = if receiver.is(Kind::Begin) && receiver.child_count() == 1 {
            receiver.node(0)
        } else {
            Some(receiver)
        };
        inner.is_some_and(|n| n.is(Kind::Send) && n.child_count() == 3 && n.is_method("&"))
    });
    let is_candidate = match node.child_count() {
        2 => node.is_method_in(&["positive?", "zero?"]),
        3 => node.is_method_in(&[">", "=="]) && node.first_argument().is_some_and(is_zero),
        _ => false,
    };
    is_bitwise
        && is_candidate
        && cx.ruby >= super::bitwise_predicate::COP.min_ruby
        && cx.all.cop_enabled("Style/BitwisePredicate")
}

impl NumericPredicate {
    fn is_allowed(&self, cx: &Cx<'_>, name: &str) -> bool {
        is_allowed_method(cx.config, name) || self.0.matches(cx, name)
    }
}

impl<'a> Cop<'a> for NumericPredicate {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let found = if cx.is_style("predicate") {
            to_predicate(node)
        } else {
            to_comparison(node)
        };
        let Some((operator, replacement)) = found else {
            return;
        };
        if (cx.ruby < 23 && matches!(operator, ">" | "<"))
            || is_handled_by_bitwise_predicate(cx, node)
            || self.is_allowed(cx, node.method_name())
            || node.ancestors().any(|ancestor| {
                (ancestor.is(Kind::Send) || ancestor.is_any_block())
                    && self.is_allowed(cx, ancestor.method_name())
            })
        {
            return;
        }
        let message = format!("Use `{replacement}` instead of `{}`.", node.source());
        cx.add(node, message, |fix| {
            if !node
                .ancestors()
                .any(|ancestor| ancestor.is(Kind::Send) && cx.is_ignored_node(ancestor))
            {
                fix.replace(node, &replacement);
                cx.ignore_node(node);
            }
        });
    }
}
