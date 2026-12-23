use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub const NESTING: &[Kind] = &[Kind::Send, Kind::Def, Kind::Block, Kind::Begin];

#[must_use]
pub fn is_inside_example<'a>(language: &Language, node: Node<'a>) -> bool {
    node.ancestors().any(|outer| language.is_example(outer))
}

#[must_use]
pub fn is_inside_example_group<'a>(language: &Language, node: Node<'a>) -> bool {
    std::iter::once(node)
        .chain(node.ancestors())
        .find(|outer| {
            outer
                .parent()
                .is_none_or(|parent| parent.is(Kind::Begin) && parent.parent().is_none())
        })
        .is_some_and(|root| language.is_spec_group(root))
}

#[must_use]
pub fn is_inside_def(node: Node<'_>) -> bool {
    node.ancestors().any(Node::is_any_def)
}

#[must_use]
pub fn namespace(node: Node<'_>) -> Vec<String> {
    let mut names: Vec<_> = node
        .ancestors()
        .filter(|outer| outer.is_any(&[Kind::Class, Kind::Module]))
        .filter_map(Node::defined_module_name)
        .collect();
    names.reverse();
    names
        .iter()
        .flat_map(|name| name.split("::").map(ToOwned::to_owned))
        .collect()
}

#[must_use]
pub fn top_level_groups<'a>(cx: &Cx<'a>) -> Vec<Node<'a>> {
    let mut root = cx.root;
    while let Some(node) = root.filter(|node| node.is_any(&[Kind::Class, Kind::Module])) {
        root = node.body();
    }
    let nodes: Vec<_> = match root {
        Some(node) if node.is(Kind::Begin) => node.child_nodes().collect(),
        other => other.into_iter().collect(),
    };
    let language = Language::of(cx);
    nodes
        .into_iter()
        .filter(|node| language.is_spec_group(*node))
        .collect()
}

#[must_use]
pub fn find_in_scope<'a>(
    language: &Language,
    group: Node<'a>,
    is_wanted: impl Fn(Node<'a>) -> bool,
) -> Vec<Node<'a>> {
    let mut found = Vec::new();
    let mut pending: Vec<_> = group.child_nodes().rev().collect();
    while let Some(node) = pending.pop() {
        if is_wanted(node) {
            found.push(node);
        } else if !language.is_scope_change(node) && !language.is_example(node) {
            pending.extend(node.child_nodes().rev());
        }
    }
    found
}

#[must_use]
pub fn body_statements(node: Node<'_>) -> Vec<Node<'_>> {
    node.body()
        .map(|body| body.child_nodes().collect())
        .unwrap_or_default()
}

#[must_use]
pub fn outer_example_group<'a>(language: &Language, node: Node<'a>) -> Option<Node<'a>> {
    node.ancestors()
        .find(|outer| outer.is(Kind::Block) && language.is_example_group(*outer))
}

#[must_use]
pub fn subject_name<'a>(language: &Language, node: Node<'a>) -> Option<&'a str> {
    let call = node.send_node().filter(|_| language.is_subject(node))?;
    match call.arguments()[..] {
        [] => Some(call.method_name()),
        [name] if name.is(Kind::Sym) => name.sym(0),
        _ => None,
    }
}
