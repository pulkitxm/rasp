use std::cell::OnceCell;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_compared, is_own, only_argument};
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["expect", "is_expected", "should", "should_not"],
    autocorrect: true,
    make: |_| Box::new(ImplicitSubject::default()),
    ..CopDef::new("RSpec/ImplicitSubject")
};

#[derive(Default)]
struct ImplicitSubject {
    has_variable: OnceCell<bool>,
}

fn has_variable(root: Option<Node<'_>>) -> bool {
    let kinds = [
        Kind::Lvar,
        Kind::Lvasgn,
        Kind::MatchVar,
        Kind::Arg,
        Kind::Optarg,
        Kind::Restarg,
        Kind::Kwarg,
        Kind::Kwoptarg,
        Kind::Kwrestarg,
        Kind::Blockarg,
        Kind::Shadowarg,
    ];
    let mut nodes = root.into_iter().flat_map(Node::each_node);
    nodes.any(|node| node.is_any(&kinds) && node.sym(0) == Some("subject"))
}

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

impl ImplicitSubject {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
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
            let names_method =
                !cx.keeps_code() || !*self.has_variable.get_or_init(|| has_variable(cx.root));
            if !is_compared(node) && names_method {
                fix.replace(selector, replacement);
            }
        });
        Some(())
    }
}

impl<'a> Cop<'a> for ImplicitSubject {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
