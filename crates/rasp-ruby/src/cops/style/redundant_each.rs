use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["each", "each_with_index", "each_with_object"],
    autocorrect: true,
    make: |_| Box::new(RedundantEach),
    ..CopDef::new("Style/RedundantEach")
};

struct RedundantEach;

fn has_block_pass(node: Node<'_>) -> bool {
    node.last_argument()
        .is_some_and(|argument| argument.is(Kind::BlockPass))
}

fn redundant_with<'a>(node: Node<'a>) -> Option<Node<'a>> {
    if has_block_pass(node) {
        return None;
    }
    let is_each = node.is_method("each");
    if is_each && !node.parent().is_some_and(Node::is_any_block) {
        let ancestor = node.ancestors().find(|ancestor| {
            ancestor.is_call()
                && ancestor.receiver() == Some(node)
                && ancestor.is_method_in(&[
                    "each",
                    "each_with_index",
                    "each_with_object",
                    "reverse_each",
                ])
        });
        if ancestor.is_some() {
            return ancestor;
        }
    }
    node.receiver().filter(|previous| {
        previous.is_call()
            && !has_block_pass(*previous)
            && (previous.is_method("reverse_each")
                || (!is_each && previous.method_name().starts_with("each_")))
    })
}

fn each_range<'a>(node: Node<'a>) -> Option<Range<'a>> {
    let selector = node.selector()?;
    let next_dot = node
        .parent()
        .filter(|parent| {
            parent.is_call()
                && parent
                    .receiver()
                    .is_some_and(|receiver| receiver.same(node))
        })
        .and_then(Node::loc_dot);
    match next_dot {
        Some(dot) => Some(selector.join(dot)),
        None => Some(node.loc_dot()?.join(selector)),
    }
}

fn is_removable(cx: &Cx<'_>, range: Range<'_>) -> bool {
    let tokens = cx.tokens_within(cx.range(range.begin_pos(), range.end_pos()));
    match tokens {
        [_] | [_, _] => true,
        [_, open, close, _] => open.is("tLPAREN2") && close.is("tRPAREN"),
        _ => false,
    }
}

fn remove_each<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, range: Range<'a>, redundant: Node<'a>) {
    if !is_removable(cx, range) {
        return;
    }
    let end = redundant.end_pos();
    if end >= range.begin_pos() {
        fix.remove(range);
    } else if cx
        .range(end, range.begin_pos())
        .source()
        .strip_ws()
        .is_empty()
    {
        fix.remove(range.with_begin(end));
    } else {
        return;
    }
    let replacement = match redundant.method_name() {
        "each_with_index" => "each.with_index",
        "each_with_object" => "each.with_object",
        _ => return,
    };
    if let Some(selector) = redundant.loc_selector() {
        fix.replace(selector, replacement);
    }
}

impl<'a> Cop<'a> for RedundantEach {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(redundant) = redundant_with(node) else {
            return;
        };
        let replacement = match node.method_name() {
            "each_with_index" => "with_index",
            "each_with_object" => "with_object",
            _ => {
                if let Some(range) = each_range(node) {
                    cx.add(range, "Remove redundant `each`.", |fix| {
                        remove_each(cx, fix, range, redundant);
                    });
                }
                return;
            }
        };
        if let Some(selector) = node.loc_selector() {
            let message = format!("Use `{replacement}` to remove redundant `each`.");
            cx.add(selector, message, |fix| fix.replace(selector, replacement));
        }
    }
}
