use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case, Kind::If],
    autocorrect: true,
    make: |_| Box::new(MissingElse),
    ..CopDef::new("Style/MissingElse")
};

struct MissingElse;

fn is_ignored_conditional(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.is_modifier_form()
        || node.is_ternary()
        || cx.is_style("case")
        || (node.is_unless() && cx.all.cop_enabled("Style/UnlessElse"))
        || (cx.all.cop_enabled("Style/GuardClause")
            && [node.if_branch(), node.else_branch()]
                .into_iter()
                .flatten()
                .any(Node::is_guard_clause))
}

impl<'a> Cop<'a> for MissingElse {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_ignored = if node.is(Kind::If) {
            is_ignored_conditional(cx, node)
        } else {
            cx.is_style("if")
        };
        if is_ignored || node.has_else() {
            return;
        }
        let (clause, correction) = match cx.all.for_cop("Style/EmptyElse").str("EnforcedStyle") {
            Some("empty") => ("an `else`-clause with `nil` in it", "else; nil; "),
            Some("nil") => ("an empty `else`-clause", "else; "),
            _ => ("an `else`-clause", ""),
        };
        let message = format!("`{}` condition requires {clause}.", node.kind().name());
        cx.add(node, message, |fix| {
            let end = std::iter::once(node)
                .chain(node.ancestors())
                .find_map(Node::loc_end);
            if let Some(end) = end
                && !correction.is_empty()
            {
                fix.insert_before(end, correction);
            }
        });
    }
}
