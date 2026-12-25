use std::path::Path;

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::{by_whole_lines, for_statement_removal};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["require_relative"],
    autocorrect: true,
    make: |_| Box::new(RequireRelativeSelfPath),
    ..CopDef::new("Lint/RequireRelativeSelfPath")
};

struct RequireRelativeSelfPath;

fn string_value(node: Node<'_>) -> Option<String> {
    match node.kind() {
        Kind::Str => node.str_value().map(str::to_owned),
        Kind::Dstr => Some(
            node.child_nodes()
                .map(|part| string_value(part).unwrap_or_else(|| part.source().to_owned()))
                .collect(),
        ),
        _ => None,
    }
}

fn is_same_file(path: &str, feature: &str) -> bool {
    let path = Path::new(path);
    path.extension().is_some_and(|extension| extension == "rb")
        && (path.file_stem().is_some_and(|name| name == feature)
            || path.file_name().is_some_and(|name| name == feature))
}

fn is_body(parent: Node<'_>, node: Node<'_>) -> bool {
    let has_body = parent.is_any_block()
        || parent.is_any_def()
        || parent.is_any(&[
            Kind::Class,
            Kind::Module,
            Kind::Sclass,
            Kind::When,
            Kind::InPattern,
            Kind::Resbody,
            Kind::While,
            Kind::Until,
            Kind::For,
        ]);
    has_body
        && parent.body().is_some_and(|body| body.same(node))
        && !(parent.is_any_def() && parent.is_endless())
        && !(parent.is(Kind::Resbody) && !parent.range().begins_its_line())
}

fn is_statement(parent: Node<'_>, node: Node<'_>) -> bool {
    match parent.kind() {
        Kind::Begin => parent.loc(LocKey::Begin).is_none(),
        Kind::Kwbegin | Kind::Rescue | Kind::Ensure => true,
        Kind::If => !parent.is_ternary() && !parent.condition().is_some_and(|c| c.same(node)),
        Kind::Case | Kind::CaseMatch => {
            parent.else_branch().is_some_and(|branch| branch.same(node))
        }
        _ => is_body(parent, node),
    }
}

fn removal_range<'a>(node: Node<'a>) -> Option<Range<'a>> {
    let range = for_statement_removal(node);
    let Some(parent) = node.parent() else {
        return Some(range);
    };
    let is_plain = parent.is_any(&[Kind::Begin, Kind::Kwbegin]) && !node.is_value_used();
    let is_whole_line = || range == by_whole_lines(node, true) && is_statement(parent, node);
    (is_plain || is_whole_line()).then_some(range)
}

impl<'a> Cop<'a> for RequireRelativeSelfPath {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(feature) = node.first_argument().and_then(string_value) else {
            return;
        };
        if is_same_file(cx.path(), &feature) {
            cx.add(
                node,
                "Remove the `require_relative` that requires itself.",
                |fix| {
                    if let Some(range) = removal_range(node) {
                        fix.remove(range);
                    }
                },
            );
        }
    }
}
