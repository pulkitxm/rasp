use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def],
    autocorrect: true,
    make: |_| Box::new(DisjunctiveAssignmentInConstructor),
    ..CopDef::new("Lint/DisjunctiveAssignmentInConstructor")
};

struct DisjunctiveAssignmentInConstructor;

impl<'a> Cop<'a> for DisjunctiveAssignmentInConstructor {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node.body().filter(|_| node.is_method("initialize")) else {
            return;
        };
        let lines = if body.is(Kind::Begin) {
            body.child_nodes().collect()
        } else {
            vec![body]
        };
        for line in lines.iter().take_while(|line| line.is(Kind::OrAsgn)) {
            if let Some(operator) = line
                .loc_operator()
                .filter(|_| line.lhs().is_some_and(|lhs| lhs.is(Kind::Ivasgn)))
            {
                cx.add(
                    operator,
                    "Unnecessary disjunctive assignment. Use plain assignment.",
                    |fix| fix.replace(operator, "="),
                );
            }
        }
    }
}
