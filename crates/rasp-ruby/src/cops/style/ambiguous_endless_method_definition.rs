use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::endless_method::{
    ambiguous_operation, correct_to_multiline, is_ambiguous_enclosing_operation,
};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    min_ruby: 30,
    autocorrect: true,
    make: |_| Box::new(AmbiguousEndlessMethodDefinition),
    ..CopDef::new("Style/AmbiguousEndlessMethodDefinition")
};

struct AmbiguousEndlessMethodDefinition;

impl<'a> Cop<'a> for AmbiguousEndlessMethodDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_endless() {
            return;
        }
        let operation =
            ambiguous_operation(node).filter(|op| is_ambiguous_enclosing_operation(*op));
        let Some(operation) = operation else {
            return;
        };
        if node
            .body()
            .is_some_and(|body| body.each_node().any(Node::is_heredoc))
        {
            return;
        }
        let keyword = if operation.kind().is_operator_keyword() {
            operation.operator_text()
        } else {
            operation.keyword()
        };
        cx.add(
            operation,
            format!("Avoid using `{keyword}` statements with endless methods."),
            |fix| correct_to_multiline(cx, fix, node),
        );
    }
}
