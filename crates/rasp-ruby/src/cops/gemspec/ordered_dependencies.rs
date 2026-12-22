use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::ordered_gem_node::check_order;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(OrderedDependencies),
    ..CopDef::new("Gemspec/OrderedDependencies")
};

struct OrderedDependencies;

fn is_dependency(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_method_in(&[
            "add_dependency",
            "add_runtime_dependency",
            "add_development_dependency",
        ])
        && node.receiver().is_some_and(|r| r.is(Kind::Lvar))
        && node.first_argument().is_some_and(|a| a.is(Kind::Str))
}

impl<'a> Cop<'a> for OrderedDependencies {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let declarations: Vec<_> = cx
            .root
            .into_iter()
            .flat_map(Node::each_node)
            .filter(|node| is_dependency(*node))
            .collect();
        check_order(cx, &declarations, |previous, current| {
            format!(
                "Dependencies should be sorted in an alphabetical order within their section \
                 of the gemspec. Dependency `{previous}` should appear before `{current}`."
            )
        });
    }
}
