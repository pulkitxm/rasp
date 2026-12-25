use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_brace_layout::{Messages, check_brace_layout};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash],
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineMethodCallBraceLayout",
        "Style/HashAsLastArrayItem",
        "Style/RedundantDoubleSplatHashBraces",
        "Style/MethodCallWithArgsParentheses",
    ],
    make: |_| Box::new(MultilineHashBraceLayout),
    ..CopDef::new("Layout/MultilineHashBraceLayout")
};

struct MultilineHashBraceLayout;

const MESSAGES: Messages = Messages {
    same_line: "Closing hash brace must be on the same line as the last hash element when \
                opening brace is on the same line as the first hash element.",
    new_line: "Closing hash brace must be on the line after the last hash element when \
                opening brace is on a separate line from the first hash element.",
    always_new_line: "Closing hash brace must be on the line after the last hash element.",
    always_same_line: "Closing hash brace must be on the same line as the last hash element.",
};

impl<'a> Cop<'a> for MultilineHashBraceLayout {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_brace_layout(cx, node, &MESSAGES);
    }
}
