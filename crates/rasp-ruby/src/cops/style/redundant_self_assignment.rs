use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Send,
        Kind::Csend,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
    ],
    autocorrect: true,
    make: |_| Box::new(RedundantSelfAssignment),
    ..CopDef::new("Style/RedundantSelfAssignment")
};

struct RedundantSelfAssignment;

const METHODS_RETURNING_SELF: &[&str] = &[
    "append",
    "clear",
    "collect!",
    "compare_by_identity",
    "concat",
    "delete_if",
    "fill",
    "initialize_copy",
    "insert",
    "keep_if",
    "map!",
    "merge!",
    "prepend",
    "push",
    "rehash",
    "replace",
    "reverse!",
    "rotate!",
    "shuffle!",
    "sort!",
    "sort_by!",
    "transform_keys!",
    "transform_values!",
    "unshift",
    "update",
];

fn is_same_variable(node: Node<'_>, receiver: Node<'_>) -> bool {
    let kind = match node.kind() {
        Kind::Lvasgn => Kind::Lvar,
        Kind::Ivasgn => Kind::Ivar,
        Kind::Cvasgn => Kind::Cvar,
        _ => Kind::Gvar,
    };
    receiver.is(kind) && receiver.sym(0) == node.sym(0)
}

fn is_same_attribute(node: Node<'_>, value: Node<'_>) -> bool {
    value.is_call()
        && value.receiver().is_some_and(|reader| {
            reader.is_call()
                && reader.child_count() == 2
                && reader.receiver() == node.receiver()
                && node.method_name().strip_suffix('=') == Some(reader.method_name())
        })
}

fn is_unsafe_prefix(cx: &Cx<'_>, prefix: Range<'_>) -> bool {
    let range = cx.range(prefix.begin_pos(), prefix.end_pos());
    (range.line() != range.last_line() || range.source().contains("<<"))
        && cx.tokens_within(range).iter().any(|token| {
            token.is_comment()
                || token.is("tSTRING_END")
                || ((token.is("tSTRING_BEG") || token.is("tXSTRING_BEG"))
                    && token.range(cx.src).source().starts_with("<<"))
        })
}

impl<'a> Cop<'a> for RedundantSelfAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let value = if node.is_call() {
            let &[value] = node.arguments().as_slice() else {
                return;
            };
            (node.is_assignment_method() && is_same_attribute(node, value)).then_some(value)
        } else {
            node.rhs().filter(|value| {
                (value.is_any_block() || value.is_call())
                    && value
                        .receiver()
                        .is_some_and(|receiver| is_same_variable(node, receiver))
            })
        };
        let Some(value) = value.filter(|value| value.is_method_in(METHODS_RETURNING_SELF)) else {
            return;
        };
        let Some(operator) = node.loc_operator() else {
            cx.abort();
            return;
        };
        let message = format!(
            "Redundant self assignment detected. Method `{}` modifies its receiver in place.",
            value.method_name()
        );
        cx.add(operator, message, |fix| {
            let prefix = node.range().with_end(value.begin_pos());
            if !is_unsafe_prefix(cx, prefix) {
                fix.remove(prefix);
            }
        });
    }
}
