use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::move_node::move_before;
use crate::cops::rspec::scope::{body_statements, is_inside_example_group};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(LeadingSubject),
    ..CopDef::new("RSpec/LeadingSubject")
};

struct LeadingSubject;

fn is_offending(language: &Language, node: Node<'_>) -> bool {
    language.is_let(node)
        || language.is_hook(node)
        || language.is_example(node)
        || language.is_spec_group(node)
        || language.is_include(node)
}

fn move_target<'a>(language: &Language, before: &[Node<'a>]) -> Option<Node<'a>> {
    before
        .iter()
        .rev()
        .take_while(|sibling| !language.is_subject(**sibling))
        .filter(|sibling| is_offending(language, **sibling))
        .last()
        .copied()
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_subject(node) || !is_inside_example_group(language, node) {
        return None;
    }
    let group = node.ancestors().find(|outer| outer.is_any_block())?;
    let siblings = body_statements(group);
    let position = siblings.iter().position(|sibling| sibling.same(node));
    let before = &siblings[..position.unwrap_or(siblings.len())];
    let offender = before
        .iter()
        .find(|sibling| is_offending(language, **sibling))?;
    let message = format!(
        "Declare `subject` above any other `{}` declarations.",
        offender.method_name()
    );
    cx.add(node, message, |fix| {
        if position.is_some()
            && let Some(target) = move_target(language, before)
        {
            move_before(cx, fix, node, target);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for LeadingSubject {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
