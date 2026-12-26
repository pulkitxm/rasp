use super::exploration::is_assertion;
use crate::ast::{Child, LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |_| Box::new(EmptyLineBeforeAssertionMethods),
    ..CopDef::new("Minitest/EmptyLineBeforeAssertionMethods")
};

struct EmptyLineBeforeAssertionMethods;

fn assertion_statement(node: Node<'_>) -> Option<Node<'_>> {
    if is_assertion(node) {
        return Some(node);
    }
    let block = node.parent().filter(|parent| parent.is(Kind::Block))?;
    let is_wrapper = !block.is_method("test") && block.body().is_some_and(is_assertion);
    is_wrapper.then_some(block)
}

fn previous_statement(assertion: Node<'_>) -> Option<Node<'_>> {
    let Child::Node(previous) = assertion.left_sibling() else {
        return None;
    };
    let is_condition = assertion.parent()?.kind().is_basic_conditional();
    (!previous.is(Kind::Args) && !is_condition && !is_assertion(previous)).then_some(previous)
}

fn ends_with_assertion(block: Node<'_>) -> bool {
    let body = block.body().filter(|_| block.is(Kind::Block));
    let last = body.and_then(|body| match body.kind() {
        Kind::Begin => body.last_child().node(),
        _ => Some(body),
    });
    last.is_some_and(is_assertion)
}

fn heredoc_end(node: Node<'_>) -> Option<Range<'_>> {
    node.loc(LocKey::HeredocEnd)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let assertion = assertion_statement(node)?;
    let previous = previous_statement(assertion)?;
    let is_handler = node.parent().is_some_and(|parent| parent.is(Kind::Resbody));
    let heredoc = previous.last_argument().filter(|last| last.is_heredoc());
    let previous = heredoc.unwrap_or(previous);
    if is_handler || ends_with_assertion(previous) {
        return None;
    }
    let end = heredoc_end(previous);
    let last_line = end.map_or_else(|| previous.last_line(), Range::line);
    if last_line + 1 == assertion.first_line() {
        cx.add(assertion, "Add empty line before assertion.", |fix| {
            let above = end.unwrap_or_else(|| by_whole_lines(previous, true));
            fix.insert_after(above, "\n");
        });
    }
    Some(())
}

impl<'a> Cop<'a> for EmptyLineBeforeAssertionMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
