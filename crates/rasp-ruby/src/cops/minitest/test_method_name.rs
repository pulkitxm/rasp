use std::cell::OnceCell;

use rustc_hash::FxHashSet;

use super::exploration::{assertions, is_lifecycle_hook, is_test_class, methods};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::visibility_help::is_non_public;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(TestMethodName::default()),
    ..CopDef::new("Minitest/TestMethodName")
};

#[derive(Default)]
struct TestMethodName<'a> {
    used_names: OnceCell<FxHashSet<&'a str>>,
}

fn used_name(node: Node<'_>) -> Option<&str> {
    match node.kind() {
        Kind::Send | Kind::Csend => Some(node.method_name()),
        Kind::Sym => node.sym(0),
        Kind::Str => node.str_value(),
        _ => None,
    }
}

fn is_misnamed(method: Node<'_>) -> bool {
    !method.has_arguments()
        && !method.method_name().starts_with("test_")
        && !is_lifecycle_hook(method)
        && !is_non_public(method)
        && !assertions(method).is_empty()
}

fn is_word(name: &str) -> bool {
    name.chars()
        .all(|char| char.is_alphanumeric() || char == '_')
}

fn depends_on_name(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Super, Kind::Zsuper]) || node.is_command("__method__")
}

impl<'a> TestMethodName<'a> {
    fn is_used(&self, name: &str, root: Option<Node<'a>>) -> bool {
        let names = self.used_names.get_or_init(|| {
            let nodes = root.into_iter().flat_map(Node::each_node);
            nodes.filter_map(used_name).collect()
        });
        names.contains(name)
    }
}

impl<'a> Cop<'a> for TestMethodName<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_test_class(node) {
            return;
        }
        let methods = methods(node);
        let names: FxHashSet<_> = methods.iter().map(|method| method.method_name()).collect();
        for method in methods.into_iter().filter(|method| is_misnamed(*method)) {
            let Some(place) = method.loc_name() else {
                continue;
            };
            let name = method.method_name();
            let better = format!("test_{name}");
            let is_renamable = is_word(name)
                && !names.contains(better.as_str())
                && !self.is_used(name, cx.root)
                && !method.each_node().any(depends_on_name);
            let message = "Test method name should start with `test_` prefix.";
            cx.add(place, message, |fix| {
                if is_renamable {
                    fix.replace(place, &better);
                }
            });
        }
    }
}
