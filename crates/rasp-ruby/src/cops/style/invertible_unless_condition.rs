use std::collections::HashMap;

use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |cx| {
        let methods = cx
            .config
            .map("InverseMethods")
            .into_iter()
            .flatten()
            .filter_map(|(name, inverse)| match inverse {
                Value::Sym(inverse) => Some((name.strip_prefix(':')?.to_owned(), inverse.clone())),
                _ => None,
            })
            .collect();
        Box::new(InvertibleUnlessCondition { methods })
    },
    ..CopDef::new("Style/InvertibleUnlessCondition")
};

struct InvertibleUnlessCondition {
    methods: HashMap<String, String>,
}

fn is_inheritance_check(node: Node<'_>) -> bool {
    node.is_method("<")
        && node.first_argument().is_none_or(|argument| {
            argument.is(Kind::Const)
                && argument.short_name().to_uppercase() != argument.short_name()
        })
}

fn inverse_operator(node: Node<'_>) -> &'static str {
    match node.operator_text() {
        "&&" => "||",
        "||" => "&&",
        "and" => "or",
        _ => "and",
    }
}

fn is_parenthesized_when_inverted(node: Node<'_>, operand: Node<'_>) -> bool {
    node.is(Kind::Or) && operand.is(Kind::And)
}

impl InvertibleUnlessCondition {
    fn is_invertible(&self, node: Option<Node<'_>>) -> bool {
        node.is_some_and(|node| match node.kind() {
            Kind::Begin => node.child_count() == 1 && self.is_invertible(node.node(0)),
            Kind::Send => {
                !is_inheritance_check(node)
                    && (node.is_method("!") || self.methods.contains_key(node.method_name()))
            }
            Kind::Or | Kind::And => {
                self.is_invertible(node.lhs()) && self.is_invertible(node.rhs())
            }
            _ => false,
        })
    }

    fn inverse(&self, node: Node<'_>) -> &str {
        self.methods
            .get(node.method_name())
            .map_or("", String::as_str)
    }

    fn preferred(&self, node: Node<'_>) -> String {
        match node.kind() {
            Kind::Begin => {
                let inner = node.node(0).map(|inner| self.preferred(inner));
                format!("({})", inner.unwrap_or_default())
            }
            Kind::Send => self.preferred_call(node),
            _ => {
                let sides: Vec<_> = node
                    .child_nodes()
                    .map(|operand| {
                        let preferred = self.preferred(operand);
                        if is_parenthesized_when_inverted(node, operand) {
                            format!("({preferred})")
                        } else {
                            preferred
                        }
                    })
                    .collect();
                sides.join(&format!(" {} ", inverse_operator(node)))
            }
        }
    }

    fn preferred_call(&self, node: Node<'_>) -> String {
        let receiver = node.receiver().map(Node::source);
        if node.is_method("!") {
            return receiver.unwrap_or_default().to_owned();
        }
        let inverse = self.inverse(node);
        let sources: Vec<_> = node.arguments().into_iter().map(Node::source).collect();
        let arguments = sources.join(", ");
        if node.has_arguments() && node.is_operator_method() {
            return format!("{} {inverse} {arguments}", receiver.unwrap_or_default());
        }
        let call = receiver.map_or_else(
            || inverse.to_owned(),
            |receiver| format!("{receiver}.{inverse}"),
        );
        if !node.has_arguments() {
            call
        } else if node.is_parenthesized() {
            format!("{call}({arguments})")
        } else {
            format!("{call} {arguments}")
        }
    }

    fn correct<'a>(&self, fix: &mut Corrector<'a>, node: Node<'a>) {
        match node.kind() {
            Kind::Send => {
                if let Some(selector) = node.loc_selector() {
                    if node.is_method("!") {
                        fix.remove(selector);
                    } else {
                        fix.replace(selector, self.inverse(node));
                    }
                }
            }
            Kind::Or | Kind::And => {
                if let Some(operator) = node.loc_operator() {
                    fix.replace(operator, inverse_operator(node));
                }
                for operand in node.child_nodes() {
                    self.correct(fix, operand);
                    if is_parenthesized_when_inverted(node, operand) {
                        fix.wrap(operand, "(", ")");
                    }
                }
            }
            _ => {
                if let Some(inner) = node.node(0) {
                    self.correct(fix, inner);
                }
            }
        }
    }
}

impl<'a> Cop<'a> for InvertibleUnlessCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((condition, keyword)) = node.condition().zip(node.loc_keyword()) else {
            return;
        };
        if !node.is_unless() || !self.is_invertible(Some(condition)) {
            return;
        }
        let message = format!(
            "Prefer `if {}` over `unless {}`.",
            self.preferred(condition),
            condition.source()
        );
        cx.add(node, message, |fix| {
            fix.replace(keyword, "if");
            self.correct(fix, condition);
        });
    }
}
