use std::fmt::Write as _;

use crate::ast::{Child, Node};
use crate::config::Value;
use crate::kind::Kind;
use crate::util::inspect;

fn inspect_child(node: Node<'_>, child: Child<'_>) -> String {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    match child {
        Child::None => "nil".to_owned(),
        Child::Node(node) => to_sexp(node, 0),
        Child::Sym(name) => Value::Sym(name.to_owned()).inspect(),
        Child::Str(bytes) if node.is_any(&[Kind::Rational, Kind::Complex]) => text(bytes),
        Child::Str(bytes) => inspect(&text(bytes)),
        Child::Int(digits) => child
            .int()
            .map_or_else(|| digits.replace('_', ""), |number| number.to_string()),
        Child::Float(_) => child
            .float()
            .map_or_else(String::new, |number| Value::Float(number).to_string()),
    }
}

#[must_use]
pub fn to_sexp(node: Node<'_>, depth: usize) -> String {
    let mut out = format!(
        "{}({}",
        "  ".repeat(depth),
        node.kind().name().replace('_', "-")
    );
    for child in node.children() {
        _ = match child {
            Child::Node(inner) => write!(out, "\n{}", to_sexp(inner, depth + 1)),
            leaf => write!(out, " {}", inspect_child(node, leaf)),
        };
    }
    out.push(')');
    out
}
