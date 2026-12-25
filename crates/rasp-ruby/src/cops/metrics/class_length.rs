use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::code_length::check_code_length;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sclass, Kind::Casgn, Kind::Class],
    make: |_| Box::new(ClassLength),
    ..CopDef::new("Metrics/ClassLength")
};

struct ClassLength;

fn assigned_value(node: Node<'_>) -> Option<Node<'_>> {
    if let Some(value) = node.expression() {
        return Some(value);
    }
    let parent = node.parent()?;
    if parent.is_assignment() {
        return parent.expression();
    }
    parent
        .parent()
        .filter(|target| target.is(Kind::Masgn))?
        .expression()
}

impl<'a> Cop<'a> for ClassLength {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let class = match node.kind() {
            Kind::Sclass if node.ancestor_of(&[Kind::Class]).is_some() => None,
            Kind::Casgn => {
                assigned_value(node).filter(|value| value.class_definition().flatten().is_some())
            }
            _ => Some(node),
        };
        if let Some(class) = class {
            check_code_length(cx, class, "Class");
        }
    }
}
