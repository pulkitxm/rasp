use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_brace_layout::{Messages, check_brace_layout};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    incompatible: &[
        "Style/MethodDefParentheses",
        "Style/MultilineMethodSignature",
    ],
    make: |_| Box::new(MultilineMethodDefinitionBraceLayout),
    ..CopDef::new("Layout/MultilineMethodDefinitionBraceLayout")
};

struct MultilineMethodDefinitionBraceLayout;

const MESSAGES: Messages = Messages {
    same_line: "Closing method definition brace must be on the same line as the last \
                parameter when opening brace is on the same line as the first parameter.",
    new_line: "Closing method definition brace must be on the line after the last parameter \
                when opening brace is on a separate line from the first parameter.",
    always_new_line: "Closing method definition brace must be on the line after the last parameter.",
    always_same_line: "Closing method definition brace must be on the same line as the last \
                parameter.",
};

impl<'a> Cop<'a> for MultilineMethodDefinitionBraceLayout {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(arguments) = node.args_node() {
            check_brace_layout(cx, arguments, &MESSAGES);
        }
    }
}
