use rustc_hash::FxHashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{Language, RUNNERS};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Block],
    make: |cx| Box::new(DiscardedMatcher::new(cx)),
    ..CopDef::new("RSpec/DiscardedMatcher")
};

const MATCHERS: &[&str] = &[
    "change",
    "have_received",
    "output",
    "receive",
    "receive_messages",
    "receive_message_chain",
];

struct DiscardedMatcher {
    custom: Vec<String>,
    examples_with_matchers: FxHashMap<u32, bool>,
}

fn is_discarded(language: &Language, mut node: Node<'_>) -> bool {
    while let Some(parent) = node.parent() {
        match parent.kind() {
            Kind::Block => return language.is_example(parent),
            Kind::Begin | Kind::Case | Kind::When => node = parent,
            _ => return false,
        }
    }
    false
}

fn outermost_call(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node
        .parent()
        .filter(|parent| parent.receiver().is_some_and(|receiver| receiver == node))
    {
        node = parent;
    }
    node
}

impl DiscardedMatcher {
    fn new(cx: &Cx<'_>) -> Self {
        Self {
            custom: cx.config.strings("CustomMatcherMethods"),
            examples_with_matchers: FxHashMap::default(),
        }
    }

    fn is_matcher(&self, node: Node<'_>) -> bool {
        node.is(Kind::Send)
            && node.receiver().is_none()
            && (node.is_method_in(MATCHERS) || self.custom.iter().any(|name| node.is_method(name)))
    }

    fn has_matcher_expectation(&mut self, example: Node<'_>) -> bool {
        if let Some(known) = self.examples_with_matchers.get(&example.id()) {
            return *known;
        }
        let has_matcher = example
            .descendants()
            .filter(|node| node.is(Kind::Send) && node.is_method_in(RUNNERS))
            .flat_map(Node::arguments)
            .any(|argument| argument.each_node().any(|inner| self.is_matcher(inner)));
        self.examples_with_matchers
            .insert(example.id(), has_matcher);
        has_matcher
    }
}

impl<'a> Cop<'a> for DiscardedMatcher {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !self.is_matcher(node.send_node().unwrap_or(node)) {
            return;
        }
        let language = Language::of(cx);
        let target = outermost_call(node);
        let example = node.ancestors().find(|outer| language.is_example(*outer));
        if is_discarded(language, target)
            && example.is_some_and(|example| self.has_matcher_expectation(example))
        {
            let message = format!(
                "The result of `{}` is not used. Did you mean to chain it with `.and`?",
                node.method_name()
            );
            cx.offense(target, message);
        }
    }
}
