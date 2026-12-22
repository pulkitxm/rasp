use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gem_declaration::check_version;
use crate::cops::shared::gemspec_help::block_variable;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "add_dependency",
        "add_runtime_dependency",
        "add_development_dependency",
    ],
    make: |cx| {
        Box::new(DependencyVersion {
            allowed: cx.config.strings("AllowedGems"),
            variable: block_variable(cx),
        })
    },
    ..CopDef::new("Gemspec/DependencyVersion")
};

struct DependencyVersion<'a> {
    allowed: Vec<String>,
    variable: Option<&'a str>,
}

impl<'a> Cop<'a> for DependencyVersion<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_specification = self.variable.is_some()
            && node
                .receiver()
                .is_some_and(|r| r.is(Kind::Lvar) && r.sym(0) == self.variable);
        if !is_specification {
            return;
        }
        let Some(first) = node.first_argument() else {
            return cx.abort();
        };
        let name = first.str_value().filter(|_| first.is(Kind::Str));
        if !self
            .allowed
            .iter()
            .any(|allowed| Some(allowed.as_str()) == name)
        {
            check_version(cx, node, "Dependency");
        }
    }
}
