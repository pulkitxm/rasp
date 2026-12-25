use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_captures::regexp_captures;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["match"],
    autocorrect: true,
    make: |_| Box::new(RedundantMatch),
    ..CopDef::new("Performance/RedundantMatch")
};

crate::patterns! {
    MATCH = r"{(send {str regexp} :match _) (send !nil? :match {str regexp})}";
}

struct RedundantMatch;

const TIGHTER: &[&str] = &[
    "|", "^", "&", "+", "-", "*", "/", "%", "**", ">", ">=", "<", "<=", "<<", ">>",
];
const CONDITIONALS: &[Kind] = &[
    Kind::If,
    Kind::While,
    Kind::Until,
    Kind::Case,
    Kind::WhilePost,
    Kind::UntilPost,
];

fn needs_parentheses(argument: Node<'_>) -> bool {
    (argument.is(Kind::If) && argument.is_ternary())
        || argument.kind().is_operator_keyword()
        || argument.kind().is_range()
        || ((argument.is_call() || argument.is_any(&[Kind::Yield, Kind::Super]))
            && !argument.is_parenthesized()
            && argument.has_arguments()
            && !argument.is_method_in(TIGHTER))
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !MATCH.matches(node) {
        return None;
    }
    let parent = node.parent();
    let is_condition = parent.is_some_and(|parent| {
        parent.is_any(CONDITIONALS) && parent.node(0).is_some_and(|first| first.same(node))
    });
    if (node.is_value_used() && !is_condition)
        || parent.is_some_and(|parent| parent.is(Kind::Block))
    {
        return None;
    }
    let (receiver, argument) = (node.receiver()?, node.first_argument()?);
    let message = "Use `=~` in places where the `MatchData` returned by `#match` will not be used.";
    let assigns = receiver.is(Kind::Regexp) && regexp_captures(receiver).named > 0;
    cx.add(node, message, |fix| {
        if cx.keeps_code() && (assigns || !receiver.is(Kind::Regexp)) {
            return;
        }
        if receiver.is(Kind::Regexp) || argument.is(Kind::Regexp) {
            let (left, right) = (receiver.source(), argument.source());
            let better = if needs_parentheses(argument) {
                format!("{left} =~ ({right})")
            } else {
                format!("{left} =~ {right}")
            };
            fix.replace(node, better);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for RedundantMatch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
