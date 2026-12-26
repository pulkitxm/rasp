use std::collections::BTreeMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::repeated::{line_list, repeated_groups};
use crate::cops::rspec::scope::find_in_scope;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(RepeatedExample),
    ..CopDef::new("RSpec/RepeatedExample")
};

struct RepeatedExample;

type Signature<'a> = (
    Option<Vec<Node<'a>>>,
    Option<Node<'a>>,
    Option<Vec<Node<'a>>>,
);

fn signature(example: Node<'_>) -> Signature<'_> {
    let arguments = example.send_node().map(Node::arguments).unwrap_or_default();
    let metadata = arguments.get(1..).map(<[Node<'_>]>::to_vec);
    (
        metadata,
        example.body(),
        example.is_method("its").then_some(arguments),
    )
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if !language.is_example_group(node) {
        return;
    }
    let examples = find_in_scope(language, node, |inner| language.is_example(inner));
    for group in repeated_groups(examples, signature) {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for example in &group {
            *counts.entry(example.first_line()).or_default() += 1;
        }
        for example in &group {
            let line = example.first_line();
            let others: Vec<_> = counts
                .iter()
                .filter(|(other, count)| **other != line || **count > 1)
                .map(|(other, _)| *other)
                .collect();
            let message = format!(
                "Don't repeat examples within an example group. Repeated on line(s) {}.",
                line_list(&others)
            );
            cx.offense(*example, message);
        }
    }
}

impl<'a> Cop<'a> for RepeatedExample {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
