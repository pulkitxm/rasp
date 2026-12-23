use crate::ast::Node;
use crate::config::inspect_sym;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["receive_message_chain", "stub_chain"],
    autocorrect: true,
    make: |_| Box::new(SingleArgumentMessageChain),
    ..CopDef::new("RSpec/SingleArgumentMessageChain")
};

struct SingleArgumentMessageChain;

fn has_dot(node: Node<'_>) -> bool {
    if node.is_any(&[Kind::Irange, Kind::Erange]) {
        return node.child_nodes().any(has_dot);
    }
    node.source().contains('.')
}

fn is_single_message(argument: Node<'_>) -> bool {
    match argument.kind() {
        Kind::Hash => {
            argument.child_count() == 1 && argument.node(0).is_some_and(|pair| pair.is(Kind::Pair))
        }
        Kind::Array => argument.child_nodes().count() == 1,
        _ => argument.is_literal() && !has_dot(argument),
    }
}

fn replacement(argument: Node<'_>) -> Option<(String, String)> {
    let element = argument.node(0);
    match argument.kind() {
        Kind::Hash => {
            let pair = element?;
            let (key, value) = (pair.key()?, pair.value()?);
            let key = if key.is(Kind::Sym) {
                inspect_sym(key.sym(0)?)
            } else {
                key.source().to_owned()
            };
            Some((key, format!(".and_return({})", value.source())))
        }
        Kind::Array => Some((element?.source().to_owned(), String::new())),
        _ => Some((argument.source().to_owned(), String::new())),
    }
}

fn is_method_name(name: Node<'_>) -> bool {
    match name.kind() {
        Kind::Sym => !name.sym(0).unwrap_or_default().contains('.'),
        Kind::Str => !has_dot(name),
        _ => false,
    }
}

fn is_equivalent(argument: Node<'_>) -> bool {
    if argument.is(Kind::Hash) {
        let key = argument.node(0).and_then(Node::key);
        return key.is_some_and(is_method_name);
    }
    is_method_name(argument)
}

fn has_block(chain: Node<'_>) -> bool {
    let is_inside = |call: Node<'_>| call.end_pos() >= chain.end_pos();
    chain.has_block_argument()
        || chain
            .ancestors()
            .take_while(|outer| outer.is_call() || outer.is_any_block())
            .any(|outer| outer.has_block_argument() || outer.send_node().is_some_and(is_inside))
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let argument = only_argument(node).filter(|argument| is_single_message(*argument))?;
    let method = node.method_name();
    let recommended = if method == "stub_chain" {
        "stub"
    } else {
        "receive"
    };
    let selector = node.loc_selector()?;
    let message =
        format!("Use `{recommended}` instead of calling `{method}` with a single argument.");
    cx.add(selector, message, |fix| {
        if cx.keeps_code() && (has_block(node) || !is_equivalent(argument)) {
            return;
        }
        let Some((name, suffix)) = replacement(argument) else {
            return;
        };
        let closing = node.loc_end();
        if suffix.is_empty() || closing.is_some() {
            fix.replace(selector, recommended);
            fix.replace(argument, name);
            if let Some(closing) = closing {
                fix.insert_after(closing, suffix);
            }
        }
    });
    Some(())
}

impl<'a> Cop<'a> for SingleArgumentMessageChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
