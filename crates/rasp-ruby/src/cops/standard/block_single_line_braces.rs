use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::style::block_delimiters::{replace_do_end, requires_do_end, would_break_code};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(BlockSingleLineBraces),
    ..CopDef::new("Standard/BlockSingleLineBraces")
};

struct BlockSingleLineBraces;

fn ignore_blocks<'a>(cx: &Cx<'a>, node: Node<'a>) {
    match node.kind() {
        Kind::Block => cx.ignore_node(node),
        Kind::Send => {
            if let Some(receiver) = node.receiver() {
                ignore_blocks(cx, receiver);
            }
        }
        Kind::Hash if node.is_braces() => {}
        Kind::Hash | Kind::Pair => {
            for child in node.child_nodes() {
                ignore_blocks(cx, child);
            }
        }
        _ => {}
    }
}

impl<'a> Cop<'a> for BlockSingleLineBraces {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Send) {
            if !node.is_parenthesized()
                && !node.is_operator_method()
                && !node.is_assignment_method()
            {
                for argument in node.arguments() {
                    ignore_blocks(cx, argument);
                }
            }
            return;
        }
        if cx.is_ignored_node(node) || node.is_multiline() || node.is_braces() {
            return;
        }
        let Some(begin) = node.loc_begin() else {
            return;
        };
        cx.add(
            begin,
            "Prefer `{...}` over `do...end` for single-line blocks.",
            |fix| {
                if !would_break_code(node) && !requires_do_end(node) {
                    replace_do_end(cx, fix, node);
                }
            },
        );
    }
}
