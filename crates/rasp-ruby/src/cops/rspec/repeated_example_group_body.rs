use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::repeated::{line_list, other_lines, repeated_groups};
use crate::cops::rspec::skip_or_pending::is_skipped_inside;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    make: |_| Box::new(RepeatedExampleGroupBody),
    ..CopDef::new("RSpec/RepeatedExampleGroupBody")
};

struct RepeatedExampleGroupBody;

type Signature<'a> = (Option<Vec<Node<'a>>>, Option<Node<'a>>, Option<Node<'a>>);

fn signature(group: Node<'_>) -> Signature<'_> {
    let arguments = group.send_node().map(Node::arguments).unwrap_or_default();
    let constant = arguments
        .first()
        .copied()
        .filter(|name| name.is(Kind::Const));
    let metadata = arguments.get(1..).map(<[Node<'_>]>::to_vec);
    (metadata, group.body(), constant)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    let groups = node
        .child_nodes()
        .filter(|child| language.is_example_group_with_body(*child) && !is_skipped_inside(*child));
    for repeated in repeated_groups(groups, signature) {
        for group in &repeated {
            let message = format!(
                "Repeated {} block body on line(s) [{}]",
                group.method_name(),
                line_list(&other_lines(&repeated, *group))
            );
            cx.offense(*group, message);
        }
    }
}

impl<'a> Cop<'a> for RepeatedExampleGroupBody {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
