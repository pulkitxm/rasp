use crate::ast::{LocKey, Node};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::add_parentheses;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["[]"],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(HashConversion),
    ..CopDef::new("Style/HashConversion")
};

struct HashConversion;

const MSG_TO_H: &str = "Prefer `ary.to_h` to `Hash[ary]`.";
const MSG_LITERAL_MULTI_ARG: &str = "Prefer literal hash to `Hash[arg1, arg2, ...]`.";
const MSG_LITERAL_HASH_ARG: &str = "Prefer literal hash to `Hash[key: value, ...]`.";
const MSG_SPLAT: &str = "Prefer `array_of_pairs.to_h` to `Hash[*array]`.";

fn is_operator_syntax(call: Node<'_>) -> bool {
    call.is_setter_method() || (call.is_operator_method() && call.loc(LocKey::Dot).is_none())
}

fn add_parentheses_to_parent_call<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    let mut node = node;
    while let Some(parent) = node.parent() {
        if parent.begin_pos() != node.begin_pos() {
            let takes_parentheses = parent.is_call() || parent.is_any(&[Kind::Super, Kind::Yield]);
            if takes_parentheses && !parent.is_parenthesized() && !is_operator_syntax(parent) {
                add_parentheses(parent, fix);
            }
            return;
        }
        node = parent;
    }
}

fn needs_parentheses(node: Node<'_>) -> bool {
    if node.is_call() {
        !node.is_method("[]") && node.has_arguments() && !node.is_parenthesized()
    } else {
        node.kind().is_operator_keyword()
    }
}

fn check_zip<'a>(cx: &Cx<'a>, node: Node<'a>, zip: Node<'a>) {
    cx.add(node, MSG_TO_H, |fix| match zip.loc_end() {
        Some(end) if zip.is_parenthesized() => fix.insert_before(end, "[]"),
        _ => fix.insert_after(zip, "([])"),
    });
}

fn check_argument<'a>(cx: &Cx<'a>, node: Node<'a>, argument: Node<'a>) {
    let source = argument.source();
    if argument.is(Kind::Hash) {
        cx.add(node, MSG_LITERAL_HASH_ARG, |fix| {
            if argument.is_braces() {
                fix.replace(node, source);
            } else {
                fix.replace(node, format!("{{{source}}}"));
            }
            add_parentheses_to_parent_call(fix, node);
        });
    } else if argument.is_any(&[Kind::Splat, Kind::ForwardedRestarg]) {
        if !cx
            .config
            .get("AllowSplatArgument")
            .is_none_or(Value::truthy)
        {
            cx.offense(node, MSG_SPLAT);
        }
    } else if argument.is(Kind::Send) && argument.is_method("zip") && !argument.has_arguments() {
        check_zip(cx, node, argument);
    } else {
        cx.add(node, MSG_TO_H, |fix| {
            if needs_parentheses(argument) {
                fix.replace(node, format!("({source}).to_h"));
            } else {
                fix.replace(node, format!("{source}.to_h"));
            }
        });
    }
}

fn check_arguments<'a>(cx: &Cx<'a>, node: Node<'a>, arguments: &[Node<'a>]) {
    if arguments.iter().any(|argument| argument.is(Kind::Splat)) {
        return;
    }
    if !arguments.len().is_multiple_of(2) {
        cx.offense(node, MSG_LITERAL_MULTI_ARG);
        return;
    }
    cx.add(node, MSG_LITERAL_MULTI_ARG, |fix| {
        let pairs: Vec<_> = arguments
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[key, value]| format!("{} => {}", key.source(), value.source()))
            .collect();
        fix.replace(node, format!("{{{}}}", pairs.join(", ")));
        add_parentheses_to_parent_call(fix, node);
    });
}

impl<'a> Cop<'a> for HashConversion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_hash = node
            .receiver()
            .is_some_and(|receiver| receiver.is_global_const("Hash"));
        if !is_hash || cx.is_part_of_ignored_node(node) {
            return;
        }
        match *node.arguments() {
            [argument] => check_argument(cx, node, argument),
            ref arguments => check_arguments(cx, node, arguments),
        }
        cx.ignore_node(node);
    }
}
