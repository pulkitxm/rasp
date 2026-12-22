use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gemspec_help::is_specification_new;
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(DeprecatedAttributeAssignment),
    ..CopDef::new("Gemspec/DeprecatedAttributeAssignment")
};

struct DeprecatedAttributeAssignment;

fn deprecated_attribute(node: Node<'_>, variable: &str) -> Option<&'static str> {
    let is_own = |send: Node<'_>| {
        send.is(Kind::Send) && send.receiver().is_some_and(|r| r.source() == variable)
    };
    if node.is(Kind::OpAsgn) {
        return node
            .lhs()
            .is_some_and(|target| is_own(target) && target.is_method("test_files"))
            .then_some("test_files");
    }
    if !is_own(node) {
        return None;
    }
    Some(match node.method_name() {
        "test_files=" => "test_files",
        "date=" => "date",
        "specification_version=" => "specification_version",
        "rubygems_version=" => "rubygems_version",
        _ => return None,
    })
}

impl<'a> Cop<'a> for DeprecatedAttributeAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.send_node().is_some_and(is_specification_new) {
            return;
        }
        let Some(variable) = node.first_argument().map(Node::source) else {
            return cx.abort();
        };
        let found = node
            .descendants()
            .find_map(|part| Some((part, deprecated_attribute(part, variable)?)));
        if let Some((assignment, attribute)) = found {
            cx.add(
                assignment,
                format!("Do not set `{attribute}` in gemspec."),
                |fix| fix.remove(by_whole_lines(assignment, true)),
            );
        }
    }
}
