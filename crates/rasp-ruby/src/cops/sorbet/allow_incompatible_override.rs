use super::rbs_comment::annotations_before;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Def,
        Kind::Defs,
        Kind::Send,
        Kind::Block,
        Kind::Numblock,
        Kind::Itblock,
    ],
    make: |_| Box::new(AllowIncompatibleOverride),
    ..CopDef::new("Sorbet/AllowIncompatibleOverride")
};

crate::patterns! {
    OVERRIDE = r"(send _ :override (hash <$(pair (sym :allow_incompatible) true) ...>))";
}

crate::regexes! {
    ANNOTATION = r"\A#\s*@override\(\s*(allow_incompatible\s*:\s*true)\s*\)\s*\z";
}

const MESSAGE: &str = "Usage of `allow_incompatible` suggests a violation of the Liskov \
                       Substitution Principle. Instead, strive to write interfaces which respect \
                       subtyping principles and remove `allow_incompatible`";

struct AllowIncompatibleOverride;

fn incompatible_option(node: Node<'_>) -> Option<Node<'_>> {
    OVERRIDE.captures(node)?[0].node()
}

fn has_signature(node: Node<'_>) -> bool {
    let is_signature = |node: Node<'_>| node.is(Kind::Send) && node.is_method("sig");
    node.each_node().any(is_signature)
}

fn option_after_signature(node: Node<'_>) -> Option<Node<'_>> {
    let option = incompatible_option(node)?;
    node.receiver()
        .filter(|receiver| has_signature(*receiver))?;
    Some(option)
}

fn option_in_signature(block: Node<'_>) -> Option<Node<'_>> {
    block.send_node().filter(|call| has_signature(*call))?;
    let mut receiver = block.body().filter(|body| body.is(Kind::Send))?.receiver();
    while let Some(call) = receiver {
        if let Some(option) = incompatible_option(call) {
            return Some(option);
        }
        receiver = call.receiver();
    }
    None
}

fn check_annotations<'a>(cx: &Cx<'a>, node: Node<'a>) {
    for comment in annotations_before(cx, node) {
        let option = ANNOTATION
            .captures(comment.text())
            .and_then(|found| found.get(1));
        if let Some(option) = option {
            let length = |text: &str| text.chars().count();
            let begin = comment.range.begin_pos() + length(&comment.text()[..option.start()]);
            cx.offense(cx.range(begin, begin + length(option.as_str())), MESSAGE);
        }
    }
}

impl<'a> Cop<'a> for AllowIncompatibleOverride {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let option = match node.kind() {
            Kind::Def | Kind::Defs => return check_annotations(cx, node),
            Kind::Send if node.is_method_in(&["attr_reader", "attr_writer", "attr_accessor"]) => {
                return check_annotations(cx, node);
            }
            Kind::Send => option_after_signature(node),
            _ => option_in_signature(node),
        };
        if let Some(option) = option {
            cx.offense(option, MESSAGE);
        }
    }
}
