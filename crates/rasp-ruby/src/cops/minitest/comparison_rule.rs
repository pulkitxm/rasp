use super::last_match::LastMatch;
use super::preference::{Preference, are_swappable, is_bare_hash, is_movable};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::kind::Kind;
use crate::source::Range;

crate::patterns! {
    DIRECT = r"(send nil? {:assert :refute} (send $_ $_ $_) ...)";
    OPERATOR = r"(send nil? {:assert_operator :refute_operator} $_ (sym $_) $_ ...)";
}

pub(super) struct ComparisonRule {
    pub(super) preferred: &'static str,
    pub(super) operators: &'static [(&'static str, &'static [&'static str])],
    pub(super) last_match: Option<LastMatch>,
}

struct Comparison<'a> {
    expected: Node<'a>,
    operator: &'a str,
    actual: Node<'a>,
    range: Range<'a>,
    message: Option<Node<'a>>,
}

fn comparison(node: Node<'_>) -> Option<Comparison<'_>> {
    let arguments = node.arguments();
    let first = *arguments.first()?;
    let direct = DIRECT.captures(node);
    let range = match direct {
        Some(_) => first.range(),
        None => first.range().join(arguments.get(2)?.range()),
    };
    let message = arguments.get(if direct.is_some() { 1 } else { 3 });
    let found = direct.or_else(|| OPERATOR.captures(node))?;
    Some(Comparison {
        expected: found[0].node()?,
        operator: found[1].sym(),
        actual: found[2].node()?,
        range,
        message: message.copied(),
    })
}

fn is_never_nil(value: Node<'_>) -> bool {
    value.is_literal() && !value.is(Kind::Nil)
}

impl ComparisonRule {
    fn has_operator(&self, method: &str, operator: &str) -> bool {
        self.operators
            .iter()
            .any(|(name, operators)| *name == method && operators.contains(&operator))
    }

    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let comparison = comparison(node)?;
        if !self.has_operator(node.method_name(), comparison.operator) {
            return None;
        }
        let (mut first, mut second) = (comparison.expected, comparison.actual);
        let is_equivalent = match &self.last_match {
            Some(last_match) => {
                (first.is(Kind::Regexp) || second.is(Kind::Regexp))
                    && !last_match.is_read_after(node, cx)
                    && (are_swappable(first, second) || !cx.keeps_code())
            }
            None if self.preferred == "assert_equal" && cx.keeps_code() => {
                is_never_nil(first) || is_never_nil(second)
            }
            None => {
                self.preferred != "assert_equal" || !(first.is(Kind::Nil) || second.is(Kind::Nil))
            }
        };
        if self.last_match.is_some() && second.is(Kind::Regexp) {
            (first, second) = (second, first);
        }
        Preference {
            method: self.preferred,
            replaced: comparison.range,
            arguments: format!("{}, {}", first.source(), second.source()),
            message: comparison.message,
            is_equivalent: is_equivalent
                && is_movable(comparison.actual, comparison.message)
                && !is_bare_hash(first),
        }
        .report(node, cx)
    }
}

impl<'a> Cop<'a> for ComparisonRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
