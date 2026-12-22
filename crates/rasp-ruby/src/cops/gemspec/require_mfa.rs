use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gemspec_help::specification_variable;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(RequireMfa),
    ..CopDef::new("Gemspec/RequireMFA")
};

const MESSAGE: &str = "`metadata['rubygems_mfa_required']` must be set to `'true'`.";

struct RequireMfa;

fn is_mfa_key(key: Node<'_>) -> bool {
    let name = "rubygems_mfa_required";
    match key.kind() {
        Kind::Str => key.str_value() == Some(name),
        Kind::Sym => key.sym(0) == Some(name),
        _ => false,
    }
}

fn metadata_key(node: Node<'_>) -> Option<Node<'_>> {
    let is_indexed = node.is(Kind::Send)
        && node.child_count() == 4
        && node.is_method("[]=")
        && node.receiver().is_some_and(|attribute| {
            attribute.is(Kind::Send)
                && attribute.child_count() == 2
                && attribute.is_method("metadata")
        });
    node.node(2).filter(|_| is_indexed)
}

fn is_metadata_setter(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.child_count() == 3 && node.is_method("metadata=")
}

fn metadata(node: Node<'_>) -> Option<Node<'_>> {
    if is_metadata_setter(node) {
        node.node(2)
    } else if metadata_key(node).is_some_and(is_mfa_key) {
        node.node(3)
    } else {
        None
    }
}

fn mfa_value(metadata: Node<'_>) -> Option<Node<'_>> {
    if metadata.is(Kind::Str) {
        return Some(metadata);
    }
    metadata
        .each_node()
        .find(|pair| pair.is(Kind::Pair) && pair.key().is_some_and(is_mfa_key))
        .and_then(Node::value)
}

fn insert<'a>(
    fix: &mut Corrector<'a>,
    block: Node<'a>,
    variable: &str,
    metadata: Option<Node<'a>>,
) {
    let Some(metadata) = metadata else {
        let directive = format!("{variable}.metadata['rubygems_mfa_required'] = 'true'");
        let last = block.each_node().filter(|node| {
            is_metadata_setter(*node)
                || metadata_key(*node).is_some_and(|key| key.is_any(&[Kind::Str, Kind::Sym]))
        });
        if let Some(last) = last.last() {
            fix.insert_after(last, format!("\n{directive}"));
        } else if let Some(end) = block.loc_end() {
            fix.insert_before(end, format!("{directive}\n"));
        }
        return;
    };
    if !metadata.is(Kind::Hash) {
        return;
    }
    let entry = "'rubygems_mfa_required' => 'true'";
    if let Some(last) = metadata.pairs().last() {
        fix.insert_after(*last, format!(",\n{entry}"));
    } else if let Some(end) = metadata.loc_end() {
        fix.insert_before(end, entry);
    }
}

impl<'a> Cop<'a> for RequireMfa {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for variable in node.each_node().filter_map(specification_variable) {
            let metadata = node.each_node().find_map(metadata);
            match metadata.and_then(mfa_value) {
                Some(value) if value.is(Kind::Str) && value.str_value() == Some("true") => {}
                Some(value) => {
                    cx.add(value, MESSAGE, |fix| fix.replace(value, "'true'"));
                }
                None => {
                    cx.add(node, MESSAGE, |fix| insert(fix, node, variable, metadata));
                }
            }
        }
    }
}
