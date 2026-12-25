use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Cvasgn, Kind::Send],
    methods: &["class_variable_set"],
    make: |_| Box::new(ClassVars),
    ..CopDef::new("Style/ClassVars")
};

struct ClassVars;

impl<'a> Cop<'a> for ClassVars {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (range, name) = if node.is(Kind::Cvasgn) {
            (node.loc_name(), node.sym(0).unwrap_or_default())
        } else {
            let argument = node.first_argument();
            (argument.map(Node::range), argument.map_or("", Node::source))
        };
        if let Some(range) = range {
            cx.offense(
                range,
                format!("Replace class var {name} with a class instance var."),
            );
        }
    }
}
