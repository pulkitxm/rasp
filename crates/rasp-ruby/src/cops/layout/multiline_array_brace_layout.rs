use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_brace_layout::{Messages, check_brace_layout};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineHashBraceLayout",
        "Layout/MultilineMethodCallBraceLayout",
        "Style/ConcatArrayLiterals",
        "Style/MethodCallWithArgsParentheses",
    ],
    make: |_| Box::new(MultilineArrayBraceLayout),
    ..CopDef::new("Layout/MultilineArrayBraceLayout")
};

struct MultilineArrayBraceLayout;

const MESSAGES: Messages = Messages {
    same_line: "The closing array brace must be on the same line as the last array element \
                when the opening brace is on the same line as the first array element.",
    new_line: "The closing array brace must be on the line after the last array element when \
                the opening brace is on a separate line from the first array element.",
    always_new_line: "The closing array brace must be on the line after the last array element.",
    always_same_line: "The closing array brace must be on the same line as the last array element.",
};

impl<'a> Cop<'a> for MultilineArrayBraceLayout {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_brace_layout(cx, node, &MESSAGES);
    }
}
