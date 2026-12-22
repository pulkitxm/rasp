use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::MatchCurrentLine],
    autocorrect: true,
    make: |_| Box::new(RegexpAsCondition),
    ..CopDef::new("Lint/RegexpAsCondition")
};

struct RegexpAsCondition;

const MSG: &str = "Do not use regexp literal as a condition. \
                   The regexp literal matches `$_` implicitly.";

impl<'a> Cop<'a> for RegexpAsCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node
            .ancestors()
            .any(|ancestor| ancestor.kind().is_conditional())
            || cx.is_part_of_ignored_node(node)
        {
            return;
        }
        let source = node.source();
        cx.add(node, MSG, |fix| {
            let negation = node
                .parent()
                .filter(|parent| parent.is(Kind::Send) && parent.is_method("!"));
            match negation {
                Some(negation) => fix.replace(negation, format!("!({source} =~ $_)")),
                None => fix.replace(node, format!("{source} =~ $_")),
            }
        });
        cx.ignore_node(node);
    }
}
