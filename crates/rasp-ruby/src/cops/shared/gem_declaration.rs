use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

crate::regexes! {
    VERSION = r"^\s*[~<>=]*\s*[0-9.]+";
}

#[must_use]
pub fn is_gem_declaration(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_command("gem")
        && node.first_argument().is_some_and(|name| name.is(Kind::Str))
}

fn is_commit_reference(pair: Node<'_>) -> bool {
    let is_reference =
        |key: Node<'_>| key.is(Kind::Sym) && matches!(key.sym(0), Some("branch" | "ref" | "tag"));
    pair.is(Kind::Pair)
        && pair.key().is_some_and(is_reference)
        && pair.value().is_some_and(|value| value.is(Kind::Str))
}

fn is_version(argument: Node<'_>) -> bool {
    match argument.kind() {
        Kind::Str => argument
            .str_value()
            .is_some_and(|text| VERSION.is_match(text)),
        Kind::Hash => argument.child_nodes().any(is_commit_reference),
        _ => false,
    }
}

pub fn check_version<'a>(cx: &Cx<'a>, node: Node<'a>, label: &str) {
    let has_version = node.arguments().into_iter().any(is_version);
    let expected = match (cx.style(), has_version) {
        ("required", false) => "required",
        ("forbidden", true) => "forbidden",
        _ => return,
    };
    cx.offense(
        node,
        format!("{label} version specification is {expected}."),
    );
}
