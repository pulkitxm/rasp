use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::final_end::{insert_empty_line, missing_separating_line};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::place::ends_statement_line;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterSharedInclusion),
    ..CopDef::new("RSpec/EmptyLineAfterSharedInclusion")
};

struct EmptyLineAfterSharedInclusion;

fn is_inclusion(language: &Language, node: Node<'_>) -> bool {
    let is_conditional = node.is(Kind::If)
        && node.is_modifier_form()
        && node
            .branches()
            .into_iter()
            .flatten()
            .any(|branch| language.is_include(branch));
    is_conditional || language.is_include(node)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_spec_group(node) {
        return None;
    }
    let body = node.body().filter(|body| body.is(Kind::Begin))?;
    let statements: Vec<_> = body.child_nodes().collect();
    for pair in statements.windows(2) {
        if !is_inclusion(language, pair[0]) || is_inclusion(language, pair[1]) {
            continue;
        }
        if let Some(range) = missing_separating_line(cx, pair[0]) {
            cx.add(
                range,
                "Add an empty line after shared example inclusion.",
                |fix| {
                    if ends_statement_line(pair[0]) {
                        insert_empty_line(fix, range);
                    }
                },
            );
        }
    }
    Some(())
}

impl<'a> Cop<'a> for EmptyLineAfterSharedInclusion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
