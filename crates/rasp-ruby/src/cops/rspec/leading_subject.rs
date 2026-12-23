use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::move_node::move_before;
use crate::cops::rspec::scope::{body_statements, is_inside_example_group, subject_name};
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

fn let_name(node: Node<'_>) -> Option<&str> {
    let call = node.send_node().unwrap_or(node);
    let name = call.first_argument()?;
    name.sym(0).filter(|_| name.is(Kind::Sym))
}

fn is_independent(language: &Language, subject: Node<'_>, crossed: &[Node<'_>]) -> bool {
    let is_lazy = |call: Node<'_>| !call.method_name().ends_with('!');
    let name = subject_name(language, subject);
    subject.send_node().is_some_and(is_lazy)
        && name.is_some()
        && crossed.iter().all(|sibling| {
            if language.is_let(*sibling) {
                let other = let_name(*sibling);
                other.is_some() && other != Some("subject") && other != name
            } else {
                language.is_hook(*sibling)
                    || language.is_example(*sibling)
                    || language.is_spec_group(*sibling)
            }
        })
}

fn crossed<'a, 'b>(language: &Language, before: &'b [Node<'a>]) -> &'b [Node<'a>] {
    let last_subject = before
        .iter()
        .rposition(|sibling| language.is_subject(*sibling));
    let after_subject = &before[last_subject.map_or(0, |place| place + 1)..];
    let first = after_subject
        .iter()
        .position(|sibling| is_offending(language, *sibling));
    &after_subject[first.unwrap_or(after_subject.len())..]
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
        let crossed = crossed(language, before);
        if position.is_some()
            && let Some(target) = crossed.first()
            && (!cx.keeps_code() || is_independent(language, node, crossed))
        {
            move_before(cx, fix, node, *target);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for LeadingSubject {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
