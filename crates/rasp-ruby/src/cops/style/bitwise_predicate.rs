use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["!=", "==", ">", ">=", "positive?", "zero?"],
    min_ruby: 25,
    autocorrect: true,
    make: |_| Box::new(BitwisePredicate),
    ..CopDef::new("Style/BitwisePredicate")
};

struct BitwisePredicate;

fn preferred(node: Node<'_>) -> Option<String> {
    let receiver = node.receiver()?;
    let is_begin = receiver.is(Kind::Begin);
    let operation = if is_begin && receiver.child_count() == 1 {
        receiver.node(0)?
    } else {
        receiver
    };
    if !operation.is(Kind::Send) || operation.child_count() != 3 || !operation.is_method("&") {
        return None;
    }
    let (left, right) = (operation.node(0)?, operation.node(2)?);
    let argument = node.first_argument();
    let number = argument
        .filter(|arg| arg.is(Kind::Int))
        .and_then(|arg| arg.child(0).int());
    let method = match (node.method_name(), node.child_count(), number) {
        ("positive?", 2, _) | (">" | "!=", 3, Some(0)) | (">=", 3, Some(1)) => "anybits?",
        ("==", 3, _) if is_begin && (argument == Some(left) || argument == Some(right)) => {
            "allbits?"
        }
        ("zero?", 2, _) | ("==", 3, Some(0)) => "nobits?",
        _ => return None,
    };
    let is_swapped =
        method == "allbits?" && argument.is_some_and(|arg| arg.source() == left.source());
    let (left, right) = if is_swapped {
        (right, left)
    } else {
        (left, right)
    };
    Some(format!("{}.{method}({})", left.source(), right.source()))
}

impl<'a> Cop<'a> for BitwisePredicate {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(preferred) = preferred(node) {
            let message = format!("Replace with `{preferred}` for comparison with bit flags.");
            cx.add(node, message, |fix| fix.replace(node, &preferred));
        }
    }
}
