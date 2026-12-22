use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::method_complexity::{
    RepeatedCsend, check_counted, cyclomatic_score, is_counted,
};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Def,
        Kind::Block,
    ],
    make: |cx| Box::new(PerceivedComplexity(AllowedPatterns::new(cx))),
    ..CopDef::new("Metrics/PerceivedComplexity")
};

struct PerceivedComplexity(AllowedPatterns);

fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

fn rounded_fifths(fifths: u32) -> u32 {
    (fifths + 2) / 5
}

fn is_simple_in_pattern(branch: Node<'_>) -> bool {
    branch.child(1).is_none()
        && branch
            .node(0)
            .is_some_and(|pattern| pattern.is_literal() || pattern.is(Kind::Const))
}

fn score<'a>(node: Node<'a>, repeated: &mut RepeatedCsend<'a>) -> u32 {
    match node.kind() {
        Kind::Case => {
            let branches =
                count(node.when_branches().len()) + u32::from(node.else_branch().is_some());
            if node.condition().is_none() {
                branches
            } else {
                rounded_fifths(branches + 4)
            }
        }
        Kind::CaseMatch => {
            let branches: u32 = node
                .in_pattern_branches()
                .into_iter()
                .map(|branch| if is_simple_in_pattern(branch) { 1 } else { 5 })
                .sum();
            rounded_fifths(branches + u32::from(node.else_branch().is_some()))
        }
        Kind::If if node.has_else() && !node.is_elsif() => 2,
        Kind::When | Kind::InPattern => 0,
        _ if is_counted(node) => cyclomatic_score(node, repeated),
        _ => 0,
    }
}

impl<'a> Cop<'a> for PerceivedComplexity {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_counted(node, cx, &self.0, "Perceived", score);
    }
}
