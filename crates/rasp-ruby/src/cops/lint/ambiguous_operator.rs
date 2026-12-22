use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::add_parentheses;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    incompatible: &["Naming/BlockForwarding", "Style/ArgumentsForwarding"],
    make: |_| Box::new(AmbiguousOperator),
    ..CopDef::new("Lint/AmbiguousOperator")
};

struct AmbiguousOperator;

fn offense_node<'a>(root: Node<'a>, prefix: Range<'a>) -> Option<Node<'a>> {
    let is_at_prefix = |node: Node<'a>| node.begin_pos() == prefix.begin_pos();
    root.each_node()
        .filter(|node| is_at_prefix(*node))
        .find_map(|node| match node.kind() {
            Kind::Splat | Kind::BlockPass => node.parent(),
            Kind::Kwsplat => node.parent()?.parent(),
            _ => None,
        })
        .or_else(|| {
            root.each_node().find(|node| {
                node.is(Kind::Send)
                    && node.first_argument().is_some_and(|argument| {
                        is_at_prefix(argument) && argument.source().starts_with(prefix.source())
                    })
            })
        })
}

impl<'a> Cop<'a> for AmbiguousOperator {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let Some(root) = cx.root else {
            return;
        };
        for prefix in cx.ambiguous_prefixes() {
            let operator = prefix.source();
            let (actual, possible) = match operator {
                "+" => ("positive number", "an addition"),
                "-" => ("negative number", "a subtraction"),
                "*" => ("splat", "a multiplication"),
                "&" => ("block", "a binary AND"),
                "**" => ("keyword splat", "an exponent"),
                _ => continue,
            };
            let Some(node) = offense_node(root, prefix) else {
                continue;
            };
            let message = format!(
                "Ambiguous {actual} operator. Parenthesize the method arguments if it's surely a \
                 {actual} operator, or add a whitespace to the right of the `{operator}` if it \
                 should be {possible}."
            );
            cx.add(prefix, message, |fix| add_parentheses(node, fix));
        }
    }
}
