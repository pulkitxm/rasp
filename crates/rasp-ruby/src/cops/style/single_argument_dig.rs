use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::dig_help::{is_dig, is_dig_chain_enabled};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["dig"],
    autocorrect: true,
    make: |_| Box::new(SingleArgumentDig),
    ..CopDef::new("Style/SingleArgumentDig")
};

struct SingleArgumentDig;

const IGNORED_ARGUMENTS: &[Kind] = &[
    Kind::Splat,
    Kind::BlockPass,
    Kind::ForwardedRestarg,
    Kind::ForwardedArgs,
    Kind::Hash,
];

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, argument: Node<'a>) {
    let start = node.loc_begin().unwrap_or_else(|| argument.range().begin());
    let opening = node
        .receiver()
        .map_or(start, |receiver| receiver.range().end().join(start));
    let is_unsafe = opening.line() != opening.last_line()
        && cx
            .tokens_within(opening)
            .iter()
            .any(|token| token.is_comment() || token.is("tSTRING_END"));
    if is_unsafe {
        return;
    }
    fix.replace(opening, "[");
    match node.loc_end().filter(|_| node.is_parenthesized()) {
        Some(end) => fix.replace(end, "]"),
        None => fix.insert_after(argument, "]"),
    }
}

impl<'a> Cop<'a> for SingleArgumentDig {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(receiver), &[argument]) = (node.receiver(), node.arguments().as_slice()) else {
            return;
        };
        if argument.is_any(IGNORED_ARGUMENTS)
            || (is_dig_chain_enabled(cx) && (is_dig(receiver) || node.parent().is_some_and(is_dig)))
        {
            return;
        }
        let message = format!(
            "Use `{}[{}]` instead of `{}`.",
            receiver.source(),
            argument.source(),
            node.source()
        );
        cx.add(node, message, |fix| {
            if !cx.is_part_of_ignored_node(node) {
                correct(cx, fix, node, argument);
            }
        });
        cx.ignore_node(node);
    }
}
