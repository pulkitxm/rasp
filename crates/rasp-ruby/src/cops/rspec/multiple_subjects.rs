use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::place::has_own_lines;
use crate::cops::rspec::scope::find_in_scope;
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(MultipleSubjects),
    ..CopDef::new("RSpec/MultipleSubjects")
};

struct MultipleSubjects;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if !language.is_example_group(node) {
        return;
    }
    let mut subjects = find_in_scope(language, node, |inner| language.is_subject(inner));
    let Some(last) = subjects.pop() else {
        return;
    };
    let body = node.body().filter(|body| body.is(Kind::Begin));
    let is_statement = |subject: Node<'_>| {
        let outer = subject.parent();
        outer
            .zip(body)
            .is_some_and(|(outer, body)| outer.same(body))
    };
    for subject in subjects {
        let message = "Do not set more than one subject per example group";
        cx.add(subject, message, |fix| {
            if cx.keeps_code() && !(is_statement(subject) && is_statement(last)) {
                return;
            }
            let Some(call) = subject.send_node().filter(|call| call.is_method("subject")) else {
                return;
            };
            if !call.has_arguments() {
                if has_own_lines(subject) {
                    fix.remove(by_whole_lines(subject, true));
                }
            } else if let Some(selector) = call.loc_selector() {
                fix.replace(selector, "let");
            }
        });
    }
}

impl<'a> Cop<'a> for MultipleSubjects {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
