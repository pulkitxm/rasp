use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::add_parentheses;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(AmbiguousRegexpLiteral),
    ..CopDef::new("Lint/AmbiguousRegexpLiteral")
};

struct AmbiguousRegexpLiteral;

fn is_first_argument_regexp(node: Node<'_>) -> bool {
    node.is_call()
        && node
            .first_argument()
            .is_some_and(|argument| argument.is(Kind::Regexp))
}

fn is_chain_to_regexp(parent: Node<'_>, regexp: Node<'_>) -> bool {
    parent.receiver().is_some_and(|receiver| {
        parent.parent().is_some() && receiver.receiver().is_some_and(|r| r == regexp)
    })
}

fn offense_node<'a>(node: Node<'a>, regexp: Node<'a>) -> Node<'a> {
    let Some(parent) = node.parent().filter(|_| !is_first_argument_regexp(node)) else {
        return node;
    };
    let is_part_of_hash =
        node.is(Kind::Pair) || parent.is(Kind::Pair) || (node.is(Kind::Hash) && !node.is_braces());
    if (parent.is_call() && node.receiver().is_some())
        || is_chain_to_regexp(parent, regexp)
        || is_part_of_hash
    {
        offense_node(parent, regexp)
    } else {
        node
    }
}

impl<'a> Cop<'a> for AmbiguousRegexpLiteral {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for slash in cx.ambiguous_prefixes().filter(|prefix| prefix.is("/")) {
            let found = cx
                .root
                .into_iter()
                .flat_map(Node::each_node)
                .find(|node| node.is(Kind::Regexp) && node.begin_pos() == slash.begin_pos())
                .and_then(|regexp| Some((regexp, regexp.parent()?)));
            let Some((regexp, parent)) = found else {
                return cx.abort();
            };
            cx.add(
                slash,
                "Ambiguous regexp literal. Parenthesize the method arguments if it's surely a \
                 regexp literal, or add a whitespace to the right of the `/` if it should be a \
                 division.",
                |fix| add_parentheses(offense_node(parent, regexp), fix),
            );
        }
    }
}
