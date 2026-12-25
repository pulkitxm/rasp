use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Return],
    autocorrect: true,
    make: |_| Box::new(TopLevelReturnWithArgument),
    ..CopDef::new("Lint/TopLevelReturnWithArgument")
};

struct TopLevelReturnWithArgument;

const VALUES: &[Kind] = &[
    Kind::Array,
    Kind::Const,
    Kind::Dstr,
    Kind::Dsym,
    Kind::False,
    Kind::Float,
    Kind::Hash,
    Kind::Int,
    Kind::Ivar,
    Kind::Lvar,
    Kind::Nil,
    Kind::Pair,
    Kind::Str,
    Kind::Sym,
    Kind::True,
];

impl<'a> Cop<'a> for TopLevelReturnWithArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_nested = |ancestor: Node<'_>| ancestor.is_any_block() || ancestor.is_any_def();
        if node.has_arguments() && !node.ancestors().any(is_nested) {
            cx.add(node, "Top level return with argument detected.", |fix| {
                if !cx.keeps_code() || node.descendants().all(|part| part.is_any(VALUES)) {
                    fix.replace(node, "return");
                }
            });
        }
    }
}
