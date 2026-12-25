use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::directive::Directive;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::For, Kind::Block],
    autocorrect: true,
    incompatible: &[
        "Layout/BlockEndNewline",
        "Layout/RedundantLineBreak",
        "Style/ItBlockParameter",
        "Style/SymbolProc",
    ],
    make: |_| Box::new(CombinableLoops),
    ..CopDef::new("Style/CombinableLoops")
};

struct CombinableLoops;

fn send_arguments(block: Node<'_>) -> Vec<Node<'_>> {
    block.send_node().map_or_else(Vec::new, Node::arguments)
}

fn is_same_loop(node: Node<'_>, sibling: Node<'_>) -> bool {
    let has_bodies = node.body().is_some() && sibling.body().is_some();
    if node.is(Kind::For) {
        return has_bodies && sibling.is(Kind::For) && node.node(1) == sibling.node(1);
    }
    has_bodies
        && sibling.is_any_block()
        && sibling.method_name() == node.method_name()
        && sibling.receiver() == node.receiver()
        && send_arguments(sibling) == send_arguments(node)
}

fn loop_opening(node: Node<'_>) -> Option<Range<'_>> {
    if node.is(Kind::For) {
        node.loc_begin().or_else(|| node.node(1)?.expr())
    } else {
        let arguments = node.args_node().and_then(Node::expr);
        arguments.or_else(|| node.loc_begin())
    }
}

fn has_directive_after_opening(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let (Some(opening), Some(body)) = (loop_opening(node), node.body()) else {
        return false;
    };
    opening.line() != body.first_line()
        && cx
            .comment_at_line(opening.line())
            .is_some_and(|comment| Directive::new(comment).starts_with_marker())
}

fn has_rescue(node: Node<'_>) -> bool {
    node.body()
        .is_some_and(|body| body.is_any(&[Kind::Rescue, Kind::Ensure]))
}

fn is_combinable(cx: &Cx<'_>, node: Node<'_>, sibling: Node<'_>) -> bool {
    if node.is(Kind::For) {
        return node.node(0) == sibling.node(0) && !has_directive_after_opening(cx, node);
    }
    node.kind() == sibling.kind()
        && node.child(1) == sibling.child(1)
        && !has_directive_after_opening(cx, node)
        && !has_rescue(node)
        && !has_rescue(sibling)
}

fn is_combined<'a>(cx: &Cx<'a>, node: Node<'a>, sibling: Node<'a>) -> bool {
    cx.is_enabled_at(node.range())
        && is_same_loop(node, sibling)
        && is_combinable(cx, node, sibling)
}

fn first_combined_block<'a>(cx: &Cx<'a>, node: Node<'a>) -> Node<'a> {
    let mut first = node;
    while let Some(previous) = first
        .left_sibling()
        .node()
        .filter(|previous| is_combined(cx, first, *previous))
    {
        first = previous;
    }
    first
}

fn combine<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, sibling: Node<'a>) {
    let (Some(closing), Some(opening), Some(end)) =
        (sibling.loc_end(), loop_opening(node), node.loc_end())
    else {
        cx.abort();
        return;
    };
    let before = if closing.line() == node.first_line() {
        Space::LEFT.no_newlines()
    } else {
        Space::LEFT.all_whitespace()
    };
    fix.remove(with_surrounding_space(closing, before));
    fix.remove(with_surrounding_space(
        node.range().begin().join(opening),
        Space::RIGHT.all_whitespace(),
    ));
    let is_followed = node
        .right_sibling()
        .node()
        .is_some_and(|next| next.is_any_block() && is_combined(cx, next, node));
    if node.is(Kind::For) || is_followed {
        return;
    }
    let closing = if first_combined_block(cx, sibling).is_braces() {
        "}"
    } else {
        " end"
    };
    fix.remove(end);
    fix.insert_before(node.range().end(), closing);
}

fn is_each_loop(node: Node<'_>) -> bool {
    let name = node.method_name();
    node.is(Kind::For) || name.starts_with("each") || name.ends_with("_each")
}

impl<'a> Cop<'a> for CombinableLoops {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.parent().is_some_and(|parent| parent.is(Kind::Begin)) || !is_each_loop(node) {
            return;
        }
        let Some(sibling) = node.left_sibling().node() else {
            return;
        };
        if is_same_loop(node, sibling) {
            cx.add(node, "Combine this loop with the previous loop.", |fix| {
                if is_combinable(cx, node, sibling) {
                    combine(cx, fix, node, sibling);
                }
            });
        }
    }
}
