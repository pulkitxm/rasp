use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::method_complexity::{check_counted, cyclomatic_score, is_counted};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Def,
        Kind::Block,
    ],
    make: |cx| Box::new(CyclomaticComplexity(AllowedPatterns::new(cx))),
    ..CopDef::new("Metrics/CyclomaticComplexity")
};

struct CyclomaticComplexity(AllowedPatterns);

impl<'a> Cop<'a> for CyclomaticComplexity {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_counted(node, cx, &self.0, "Cyclomatic", |node, repeated| {
            if is_counted(node) {
                cyclomatic_score(node, repeated)
            } else {
                0
            }
        });
    }
}
