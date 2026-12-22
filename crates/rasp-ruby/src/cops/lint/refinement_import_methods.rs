use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["include", "prepend"],
    min_ruby: 31,
    autocorrect: true,
    make: |_| Box::new(RefinementImportMethods),
    ..CopDef::new("Lint/RefinementImportMethods")
};

struct RefinementImportMethods;

impl<'a> Cop<'a> for RefinementImportMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_in_refinement = node
            .parent()
            .is_some_and(|parent| parent.is(Kind::Block) && parent.is_method("refine"));
        let Some(selector) = node
            .loc_selector()
            .filter(|_| is_in_refinement && node.receiver().is_none())
        else {
            return;
        };
        let reason = if cx.ruby >= 32 {
            "it was removed in Ruby 3.2"
        } else {
            "it is deprecated in Ruby 3.1"
        };
        let message = format!(
            "Use `import_methods` instead of `{}` because {reason}.",
            node.method_name()
        );
        cx.add(selector, message, |fix| {
            fix.replace(selector, "import_methods");
        });
    }
}
