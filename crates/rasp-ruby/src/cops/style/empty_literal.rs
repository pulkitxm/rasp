use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::frozen_string_literal::{
    is_frozen_string_literals_disabled, is_frozen_string_literals_enabled,
};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new", "[]", "Array", "Hash"],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(EmptyLiteral),
    ..CopDef::new("Style/EmptyLiteral")
};

struct EmptyLiteral;

fn is_empty_array(node: Node<'_>) -> bool {
    node.is(Kind::Array) && node.child_count() == 0
}

fn is_plain_new(node: Node<'_>, class: &str) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.is_method("new")
        && node.receiver().is_some_and(|r| r.is_global_const(class))
}

fn is_array_with_argument(node: Node<'_>) -> bool {
    node.child_count() == 3
        && node.is_method("new")
        && node.receiver().is_some_and(|r| r.is_global_const("Array"))
        && node.first_argument().is_some_and(is_empty_array)
}

fn has_block(node: Node<'_>, class: &str) -> bool {
    node.parent()
        .and_then(Node::send_node)
        .is_some_and(|send| is_plain_new(send, class))
}

fn is_conversion(node: Node<'_>, class: &str) -> bool {
    match node.receiver() {
        Some(receiver) => {
            node.child_count() == 2 && node.is_method("[]") && receiver.is_global_const(class)
        }
        None => {
            node.child_count() == 3
                && node.is_method(class)
                && node.first_argument().is_some_and(is_empty_array)
        }
    }
}

fn is_offense(node: Node<'_>, class: &str) -> bool {
    let is_new = is_plain_new(node, class) || (class == "Array" && is_array_with_argument(node));
    (is_new && !has_block(node, class)) || is_conversion(node, class)
}

fn unparenthesized_call(node: Node<'_>) -> Option<Node<'_>> {
    node.parent().filter(|parent| {
        parent.is_any(&[Kind::Send, Kind::Super, Kind::Zsuper])
            && !(parent.is_operator_method() && parent.loc_dot().is_none())
            && parent.first_argument().is_some_and(|arg| arg.same(node))
            && !parent.is_parenthesized()
    })
}

fn starts_unparenthesized_argument(node: Node<'_>) -> bool {
    node.ancestors()
        .take_while(|around| around.begin_pos() == node.begin_pos())
        .any(|around| unparenthesized_call(around).is_some())
}

fn correct_hash<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let Some(call) = unparenthesized_call(node) else {
        if !cx.keeps_code() || !starts_unparenthesized_argument(node) {
            fix.replace(node, "{}");
        }
        return;
    };
    let arguments = call.arguments();
    let sources: Vec<_> = std::iter::once("{}")
        .chain(arguments.iter().skip(1).map(|arg| arg.source()))
        .collect();
    let end = arguments.last().map_or(node.end_pos(), |arg| arg.end_pos());
    fix.replace(
        cx.range(node.begin_pos() - 1, end),
        format!("({})", sources.join(", ")),
    );
}

fn is_frozen_strings(cx: &Cx<'_>) -> bool {
    is_frozen_string_literals_enabled(cx)
        || (cx.all.cop_enabled("Style/FrozenStringLiteralComment")
            && !is_frozen_string_literals_disabled(cx)
            && cx.all.string_literals_frozen_by_default().is_none())
}

impl<'a> Cop<'a> for EmptyLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let current = node.source();
        if is_offense(node, "Array") {
            let message = format!("Use array literal `[]` instead of `{current}`.");
            cx.add(node, message, |fix| fix.replace(node, "[]"));
        } else if is_offense(node, "Hash") {
            let message = format!("Use hash literal `{{}}` instead of `{current}`.");
            cx.add(node, message, |fix| correct_hash(cx, fix, node));
        } else if is_plain_new(node, "String") && !is_frozen_strings(cx) {
            let quotes = cx.all.for_enabled_cop("Style/StringLiterals");
            let literal = if quotes.str("EnforcedStyle") == Some("double_quotes") {
                "\"\""
            } else {
                "''"
            };
            let message = format!("Use string literal `{literal}` instead of `String.new`.");
            cx.add(node, message, |fix| {
                if !cx.keeps_code() {
                    fix.replace(node, literal);
                }
            });
        }
    }
}
