use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{INCLUDED_EXAMPLES, Language};
use crate::cops::rspec::literal::is_recursive_literal_or_const;
use crate::cops::rspec::repeated::{line_list, other_lines, repeated_groups};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    make: |_| Box::new(RepeatedIncludeExample),
    ..CopDef::new("RSpec/RepeatedIncludeExample")
};

struct RepeatedIncludeExample;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    let inclusions = node.child_nodes().filter(|child| {
        language.is_own_call(*child, INCLUDED_EXAMPLES)
            && child.has_arguments()
            && child
                .arguments()
                .into_iter()
                .all(is_recursive_literal_or_const)
    });
    for repeated in repeated_groups(inclusions, Node::arguments) {
        for inclusion in &repeated {
            let message = format!(
                "Repeated include of shared_examples {} on line(s) [{}]",
                inclusion.first_argument().map_or("", Node::source),
                line_list(&other_lines(&repeated, *inclusion))
            );
            cx.offense(*inclusion, message);
        }
    }
}

impl<'a> Cop<'a> for RepeatedIncludeExample {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
