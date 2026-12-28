use super::exploration::{
    LIFECYCLE_HOOKS, fills_its_lines, is_lifecycle_hook, is_test_case, is_test_class, methods,
};
use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::range_with_comments::range_with_comments;
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(LifecycleHooksOrder),
    ..CopDef::new("Minitest/LifecycleHooksOrder")
};

struct LifecycleHooksOrder;

fn position(method: Node<'_>) -> usize {
    let hooks = LIFECYCLE_HOOKS.iter();
    let position = hooks.clone().position(|hook| method.is_method(hook));
    position.unwrap_or(hooks.len())
}

fn has_annotation(method: Node<'_>) -> bool {
    let before = method.left_sibling().node();
    before.is_some_and(|before| before.is_any_block())
}

fn ends_before_heredoc(method: Node<'_>) -> bool {
    let last_line = method.last_line();
    method.source().contains("<<")
        && method.each_node().any(|node| {
            node.loc(LocKey::HeredocEnd)
                .is_some_and(|end| end.line() > last_line)
        })
}

fn is_whole(method: Node<'_>) -> bool {
    fills_its_lines(method.range()) && !ends_before_heredoc(method)
}

fn is_movable(method: Node<'_>, before: Node<'_>) -> bool {
    let is_only_methods_between = method
        .left_siblings()
        .rev()
        .filter_map(|sibling| sibling.node())
        .take_while(|sibling| !sibling.same(before))
        .all(|sibling| sibling.is(Kind::Def));
    is_only_methods_between && !has_annotation(before) && is_whole(method) && is_whole(before)
}

impl<'a> Cop<'a> for LifecycleHooksOrder {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_test_class(node) {
            return;
        }
        let mut ordered = methods(node);
        ordered.retain(|method| is_lifecycle_hook(*method) || is_test_case(*method));
        for pair in ordered.windows(2) {
            let (previous, method) = (pair[0], pair[1]);
            if position(method) >= position(previous) {
                continue;
            }
            let (current, before) = (method.method_name(), previous.method_name());
            let message = format!("`{current}` is supposed to appear before `{before}`.");
            cx.add(method, message, |fix| {
                let lines = |method| by_whole_lines(range_with_comments(cx, method), true);
                let (moved, place) = (lines(method), lines(previous));
                let has_directive = moved.join(place).source().contains("rubocop:");
                if is_movable(method, previous) && !has_directive {
                    fix.insert_before(place, moved.source());
                    fix.remove(moved);
                }
            });
        }
    }
}
