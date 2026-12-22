use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new", "[]", "Array"],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInArguments"],
    make: |_| Box::new(RedundantArrayConstructor),
    ..CopDef::new("Style/RedundantArrayConstructor")
};

struct RedundantArrayConstructor;

fn constructor_ranges<'a>(node: Node<'a>) -> Option<(Range<'a>, Range<'a>)> {
    let selector = node.loc_selector()?;
    let literal = || match node.arguments()[..] {
        [literal] if literal.is(Kind::Array) => Some(literal.range()),
        _ => None,
    };
    let Some(receiver) = node.receiver() else {
        return node.is_method("Array").then_some((selector, literal()?));
    };
    if !receiver.is_global_const("Array") {
        return None;
    }
    match node.method_name() {
        "new" => Some((receiver.range().join(selector), literal()?)),
        "[]" => Some((receiver.range(), selector.with_end(node.end_pos()))),
        _ => None,
    }
}

fn is_removing_comment_or_heredoc<'a>(cx: &Cx<'a>, node: Node<'a>, literal: Range<'a>) -> bool {
    !node.is_single_line()
        && cx.tokens_within(node).iter().any(|token| {
            (token.is_comment() || token.is("tSTRING_END"))
                && !literal.contains(token.range(cx.src))
        })
}

impl<'a> Cop<'a> for RedundantArrayConstructor {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((range, literal)) = constructor_ranges(node) else {
            return;
        };
        cx.add(range, "Remove the redundant `Array` constructor.", |fix| {
            if !is_removing_comment_or_heredoc(cx, node, literal) {
                fix.remove(node.range().begin().join(literal.begin()));
                fix.remove(literal.end().join(node.range().end()));
            }
        });
    }
}
