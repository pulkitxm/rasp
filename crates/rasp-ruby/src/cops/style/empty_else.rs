use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case, Kind::If],
    autocorrect: true,
    make: |_| Box::new(EmptyElse),
    ..CopDef::new("Style/EmptyElse")
};

struct EmptyElse;

const MSG: &str = "Redundant `else`-clause.";

fn has_comment_in_else<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let mut node = node;
    while let Some(parent) = node.parent().filter(|_| node.is_elsif()) {
        node = parent;
    }
    node.loc_else()
        .is_some_and(|keyword| cx.contains_comment(keyword.join(node.range().end())))
}

fn base_node(node: Node<'_>) -> Node<'_> {
    if !node.is_elsif() {
        return node;
    }
    node.ancestors()
        .find(|n| n.is_any(&[Kind::If, Kind::Case, Kind::When]) && n.loc_end().is_some())
        .unwrap_or(node)
}

fn is_autocorrect_forbidden(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let missing = cx.all.for_cop("Style/MissingElse");
    missing.truthy("Enabled")
        && missing
            .str("EnforcedStyle")
            .is_some_and(|style| style == "both" || style == node.kind().name())
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    if is_autocorrect_forbidden(cx, node) || has_comment_in_else(cx, node) {
        return;
    }
    let (Some(keyword), Some(end)) = (node.loc_else(), base_node(node).loc_end()) else {
        cx.abort();
        return;
    };
    fix.remove(keyword.with_end(end.begin_pos()));
}

impl<'a> Cop<'a> for EmptyElse {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::If) && (node.is_modifier_form() || node.is_ternary()) {
            return;
        }
        let Some(keyword) = node.loc_else() else {
            return;
        };
        let is_offense = match node.else_branch() {
            None => ["empty", "both"].contains(&cx.style()),
            Some(branch) => branch.is(Kind::Nil) && ["nil", "both"].contains(&cx.style()),
        };
        if is_offense && !(cx.config.truthy("AllowComments") && has_comment_in_else(cx, node)) {
            cx.add(keyword, MSG, |fix| correct(cx, fix, node));
        }
    }
}
