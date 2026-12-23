use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_compared, is_own};
use crate::cops::rspec::language::RUNNERS;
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
            if !is_compared(node) {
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
