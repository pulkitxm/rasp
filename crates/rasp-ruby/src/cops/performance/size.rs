use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["count"],
    autocorrect: true,
    make: |_| Box::new(Size),
    ..CopDef::new("Performance/Size")
};

crate::patterns! {
    COLLECTION = r"{array hash (call _ {:to_a :to_h}) (send (const nil? {:Array :Hash}) :[] _) (send nil? {:Array :Hash} _)}";
}

struct Size;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let is_in_block = node.parent().is_some_and(|parent| parent.is(Kind::Block));
    if is_in_block || node.has_arguments() || !COLLECTION.matches(node.receiver()?) {
        return None;
    }
    let selector = node.loc_selector()?;
    cx.add(selector, "Use `size` instead of `count`.", |fix| {
        fix.replace(selector, "size");
    });
    Some(())
}

impl<'a> Cop<'a> for Size {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
