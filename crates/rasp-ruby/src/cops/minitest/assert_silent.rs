use super::preference::loses_comment;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(AssertSilent),
    ..CopDef::new("Minitest/AssertSilent")
};

struct AssertSilent;

fn is_empty_string(node: &Node<'_>) -> bool {
    node.is(Kind::Str) && node.str_value() == Some("")
}

impl<'a> Cop<'a> for AssertSilent {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(call) = node.send_node().filter(|call| call.is(Kind::Send)) else {
            return;
        };
        let arguments = call.arguments();
        if call.is_command("assert_output")
            && arguments.len() == 2
            && arguments.iter().all(is_empty_string)
        {
            cx.add(call, "Prefer using `assert_silent`.", |fix| {
                if !loses_comment(cx, call.range(), None) {
                    fix.replace(call, "assert_silent");
                }
            });
        }
    }
}
