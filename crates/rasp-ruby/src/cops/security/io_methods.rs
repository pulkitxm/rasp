use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "read",
        "binread",
        "write",
        "binwrite",
        "foreach",
        "readlines",
    ],
    autocorrect: true,
    make: |_| Box::new(IoMethods),
    ..CopDef::new("Security/IoMethods")
};

struct IoMethods;

impl<'a> Cop<'a> for IoMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(receiver) = node.receiver().filter(|r| r.source() == "IO") else {
            return;
        };
        let runs_command = node.first_argument().is_some_and(|argument| {
            argument.is(Kind::Str)
                && argument
                    .str_value()
                    .is_some_and(|text| text.strip_ws().starts_with('|'))
        });
        if !runs_command {
            let method = node.method_name();
            cx.add(
                node,
                format!("`File.{method}` is safer than `IO.{method}`."),
                |fix| fix.replace(receiver, "File"),
            );
        }
    }
}
