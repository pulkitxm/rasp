use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_brace_layout::{Messages, check_brace_layout};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(MultilineMethodCallBraceLayout),
    ..CopDef::new("Layout/MultilineMethodCallBraceLayout")
};

struct MultilineMethodCallBraceLayout;

const MESSAGES: Messages = Messages {
    same_line: "Closing method call brace must be on the same line as the last argument when \
                opening brace is on the same line as the first argument.",
    new_line: "Closing method call brace must be on the line after the last argument when \
                opening brace is on a separate line from the first argument.",
    always_new_line: "Closing method call brace must be on the line after the last argument.",
    always_same_line: "Closing method call brace must be on the same line as the last argument.",
};

impl<'a> Cop<'a> for MultilineMethodCallBraceLayout {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_brace_layout(cx, node, &MESSAGES);
    }
}
