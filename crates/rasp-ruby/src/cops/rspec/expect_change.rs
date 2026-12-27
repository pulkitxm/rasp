use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_chainable;
use crate::kind::Kind;
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(ExpectChange),
    ..CopDef::new("RSpec/ExpectChange")
};

struct ExpectChange;

fn is_change(cx: &Cx<'_>, call: Node<'_>) -> bool {
    let is_negated = |name| cx.config.str("NegatedMatcher") == Some(name);
    call.is(Kind::Send)
        && call.receiver().is_none()
        && (call.is_method("change") || is_negated(call.method_name()))
}

fn check_arguments<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let [receiver, attribute] = node.arguments()[..] else {
        return None;
    };
    let name = attribute_name(attribute)?;
    let (matcher, object) = (node.method_name(), receiver.source());
    let replacement = format!("{matcher} {{ {object}.{name} }}");
    cx.add(node, format!("Prefer `{replacement}`."), |fix| {
        if is_chainable(receiver) && is_plain_method(&name) {
            fix.replace(node, replacement);
        }
    });
    Some(())
}

fn attribute_name(attribute: Node<'_>) -> Option<String> {
    match attribute.kind() {
        Kind::Sym => attribute.sym(0).map(str::to_owned),
        Kind::Str => Some(str_text(attribute).into_owned()),
        _ => None,
    }
}

fn is_plain_method(name: &str) -> bool {
    let stem = name.strip_suffix(['?', '!']).unwrap_or(name);
    !stem.is_empty()
        && !stem.starts_with(|c: char| c.is_ascii_digit())
        && stem.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn check_block<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let body = node
        .body()
        .filter(|body| body.is(Kind::Send) && !body.has_arguments())?;
    let receiver = body.receiver()?;
    let is_simple = receiver.is(Kind::Const)
        || (receiver.is(Kind::Send) && receiver.receiver().is_none() && !receiver.has_arguments());
    if !is_simple || !node.arguments().is_empty() || node.send_node()?.has_arguments() {
        return None;
    }
    let (matcher, object, name) = (node.method_name(), receiver.source(), body.method_name());
    let replacement = format!("{matcher}({object}, :{name})");
    cx.add(node, format!("Prefer `{replacement}`."), |fix| {
        if receiver.is(Kind::Const) || !cx.keeps_code() {
            fix.replace(node, replacement);
        }
    });
    Some(())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let call = node.send_node().unwrap_or(node);
    if !is_change(cx, call) {
        return None;
    }
    if node.is(Kind::Send) && cx.is_style("block") {
        check_arguments(node, cx)
    } else if node.is(Kind::Block) && cx.is_style("method_call") {
        check_block(node, cx)
    } else {
        None
    }
}

impl<'a> Cop<'a> for ExpectChange {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
