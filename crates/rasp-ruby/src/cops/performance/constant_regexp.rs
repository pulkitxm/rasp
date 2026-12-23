use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Regexp],
    autocorrect: true,
    incompatible: &["Performance/RegexpMatch"],
    make: |_| Box::new(ConstantRegexp),
    ..CopDef::new("Performance/ConstantRegexp")
};

crate::patterns! {
    ESCAPE = r"(send (const nil? :Regexp) :escape const)";
}

struct ConstantRegexp;

fn is_fixed(constant: Node<'_>) -> bool {
    constant.node(0).is_none_or(|base| match base.kind() {
        Kind::Cbase => true,
        Kind::Const => is_fixed(base),
        _ => false,
    })
}

fn has_fixed_parts(regexp: Node<'_>) -> bool {
    let mut constants = regexp.descendants().filter(|part| {
        let is_base = |parent: Node<'_>| parent.is(Kind::Const);
        part.is(Kind::Const) && !part.parent().is_some_and(is_base)
    });
    constants.all(is_fixed)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let is_constant = |part: Node<'_>| {
        let value = part.node(0);
        value.is_some_and(|value| value.is(Kind::Const) || ESCAPE.matches(value))
    };
    let mut parts = node.child_nodes().filter(|part| part.is(Kind::Begin));
    let is_assigned = |ancestor: Node<'_>| ancestor.is_any(&[Kind::Casgn, Kind::OrAsgn]);
    if node.is_interpolation()
        && parts.all(is_constant)
        && !node.has_regexp_option("o")
        && !node.ancestors().any(is_assigned)
    {
        cx.add(
            node,
            "Extract this regexp into a constant, memoize it, or append an `/o` option to its options.",
            |fix| {
                if !cx.keeps_code() || has_fixed_parts(node) {
                    fix.insert_after(node, "o");
                }
            },
        );
    }
    Some(())
}

impl<'a> Cop<'a> for ConstantRegexp {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
