use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Send, Kind::Casgn, Kind::Class],
    methods: &["remove_const"],
    make: |_| Box::new(ConstantReassignment::default()),
    ..CopDef::new("Lint/ConstantReassignment")
};

#[derive(Default)]
struct ConstantReassignment {
    definitions: HashSet<String>,
}

fn path(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    std::iter::successors(node.namespace(), |space| {
        space.namespace().filter(|_| space.is(Kind::Const))
    })
}

fn constant_namespaces(node: Node<'_>) -> Vec<&str> {
    let mut names: Vec<_> = path(node)
        .filter(|space| space.is(Kind::Const))
        .map(Node::short_name)
        .collect();
    names.reverse();
    names
}

fn append_namespaces<'a>(namespaces: &mut Vec<&'a str>, identifier: Node<'a>) {
    if identifier.is_absolute_const() {
        namespaces.clear();
    }
    namespaces.extend(constant_namespaces(identifier));
    namespaces.push(identifier.short_name());
}

fn ancestor_namespaces(node: Node<'_>) -> Vec<&str> {
    let mut ancestors: Vec<_> = node
        .ancestors()
        .filter(|ancestor| ancestor.is_any(&[Kind::Class, Kind::Module]))
        .filter_map(|ancestor| ancestor.node(0))
        .collect();
    ancestors.reverse();
    let mut namespaces = Vec::new();
    for identifier in ancestors {
        append_namespaces(&mut namespaces, identifier);
    }
    namespaces
}

fn qualified_name(names: &[&str]) -> String {
    names.iter().flat_map(|name| ["::", name]).collect()
}

fn assigned_name(node: Node<'_>) -> String {
    if node.is_absolute_const() {
        let namespace = node.namespace().filter(|space| space.is(Kind::Const));
        return format!(
            "{}::{}",
            namespace.map_or("", Node::source),
            node.short_name()
        );
    }
    let mut names = ancestor_namespaces(node);
    names.extend(constant_namespaces(node));
    names.push(node.short_name());
    qualified_name(&names)
}

fn is_simple_assignment(node: Node<'_>) -> bool {
    path(node).all(|space| space.is_any(&[Kind::Cbase, Kind::Const, Kind::Self_]))
        && node
            .ancestors()
            .take_while(|ancestor| !ancestor.is_any(&[Kind::Module, Kind::Class]))
            .all(|ancestor| {
                ancestor.is_any(&[Kind::Begin, Kind::Casgn, Kind::Masgn, Kind::Mlhs])
                    || ancestor.is_literal()
                    || (ancestor.is(Kind::Send) && ancestor.is_method("freeze"))
            })
}

fn removed_constant(node: Node<'_>) -> Option<&str> {
    let is_own = node.receiver().is_none_or(|r| r.is(Kind::Self_));
    let name = node.node(2).filter(|_| is_own && node.child_count() == 3)?;
    match name.kind() {
        Kind::Sym => name.sym(0),
        Kind::Str => name.str_value(),
        _ => None,
    }
}

impl<'a> Cop<'a> for ConstantReassignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Casgn => {
                if is_simple_assignment(node) && !self.definitions.insert(assigned_name(node)) {
                    let mut names = constant_namespaces(node);
                    names.push(node.short_name());
                    let message = format!(
                        "Constant `{}` is already assigned in this namespace.",
                        names.join("::")
                    );
                    cx.offense(node, message);
                }
            }
            Kind::Send => {
                if let Some(name) = removed_constant(node) {
                    let mut names = ancestor_namespaces(node);
                    if !names.is_empty() {
                        names.push(name);
                        self.definitions.remove(&qualified_name(&names));
                    }
                }
            }
            _ => {
                let is_unconditional = node
                    .ancestors()
                    .all(|n| n.is_any(&[Kind::Begin, Kind::Module, Kind::Class]));
                if let Some(identifier) = node.node(0).filter(|_| is_unconditional) {
                    let mut names = ancestor_namespaces(node);
                    append_namespaces(&mut names, identifier);
                    self.definitions.insert(qualified_name(&names));
                }
            }
        }
    }
}
