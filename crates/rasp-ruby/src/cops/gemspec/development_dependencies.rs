use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["add_development_dependency", "gem"],
    make: |cx| Box::new(DevelopmentDependencies(cx.config.strings("AllowedGems"))),
    ..CopDef::new("Gemspec/DevelopmentDependencies")
};

struct DevelopmentDependencies(Vec<String>);

impl<'a> Cop<'a> for DevelopmentDependencies {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let is_misplaced = match cx.style() {
            "gemspec" => node.is_method("gem") && arguments.len() == 1,
            _ => node.is_method("add_development_dependency") && arguments.len() <= 3,
        };
        let is_forbidden = |first: &Node<'_>| {
            let name = first.str_value();
            first.is(Kind::Str) && !self.0.iter().any(|allowed| Some(allowed.as_str()) == name)
        };
        if is_misplaced && arguments.first().is_some_and(is_forbidden) {
            cx.offense(
                node,
                format!("Specify development dependencies in {}.", cx.style()),
            );
        }
    }
}
