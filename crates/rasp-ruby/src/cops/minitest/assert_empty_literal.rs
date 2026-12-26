use super::preference::{Preference, first_two_arguments, is_single_value};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert_equal"],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(AssertEmptyLiteral),
    ..CopDef::new("Minitest/AssertEmptyLiteral")
};

struct AssertEmptyLiteral;

fn has_values(literal: Node<'_>) -> bool {
    match literal.kind() {
        Kind::Array => literal.child_count() > 0,
        _ => !literal.pairs().is_empty(),
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let arguments = node.arguments();
    let [literal, rest @ ..] = &arguments[..] else {
        return None;
    };
    let is_literal = literal.is_any(&[Kind::Hash, Kind::Array]);
    if node.receiver().is_some() || !is_literal || has_values(*literal) {
        return None;
    }
    let actual = *rest.first()?;
    let sources: Vec<_> = rest.iter().map(|argument| argument.source()).collect();
    let call = format!("assert_empty({})", sources.join(", "));
    let preference = Preference {
        method: "assert_empty",
        replaced: first_two_arguments(node)?,
        arguments: actual.source().to_owned(),
        message: None,
        is_equivalent: literal.child_count() == 0 && is_single_value(actual),
    };
    preference.report_call(node, cx, &call, |fix| {
        fix.replace(preference.replaced, &preference.arguments);
    })
}

impl<'a> Cop<'a> for AssertEmptyLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
