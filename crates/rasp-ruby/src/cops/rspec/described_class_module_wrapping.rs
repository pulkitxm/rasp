use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{Language, is_explicit_rspec};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module],
    make: |_| Box::new(DescribedClassModuleWrapping),
    ..CopDef::new("RSpec/DescribedClassModuleWrapping")
};

struct DescribedClassModuleWrapping;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    let has_groups = node.each_node().any(|inner| {
        language.is_example_group(inner) && inner.receiver().is_some_and(is_explicit_rspec)
    });
    if has_groups {
        cx.offense(
            node,
            "Avoid opening modules and defining specs within them.",
        );
    }
}

impl<'a> Cop<'a> for DescribedClassModuleWrapping {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
