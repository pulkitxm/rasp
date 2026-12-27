use super::preference::{is_bare_hash, is_replaceable, is_single_value};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert_equal"],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(LiteralAsActualArgument),
    ..CopDef::new("Minitest/LiteralAsActualArgument")
};

struct LiteralAsActualArgument;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let arguments = node.arguments();
    let [expected, actual, ..] = arguments[..] else {
        return None;
    };
    if !actual.is_recursive_basic_literal() || expected.is_recursive_basic_literal() {
        return None;
    }
    let all = expected.range().join(arguments.last()?.range());
    let literal = if is_bare_hash(actual) {
        format!("{{{}}}", actual.source())
    } else {
        actual.source().to_owned()
    };
    let selector = node.loc_selector()?;
    let needs_parentheses = !node.is_parenthesized() && actual.is(Kind::Hash);
    let first = if needs_parentheses { "" } else { &literal };
    let is_equivalent = is_single_value(expected)
        && !actual.is(Kind::Xstr)
        && is_replaceable(node, expected.range().join(actual.range()), first);
    cx.add(all, "Replace the literal with the first argument.", |fix| {
        if !is_equivalent {
            return;
        }
        fix.replace(expected, &literal);
        fix.replace(actual, expected.source());
        if needs_parentheses {
            fix.replace(selector.end().with_end(expected.begin_pos()), "(");
            fix.insert_after(node, ")");
        }
    });
    Some(())
}

impl<'a> Cop<'a> for LiteralAsActualArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
