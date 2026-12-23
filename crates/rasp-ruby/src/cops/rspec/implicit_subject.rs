use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_compared, is_own, only_argument};
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["expect", "is_expected", "should", "should_not"],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ImplicitSubject),
    ..CopDef::new("RSpec/ImplicitSubject")
};

struct ImplicitSubject;

fn is_offending(cx: &Cx<'_>, node: Node<'_>) -> bool {
    if node.receiver().is_some() {
        return false;
    }
    if cx.is_style("require_implicit") {
        return node.is_method("expect")
            && only_argument(node)
                .is_some_and(|actual| is_own(actual, &["subject"]) && !actual.has_arguments());
    }
    if node.is_method("expect") {
        return false;
    }
    let language = Language::of(cx);
    let example = node.ancestors().find(|outer| language.is_example(*outer));
    if example.is_some_and(|example| example.is_method("its")) {
        return false;
    }
    match cx.style() {
        "disallow" => true,
        "single_line_only" => !example.is_some_and(Node::is_single_line),
        "single_statement_only" => example
            .and_then(Node::body)
            .is_some_and(|body| body.is(Kind::Begin)),
        _ => false,
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !is_offending(cx, node) {
        return None;
    }
    let selector = node.loc_selector()?;
    if node.is_method("expect") {
        cx.add(node, "Don't use explicit subject.", |fix| {
            fix.replace(node, "is_expected")
        });
        return None;
    }
    cx.add(node, "Don't use implicit subject.", |fix| {
        let replacement = match node.method_name() {
            "is_expected" => "expect(subject)",
            "should" => "expect(subject).to",
            _ => "expect(subject).not_to",
        };
        if !is_compared(node) {
            fix.replace(selector, replacement);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for ImplicitSubject {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
