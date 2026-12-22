use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gemspec_help::block_variable;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Const],
    make: |_| Box::new(RubyVersionGlobalsUsage),
    ..CopDef::new("Gemspec/RubyVersionGlobalsUsage")
};

struct RubyVersionGlobalsUsage;

fn is_ruby_version(node: Node<'_>) -> bool {
    node.is_global_const("RUBY_VERSION")
        || (node.short_name() == "VERSION"
            && node
                .namespace()
                .is_some_and(|space| space.is_global_const("Ruby")))
}

impl<'a> Cop<'a> for RubyVersionGlobalsUsage {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_ruby_version(node) && block_variable(cx).is_some() {
            cx.offense(
                node,
                format!("Do not use `{}` in gemspec file.", node.source()),
            );
        }
    }
}
