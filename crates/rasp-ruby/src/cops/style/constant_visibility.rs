use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    make: |_| Box::<ConstantVisibility<'_>>::default(),
    ..CopDef::new("Style/ConstantVisibility")
};

#[derive(Default)]
struct ConstantVisibility<'a> {
    declared: FxHashMap<u32, Declared<'a>>,
}

fn is_in_class_or_module(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        Kind::Begin => is_in_class_or_module(parent),
        Kind::Class | Kind::Module => true,
        _ => false,
    })
}

#[derive(Default)]
struct Declared<'a> {
    names: FxHashSet<&'a str>,
    is_any: bool,
}

fn declared(parent: Node<'_>) -> Declared<'_> {
    let mut declared = Declared::default();
    for call in parent.child_nodes() {
        if !call.is(Kind::Send)
            || call.receiver().is_some()
            || !call.is_method_in(&["public_constant", "private_constant"])
        {
            continue;
        }
        let mut arguments = call.arguments();
        if let Some(splat) = arguments.first().filter(|arg| arg.is(Kind::Splat)) {
            match splat.node(0) {
                Some(array) if array.is(Kind::Array) => arguments = array.child_nodes().collect(),
                _ => declared.is_any = true,
            }
        }
        let names = arguments
            .iter()
            .filter_map(|argument| match argument.kind() {
                Kind::Sym => argument.child(0).sym(),
                Kind::Str => argument.child(0).str(),
                _ => None,
            });
        declared.names.extend(names);
    }
    declared
}

impl<'a> ConstantVisibility<'a> {
    fn declares(&mut self, node: Node<'a>) -> bool {
        node.parent().is_some_and(|parent| {
            let entry = self.declared.entry(parent.id());
            let declared = entry.or_insert_with(|| declared(parent));
            declared.is_any || declared.names.contains(node.short_name())
        })
    }
}

impl<'a> Cop<'a> for ConstantVisibility<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.short_name();
        if !is_in_class_or_module(node)
            || self.declares(node)
            || (cx.config.truthy("IgnoreModules")
                && node.expression().is_some_and(Node::is_class_constructor))
        {
            return;
        }
        cx.offense(
            node,
            format!(
                "Explicitly make `{name}` public or private using either `#public_constant` or `#private_constant`."
            ),
        );
    }
}
