use super::exploration::fills_its_lines;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["focus"],
    autocorrect: true,
    make: |_| Box::new(Focus),
    ..CopDef::new("Minitest/Focus")
};

struct Focus;

const TESTS: &[Kind] = &[Kind::Def, Kind::Send, Kind::Block];

fn is_statement(node: Node<'_>) -> bool {
    let holds_statements = node.parent().is_none_or(|parent| match parent.kind() {
        Kind::Begin | Kind::Kwbegin => true,
        Kind::Block | Kind::Class | Kind::Module | Kind::Def => {
            parent.body().is_some_and(|body| body.same(node))
        }
        _ => false,
    });
    holds_statements && fills_its_lines(node.range())
}

fn removed(node: Node<'_>) -> Option<Range<'_>> {
    match node.arguments()[..] {
        [] if is_statement(node) => Some(by_whole_lines(node, true)),
        [test] if !node.is_parenthesized() && test.is_any(TESTS) => {
            Some(node.loc_selector()?.with_end(test.begin_pos()))
        }
        _ => None,
    }
}

impl<'a> Cop<'a> for Focus {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let selector = node.loc_selector().filter(|_| node.receiver().is_none());
        if let Some(selector) = selector {
            cx.add(selector, "Remove `focus` from tests.", |fix| {
                if let Some(range) = removed(node) {
                    fix.remove(range);
                }
            });
        }
    }
}
