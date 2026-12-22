use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Or],
    autocorrect: true,
    make: |_| Box::new(UselessOr),
    ..CopDef::new("Lint/UselessOr")
};

struct UselessOr;

const TRUTHY_METHODS: &[&str] = &[
    "to_a",
    "to_c",
    "to_d",
    "to_i",
    "to_f",
    "to_h",
    "to_r",
    "to_s",
    "to_sym",
    "intern",
    "inspect",
    "hash",
    "object_id",
    "__id__",
];

fn is_truthy_call(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.child_count() == 2 && node.is_method_in(TRUTHY_METHODS)
}

fn useless_or(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let (left, right) = (node.lhs()?, node.rhs()?);
    if is_truthy_call(left) {
        return Some((node, left));
    }
    let mut parent = node.parent().filter(|_| is_truthy_call(right))?;
    if parent.is(Kind::Begin) {
        parent = parent.parent()?;
    }
    parent.is(Kind::Or).then_some((parent, right))
}

impl<'a> Cop<'a> for UselessOr {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((node, truthy)) = useless_or(node) else {
            return;
        };
        let (Some(operator), Some(left), Some(right)) =
            (node.loc_operator(), node.lhs(), node.rhs())
        else {
            return;
        };
        let message = format!(
            "`{}` will never evaluate because `{}` always returns a truthy value.",
            right.source(),
            truthy.source()
        );
        cx.add(operator.join(right.range()), message, |fix| {
            fix.replace(node, left.source());
        });
    }
}
