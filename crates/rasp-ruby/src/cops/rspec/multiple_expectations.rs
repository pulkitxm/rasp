use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::{EXPECTATIONS, Language};
use crate::kind::Kind;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(MultipleExpectations),
    ..CopDef::new("RSpec/MultipleExpectations")
};

struct MultipleExpectations;

fn is_aggregate_symbol(node: Node<'_>) -> bool {
    node.is(Kind::Sym) && node.sym(0) == Some("aggregate_failures")
}

fn aggregates_failures(block: Node<'_>) -> Option<bool> {
    let call = block
        .send_node()
        .filter(|call| block.is(Kind::Block) && call.is(Kind::Send))?;
    let arguments = call.arguments();
    if arguments.iter().copied().any(is_aggregate_symbol) {
        return Some(true);
    }
    let mut values = arguments
        .last()
        .filter(|last| last.is(Kind::Hash))?
        .child_nodes()
        .filter(|pair| pair.is(Kind::Pair) && pair.key().is_some_and(is_aggregate_symbol))
        .peekable();
    values.peek()?;
    Some(values.any(|pair| pair.value().is_some_and(|value| value.is(Kind::True))))
}

fn expectation_count(language: &Language, example: Node<'_>) -> usize {
    let mut count = 0;
    let mut pending = vec![example];
    while let Some(node) = pending.pop() {
        let is_aggregation = node.is(Kind::Block)
            && node
                .send_node()
                .is_some_and(|call| is_own(call, &["aggregate_failures"]));
        if is_aggregation || language.is_own_call(node, EXPECTATIONS) {
            count += 1;
        }
        if !is_aggregation {
            pending.extend(node.child_nodes().rev());
        }
    }
    count
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_example(node) {
        return None;
    }
    let mut blocks = std::iter::once(node).chain(node.ancestors());
    if blocks.find_map(aggregates_failures) == Some(true) {
        return None;
    }
    let max = cx.config.int("Max").unwrap_or(1);
    let count = expectation_count(language, node);
    if signed(count) > max {
        let message = format!("Example has too many expectations [{count}/{max}].");
        cx.offense(node.send_node()?, message);
    }
    Some(())
}

impl<'a> Cop<'a> for MultipleExpectations {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
