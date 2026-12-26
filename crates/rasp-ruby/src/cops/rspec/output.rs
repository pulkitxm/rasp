use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::has_heredoc;
use crate::cops::rspec::place::is_statement;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "ap",
        "p",
        "pp",
        "pretty_print",
        "print",
        "puts",
        "binwrite",
        "syswrite",
        "write",
        "write_nonblock",
    ],
    autocorrect: true,
    make: |_| Box::new(Output),
    ..CopDef::new("RSpec/Output")
};

struct Output;

const KERNEL_METHODS: &[&str] = &["ap", "p", "pp", "pretty_print", "print", "puts"];

fn is_stream(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Gvar => matches!(node.sym(0), Some("$stdout" | "$stderr")),
        Kind::Const => node.is_global_const("STDOUT") || node.is_global_const("STDERR"),
        _ => false,
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let is_kernel_method = node.is_method_in(KERNEL_METHODS);
    let is_output = node.receiver().map_or(is_kernel_method, |stream| {
        !is_kernel_method && is_stream(stream)
    });
    let is_used = node.parent().is_some_and(Node::is_call) || node.is_block_literal();
    let has_options = node
        .arguments()
        .iter()
        .any(|argument| argument.is_any(&[Kind::Hash, Kind::BlockPass]));
    if is_output && !is_used && !has_options {
        cx.add(node, "Do not write to stdout in specs.", |fix| {
            if is_statement(node) && !has_heredoc(node) {
                fix.remove(node);
            }
        });
    }
}

impl<'a> Cop<'a> for Output {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
