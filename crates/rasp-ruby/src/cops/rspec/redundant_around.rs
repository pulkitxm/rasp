use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::place::is_statement;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Block, Kind::Numblock, Kind::Itblock],
    autocorrect: true,
    make: |_| Box::new(RedundantAround),
    ..CopDef::new("RSpec/RedundantAround")
};

struct RedundantAround;

fn only_runs(node: Node<'_>) -> bool {
    if node.is(Kind::Send) {
        return node.is_method("around")
            && node.last_argument().is_some_and(|last| {
                last.is(Kind::BlockPass)
                    && last
                        .node(0)
                        .is_some_and(|name| name.is(Kind::Sym) && name.sym(0) == Some("run"))
            });
    }
    let is_around = node
        .send_node()
        .is_some_and(|call| call.is(Kind::Send) && call.is_method("around"));
    is_around
        && node.body().is_some_and(|body| {
            body.is(Kind::Send) && body.is_method("run") && !body.has_arguments()
        })
}

fn runs_example(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let call = node.send_node().unwrap_or(node);
    let block = node.ancestors().find(|outer| outer.is_any_block());
    let is_hook = call.receiver().is_none()
        && block.is_some_and(|block| Language::of(cx).is_example_group(block));
    if !is_hook {
        return false;
    }
    let Some(runner) = node.body().and_then(Node::receiver) else {
        return node.is(Kind::Send);
    };
    let parameter = match node.kind() {
        Kind::Numblock => Some("_1"),
        Kind::Itblock => Some("it"),
        _ => match node.arguments()[..] {
            [argument] if argument.is(Kind::Arg) => argument.sym(0),
            _ => None,
        },
    };
    runner.is(Kind::Lvar) && runner.sym(0) == parameter
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    if only_runs(node) {
        cx.add(node, "Remove redundant `around` hook.", |fix| {
            if is_statement(node) && (runs_example(cx, node) || !cx.keeps_code()) {
                fix.remove(node);
            }
        });
    }
}

impl<'a> Cop<'a> for RedundantAround {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
