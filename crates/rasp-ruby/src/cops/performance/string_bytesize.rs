use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["size", "length", "count"],
    autocorrect: true,
    make: |_| Box::new(StringBytesize),
    ..CopDef::new("Performance/StringBytesize")
};

crate::patterns! {
    BYTES = r"(call $(call !{nil? int} :bytes) _)";
}

struct StringBytesize;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let bytes = BYTES.captures(node)?[0].node()?;
    let range = bytes.loc_selector()?.with_end(node.end_pos());
    let message = "Use `String#bytesize` instead of calculating the size of the bytes array.";
    cx.add(range, message, |fix| fix.replace(range, "bytesize"));
    Some(())
}

impl<'a> Cop<'a> for StringBytesize {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
