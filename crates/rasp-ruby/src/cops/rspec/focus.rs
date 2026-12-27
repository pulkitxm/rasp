use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{
    FOCUSED_EXAMPLE_GROUPS, FOCUSED_EXAMPLES, Language, PENDING_EXAMPLES, REGULAR_EXAMPLE_GROUPS,
    REGULAR_EXAMPLES, Roles, SHARED_GROUPS, SKIPPED_EXAMPLE_GROUPS, SKIPPED_EXAMPLES,
};
use crate::cops::rspec::metadata::remove_with_preceding_comma;
use crate::cops::rspec::scope::is_inside_def;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |_| Box::new(Focus),
    ..CopDef::new("RSpec/Focus")
};

struct Focus;

const FOCUSABLE: Roles = REGULAR_EXAMPLE_GROUPS
    .or(SKIPPED_EXAMPLE_GROUPS)
    .or(REGULAR_EXAMPLES)
    .or(SKIPPED_EXAMPLES)
    .or(PENDING_EXAMPLES)
    .or(SHARED_GROUPS);

fn is_focus(node: Node<'_>) -> bool {
    node.is(Kind::Sym) && node.sym(0) == Some("focus")
}

fn is_focus_pair(pair: Node<'_>) -> bool {
    pair.is(Kind::Pair)
        && pair.key().is_some_and(is_focus)
        && pair.value().is_some_and(|value| value.is(Kind::True))
}

fn focus_of(call: Node<'_>) -> Option<Node<'_>> {
    let arguments = call.arguments();
    let symbol = arguments
        .iter()
        .copied()
        .find(|argument| is_focus(*argument));
    symbol.or_else(|| {
        arguments
            .last()
            .filter(|last| last.is(Kind::Hash))?
            .child_nodes()
            .find(|pair| is_focus_pair(*pair))
    })
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    let is_focused = language.is_rspec_call(node, FOCUSED_EXAMPLE_GROUPS.or(FOCUSED_EXAMPLES));
    if (!is_focused && !language.is_rspec_call(node, FOCUSABLE))
        || node.is_chained()
        || is_inside_def(node)
    {
        return None;
    }
    let message = "Focused spec found.";
    if !is_focused {
        let focus = focus_of(node)?;
        cx.add(focus, message, |fix| {
            remove_with_preceding_comma(fix, focus)
        });
        return None;
    }
    let selector = node.loc_selector()?;
    let method = node.method_name();
    let unfocused = method.strip_prefix('f').unwrap_or(method);
    cx.add(node, message, |fix| {
        if language.has(unfocused, REGULAR_EXAMPLES.or(REGULAR_EXAMPLE_GROUPS)) {
            fix.replace(selector, unfocused);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for Focus {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
