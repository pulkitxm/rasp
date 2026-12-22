use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module],
    autocorrect: true,
    make: |_| Box::new(ModuleFunction),
    ..CopDef::new("Style/ModuleFunction")
};

struct ModuleFunction;

fn is_command(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Send) && node.is_command(name)
}

fn is_module_function(node: Node<'_>) -> bool {
    is_command(node, "module_function") && node.child_count() == 2
}

fn is_extend_self(node: Node<'_>) -> bool {
    is_command(node, "extend")
        && node.child_count() == 3
        && node
            .node(2)
            .is_some_and(|argument| argument.is(Kind::Self_))
}

impl<'a> Cop<'a> for ModuleFunction {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node.body() else {
            return;
        };
        let nodes: Vec<_> = if body.is(Kind::Begin) {
            body.child_nodes().collect()
        } else {
            vec![body]
        };
        let (is_wrong, message): (fn(Node<'_>) -> bool, _) = match cx.style() {
            "module_function" => (
                is_extend_self,
                "Use `module_function` instead of `extend self`.",
            ),
            "extend_self" => (
                is_module_function,
                "Use `extend self` instead of `module_function`.",
            ),
            _ => (
                |node| is_extend_self(node) || is_module_function(node),
                "Do not use `module_function` or `extend self`.",
            ),
        };
        if cx.is_style("module_function") && nodes.iter().any(|&node| is_command(node, "private")) {
            return;
        }
        for wrong in nodes.into_iter().filter(|&node| is_wrong(node)) {
            cx.add(wrong, message, |fix| match cx.style() {
                "module_function" => fix.replace(wrong, "module_function"),
                "extend_self" => fix.replace(wrong, "extend self"),
                _ => {}
            });
        }
    }
}
