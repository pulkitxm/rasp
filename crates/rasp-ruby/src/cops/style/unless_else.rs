use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(UnlessElse),
    ..CopDef::new("Style/UnlessElse")
};

struct UnlessElse;

const MESSAGE: &str =
    "Do not use `unless` with `else`. Rewrite these with the positive case first.";

impl<'a> Cop<'a> for UnlessElse {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(keyword), Some(condition), Some(middle), Some(end)) = (
            node.loc_keyword().filter(|_| node.is_unless()),
            node.condition(),
            node.loc_else(),
            node.loc_end(),
        ) else {
            return;
        };
        cx.add(node, MESSAGE, |fix| {
            if cx.is_part_of_ignored_node(node) {
                return;
            }
            fix.replace(keyword, "if");
            let begin = node.loc_begin().unwrap_or_else(|| condition.range());
            fix.swap(
                begin.end().join(middle.begin()),
                middle.end().join(end.begin()),
            );
        });
        cx.ignore_node(node);
    }
}
