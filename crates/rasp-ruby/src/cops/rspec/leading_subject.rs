use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::move_node::move_before;
use crate::cops::rspec::scope::{body_statements, is_inside_example_group};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(LeadingSubject::default()),
    ..CopDef::new("RSpec/LeadingSubject")
};

#[derive(Default)]
struct LeadingSubject<'a> {
    groups: HashMap<u32, Group<'a>>,
}

struct Group<'a> {
    statements: Vec<Node<'a>>,
    first_offender: Option<usize>,
}

fn is_offending(language: &Language, node: Node<'_>) -> bool {
    language.is_let(node)
        || language.is_hook(node)
        || language.is_example(node)
        || language.is_spec_group(node)
        || language.is_include(node)
}

fn first_crossed<'a>(language: &Language, before: &[Node<'a>]) -> Option<Node<'a>> {
    let last_subject = before
        .iter()
        .rposition(|sibling| language.is_subject(*sibling));
    let after_subject = &before[last_subject.map_or(0, |place| place + 1)..];
    after_subject
        .iter()
        .copied()
        .find(|sibling| is_offending(language, *sibling))
}

impl<'a> Group<'a> {
    fn new(language: &Language, group: Node<'a>) -> Self {
        let statements = body_statements(group);
        let first_offender = statements
            .iter()
            .position(|statement| is_offending(language, *statement));
        Self {
            statements,
            first_offender,
        }
    }

    fn position(&self, node: Node<'a>) -> Option<usize> {
        let place = self
            .statements
            .partition_point(|statement| statement.begin_pos() < node.begin_pos());
        let found = self.statements.get(place)?;
        found.same(node).then_some(place)
    }
}

impl<'a> LeadingSubject<'a> {
    fn check(&mut self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let language = Language::of(cx);
        if !language.is_subject(node) || !is_inside_example_group(language, node) {
            return None;
        }
        let block = node.ancestors().find(|outer| outer.is_any_block())?;
        let group = self
            .groups
            .entry(block.id())
            .or_insert_with(|| Group::new(language, block));
        let position = group.position(node);
        let before = &group.statements[..position.unwrap_or(group.statements.len())];
        let message = format!(
            "Declare `subject` above any other `{}` declarations.",
            before.get(group.first_offender?)?.method_name()
        );
        cx.add(node, message, |fix| {
            if position.is_some()
                && let Some(target) = first_crossed(language, before)
            {
                move_before(cx, fix, node, target);
            }
        });
        Some(())
    }
}

impl<'a> Cop<'a> for LeadingSubject<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
