use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["add_runtime_dependency"],
    autocorrect: true,
    make: |_| Box::new(AddRuntimeDependency),
    ..CopDef::new("Gemspec/AddRuntimeDependency")
};

struct AddRuntimeDependency;

impl<'a> Cop<'a> for AddRuntimeDependency {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_some()
            && node.has_arguments()
            && let Some(selector) = node.loc_selector()
        {
            cx.add(
                selector,
                "Use `add_dependency` instead of `add_runtime_dependency`.",
                |fix| fix.replace(selector, "add_dependency"),
            );
        }
    }
}
