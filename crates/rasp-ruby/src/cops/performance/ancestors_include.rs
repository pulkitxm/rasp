use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["include?"],
    autocorrect: true,
    make: |_| Box::new(AncestorsInclude),
    ..CopDef::new("Performance/AncestorsInclude")
};

crate::patterns! {
    CANDIDATE = r"(send (send $_ :ancestors) :include? $_)";
}

struct AncestorsInclude;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = CANDIDATE.captures(node)?;
    let (subclass, superclass) = (found[0].node(), found[1].node()?);
    if subclass.is_some_and(|subclass| !subclass.is(Kind::Const)) {
        return None;
    }
    let ancestors = node.receiver()?.loc_selector()?;
    let range = ancestors.join(node.loc_selector()?);
    cx.add(range, "Use `<=` instead of `ancestors.include?`.", |fix| {
        let subclass = subclass.map_or("self", Node::source);
        fix.replace(node, format!("{subclass} <= {}", superclass.source()));
    });
    Some(())
}

impl<'a> Cop<'a> for AncestorsInclude {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
