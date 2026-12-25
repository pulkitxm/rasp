use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::BlockPass, Kind::Block],
    max_ruby: 27,
    autocorrect: true,
    make: |_| Box::new(NonDeterministicRequireOrder),
    ..CopDef::new("Lint/NonDeterministicRequireOrder")
};

struct NonDeterministicRequireOrder;

const MSG: &str = "Sort files before requiring them.";
const REQUIRE: &[&str] = &["require", "require_relative"];

crate::patterns! {
    METHOD_REQUIRE = "(block-pass (send nil? :method (sym {:require :require_relative})))";
}

fn is_dir_glob(node: Node<'_>) -> bool {
    is_dir_call(node, &["glob"])
}

fn is_dir_call(node: Node<'_>, methods: &[&str]) -> bool {
    node.is(Kind::Send)
        && node.is_method_in(methods)
        && node
            .receiver()
            .is_some_and(|receiver| receiver.is_global_const("Dir"))
}

fn is_dir_each(node: Node<'_>, arguments: usize) -> bool {
    node.is(Kind::Send)
        && node.is_method("each")
        && node.child_count() == 2 + arguments
        && node
            .receiver()
            .is_some_and(|receiver| is_dir_call(receiver, &["[]", "glob"]))
}

fn is_required(body: Node<'_>, name: &str) -> bool {
    body.each_node().any(|call| {
        call.is(Kind::Send)
            && call.receiver().is_none()
            && call.is_method_in(REQUIRE)
            && call.child_count() == 3
            && call
                .node(2)
                .is_some_and(|argument| argument.is(Kind::Lvar) && argument.sym(0) == Some(name))
    })
}

fn requires_argument(block: Node<'_>, body: Node<'_>) -> bool {
    match block.child(1) {
        Child::Int(_) => {
            let count = block.child(1).int().unwrap_or(0);
            (1..=count).any(|index| is_required(body, &format!("_{index}")))
        }
        Child::Node(arguments) => {
            arguments.child_count() == 1
                && arguments.node(0).is_some_and(|argument| {
                    argument.is(Kind::Arg)
                        && argument.sym(0).is_some_and(|name| is_required(body, name))
                })
        }
        _ => false,
    }
}

fn check_block<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let (Some(send), Some(body)) = (node.send_node(), node.body()) else {
        return;
    };
    let is_glob = is_dir_glob(send);
    if (!is_glob && !is_dir_each(send, 0)) || !requires_argument(node, body) {
        return;
    }
    let listing = if is_glob { Some(send) } else { send.receiver() };
    let source = listing.map_or("", Node::source);
    cx.add(send, MSG, |fix| {
        fix.replace(send, format!("{source}.sort.each"));
    });
}

fn check_block_pass<'a>(cx: &Cx<'a>, node: Node<'a>, send: Node<'a>) {
    let is_glob = is_dir_glob(send);
    if (!is_glob && !is_dir_each(send, 1)) || !METHOD_REQUIRE.matches(node) {
        return;
    }
    cx.add(send, MSG, |fix| {
        if is_glob {
            let Some(before) = node.left_sibling().node() else {
                cx.abort();
                return;
            };
            fix.remove(node.range().join(before.range().end()));
            fix.insert_after(send, format!(".sort.each({})", node.source()));
        } else if let Some(selector) = send.loc_selector() {
            fix.replace(selector, "sort.each");
        }
    });
}

impl<'a> Cop<'a> for NonDeterministicRequireOrder {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_any_block() {
            check_block(cx, node);
        } else if let Some(send) = node.parent() {
            check_block_pass(cx, node, send);
        }
    }
}
