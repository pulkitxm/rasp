use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["first", "[]", "slice", "at"],
    min_ruby: 24,
    autocorrect: true,
    make: |_| Box::new(UnpackFirst),
    ..CopDef::new("Style/UnpackFirst")
};

struct UnpackFirst;

fn is_first_element(node: Node<'_>) -> bool {
    match (node.is_method("first"), node.arguments().as_slice()) {
        (is_first, []) => is_first,
        (false, [index]) => index.is(Kind::Int) && index.child(0).int() == Some(0),
        _ => false,
    }
}

impl<'a> Cop<'a> for UnpackFirst {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(unpack) = node.receiver().filter(|receiver| {
            receiver.is_call()
                && receiver.is_method("unpack")
                && receiver.receiver().is_some()
                && receiver.arguments().len() == 1
                && is_first_element(node)
        }) else {
            return;
        };
        let (Some(selector), Some(format)) = (unpack.loc_selector(), unpack.first_argument())
        else {
            return;
        };
        let range = selector.with_end(node.end_pos());
        let message = format!(
            "Use `unpack1({})` instead of `{}`.",
            format.source(),
            range.source()
        );
        cx.add(range, message, |fix| {
            fix.remove(range.with_begin(unpack.end_pos()));
            fix.replace(selector, "unpack1");
        });
    }
}
