use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::CaseMatch],
    min_ruby: 27,
    make: |_| Box::new(UnreachablePatternBranch),
    ..CopDef::new("Lint/UnreachablePatternBranch")
};

struct UnreachablePatternBranch;

fn is_catch_all(pattern: Node<'_>) -> bool {
    match pattern.kind() {
        Kind::MatchVar => true,
        Kind::MatchAs | Kind::Begin => pattern.node(0).is_some_and(is_catch_all),
        Kind::MatchAlt => pattern.child_nodes().any(is_catch_all),
        _ => false,
    }
}

impl<'a> Cop<'a> for UnreachablePatternBranch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let branches = node.in_pattern_branches();
        let Some(catch_all) = branches.iter().position(|branch| {
            branch.node(0).is_some_and(is_catch_all) && branch.child(1).is_none()
        }) else {
            return;
        };
        for branch in &branches[catch_all + 1..] {
            cx.offense(*branch, "Unreachable `in` pattern branch detected.");
        }
        if let Some(keyword) = node.loc_else() {
            cx.offense(keyword, "Unreachable `else` branch detected.");
        }
    }
}
