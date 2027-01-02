use rustc_hash::FxHashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case, Kind::Rescue, Kind::CaseMatch, Kind::If],
    make: |_| Box::new(DuplicateBranch),
    ..CopDef::new("Lint/DuplicateBranch")
};

struct DuplicateBranch;

const MSG: &str = "Duplicate branch body detected.";
const BRANCHING: &[Kind] = &[Kind::If, Kind::Case, Kind::CaseMatch, Kind::Rescue];

fn is_literal_branch(cx: &Cx<'_>, branch: Node<'_>) -> bool {
    let ignores_constants = cx.config.truthy("IgnoreConstantBranches");
    branch.is_literal()
        && !branch.is(Kind::Xstr)
        && (branch.is_basic_literal()
            || branch.descendants().all(|node| {
                node.is_basic_literal()
                    || node.is(Kind::Pair)
                    || (node.is(Kind::Const) && ignores_constants)
            }))
}

fn is_considered(cx: &Cx<'_>, branch: Node<'_>, is_last_of_many: bool) -> bool {
    let is_duplicate_else = || {
        is_last_of_many
            && branch
                .parent()
                .is_some_and(|parent| parent.is_any(BRANCHING) && parent.has_else())
    };
    !((cx.config.truthy("IgnoreLiteralBranches") && is_literal_branch(cx, branch))
        || (cx.config.truthy("IgnoreConstantBranches") && branch.is(Kind::Const))
        || (cx.config.truthy("IgnoreDuplicateElseBranch") && is_duplicate_else()))
}

fn offense_range(branch: Node<'_>) -> Option<Range<'_>> {
    let parent = branch.parent()?;
    let is_else =
        parent.is_any(BRANCHING) && parent.else_branch().is_some_and(|other| other.same(branch));
    if !is_else {
        Some(parent.range())
    } else if parent.is_ternary() {
        Some(branch.range())
    } else {
        parent.loc_else()
    }
}

impl<'a> Cop<'a> for DuplicateBranch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_elsif() {
            return;
        }
        let branches: Vec<_> = node.branches().into_iter().flatten().collect();
        let mut previous = FxHashSet::default();
        for (index, &branch) in branches.iter().enumerate() {
            let is_last_of_many = branches.len() > 2 && index + 1 == branches.len();
            if !is_considered(cx, branch, is_last_of_many) || previous.insert(branch) {
                continue;
            }
            let Some(range) = offense_range(branch) else {
                cx.abort();
                return;
            };
            cx.offense(range, MSG);
        }
    }
}
