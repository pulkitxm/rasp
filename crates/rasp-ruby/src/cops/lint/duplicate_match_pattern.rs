use rustc_hash::FxHashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::inspect;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::CaseMatch],
    min_ruby: 27,
    make: |_| Box::new(DuplicateMatchPattern),
    ..CopDef::new("Lint/DuplicateMatchPattern")
};

struct DuplicateMatchPattern;

fn identity(branch: Node<'_>, pattern: Node<'_>) -> String {
    let source = if pattern.is_any(&[Kind::HashPattern, Kind::MatchAlt]) {
        let mut parts: Vec<_> = pattern.child_nodes().map(Node::source).collect();
        parts.sort_unstable();
        let parts: Vec<_> = parts.into_iter().map(inspect).collect();
        format!("[{}]", parts.join(", "))
    } else {
        pattern.source().to_owned()
    };
    source + branch.node(1).map_or("", Node::source)
}

impl<'a> Cop<'a> for DuplicateMatchPattern {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let mut previous = FxHashSet::default();
        for branch in node.in_pattern_branches() {
            if let Some(pattern) = branch.node(0)
                && !previous.insert(identity(branch, pattern))
            {
                cx.offense(pattern, "Duplicate `in` pattern detected.");
            }
        }
    }
}
