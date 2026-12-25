use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["puts"],
    autocorrect: true,
    make: |_| Box::new(StderrPuts),
    ..CopDef::new("Style/StderrPuts")
};

struct StderrPuts;

fn is_stderr(node: Node<'_>) -> bool {
    (node.is(Kind::Gvar) && node.sym(0) == Some("$stderr")) || node.is_global_const("STDERR")
}

impl<'a> Cop<'a> for StderrPuts {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(receiver), Some(selector)) = (
            node.receiver().filter(|receiver| is_stderr(*receiver)),
            node.loc_selector().filter(|_| node.has_arguments()),
        ) else {
            return;
        };
        let range = node.range().with_end(selector.end_pos());
        let message = format!(
            "Use `warn` instead of `{}.puts` to allow such output to be disabled.",
            receiver.source()
        );
        cx.add(range, message, |fix| fix.replace(range, "warn"));
    }
}
