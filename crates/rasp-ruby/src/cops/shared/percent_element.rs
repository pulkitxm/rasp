use crate::ast::Node;
use crate::config::Value;
use crate::kind::Kind;
use crate::util::inspect;

fn text(node: Node<'_>) -> String {
    match node.kind() {
        Kind::Dstr => node.child_nodes().map(text).collect(),
        Kind::Str => node.str_value().unwrap_or_default().to_owned(),
        _ => node.source().to_owned(),
    }
}

#[must_use]
pub fn inspect_element(node: Node<'_>) -> Option<String> {
    match node.kind() {
        Kind::Str | Kind::Dstr => Some(inspect(&text(node))),
        Kind::Sym => Some(Value::Sym(node.sym(0)?.to_owned()).inspect()),
        _ => None,
    }
}
