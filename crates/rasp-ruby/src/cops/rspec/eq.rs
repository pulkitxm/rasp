use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;
use crate::source::is_space;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: RUNNERS,
    autocorrect: true,
    make: |_| Box::new(Eq),
    ..CopDef::new("RSpec/Eq")
};

struct Eq;

fn keeps_its_argument(matcher: Node<'_>, expected: Node<'_>) -> bool {
    let is_next_line = matcher
        .loc_selector()
        .is_some_and(|selector| selector.last_line() < expected.first_line());
    let is_separated = matcher
        .loc_selector()
        .and_then(|selector| selector.src.char(selector.end_pos()))
        .is_some_and(|next| next == '(' || (is_space(next) && !is_next_line));
    is_separated && (!expected.source().starts_with('{') || matcher.is_parenthesized())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let matcher =
        only_argument(node).filter(|matcher| matcher.is(Kind::Send) && matcher.is_method("=="))?;
    let be = matcher
        .receiver()
        .filter(|be| is_own(*be, &["be"]) && !be.has_arguments())?;
    let expected = only_argument(matcher)?;
    let range = be.range().with_end(matcher.loc_selector()?.end_pos());
    cx.add(
        range,
        "Use `eq` instead of `be ==` to compare objects.",
        |fix| {
            if keeps_its_argument(matcher, expected) {
                fix.replace(range, "eq");
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for Eq {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
