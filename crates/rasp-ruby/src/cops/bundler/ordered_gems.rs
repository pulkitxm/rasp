use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gem_declaration::is_gem_declaration;
use crate::cops::shared::ordered_gem_node::check_order;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(OrderedGems),
    ..CopDef::new("Bundler/OrderedGems")
};

struct OrderedGems;

impl<'a> Cop<'a> for OrderedGems {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let declarations: Vec<_> = cx
            .root
            .into_iter()
            .flat_map(Node::each_node)
            .filter(|node| is_gem_declaration(*node))
            .collect();
        check_order(cx, &declarations, |previous, current| {
            format!(
                "Gems should be sorted in an alphabetical order within their section of the \
                 Gemfile. Gem `{previous}` should appear before `{current}`."
            )
        });
    }
}
