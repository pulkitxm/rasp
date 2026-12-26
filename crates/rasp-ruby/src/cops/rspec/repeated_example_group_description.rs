use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::repeated::{line_list, other_lines, repeated_groups};
use crate::cops::rspec::skip_or_pending::is_skipped_inside;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    make: |_| Box::new(RepeatedExampleGroupDescription),
    ..CopDef::new("RSpec/RepeatedExampleGroupDescription")
};

struct RepeatedExampleGroupDescription;

fn description_and_metadata(group: Node<'_>) -> Option<Vec<Node<'_>>> {
    group
        .send_node()
        .filter(|_| group.is(Kind::Block))
        .map(Node::arguments)
}

fn is_empty_description(group: Node<'_>) -> bool {
    description_and_metadata(group).is_some_and(|arguments| arguments.is_empty())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    let groups = node.child_nodes().filter(|child| {
        language.is_example_group(*child)
            && !is_skipped_inside(*child)
            && !is_empty_description(*child)
    });
    for repeated in repeated_groups(groups, description_and_metadata) {
        for group in &repeated {
            let message = format!(
                "Repeated {} block description on line(s) [{}]",
                group.method_name(),
                line_list(&other_lines(&repeated, *group))
            );
            cx.offense(*group, message);
        }
    }
}

impl<'a> Cop<'a> for RepeatedExampleGroupDescription {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
