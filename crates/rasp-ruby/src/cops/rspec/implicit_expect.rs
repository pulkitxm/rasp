use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{has_block, is_compared, is_own, only_argument};
use crate::cops::rspec::language::{Language, RUNNERS};
use crate::kind::Kind;
use crate::source::{Range, is_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["to", "to_not", "not_to", "should", "should_not"],
    autocorrect: true,
    make: |_| Box::new(ImplicitExpect),
    ..CopDef::new("RSpec/ImplicitExpect")
};

struct ImplicitExpect;

fn replacement_of(expectation: &str) -> Option<&'static str> {
    Some(match expectation {
        "is_expected.to" => "should",
        "is_expected.not_to" | "is_expected.to_not" => "should_not",
        "should" => "is_expected.to",
        "should_not" => "is_expected.to_not",
        _ => return None,
    })
}

fn expectation_range(node: Node<'_>) -> Option<Range<'_>> {
    let selector = node.loc_selector()?;
    if node.is_method_in(RUNNERS) {
        let actual = node
            .receiver()
            .filter(|actual| is_own(*actual, &["is_expected"]))?;
        (!actual.has_arguments()).then(|| actual.range().with_end(selector.end_pos()))
    } else {
        node.receiver().is_none().then_some(selector)
    }
}

fn is_direct_expectation(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let block = node.ancestors().find(|outer| outer.is_any_block());
    let is_example = block.is_some_and(|block| Language::of(cx).is_example(block));
    is_example && only_argument(node).is_some() && !has_block(node)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let range = expectation_range(node)?;
    let current: String = range.source().split(is_space).collect();
    if current.starts_with(cx.style()) {
        return None;
    }
    let preferred = replacement_of(&current)?;
    cx.add(
        range,
        format!("Prefer `{preferred}` over `{current}`."),
        |fix| {
            let is_same = !cx.keeps_code() || is_direct_expectation(cx, node);
            if is_same && !is_compared(node) {
                fix.replace(range, preferred);
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for ImplicitExpect {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
