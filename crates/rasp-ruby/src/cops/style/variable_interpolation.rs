use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(VariableInterpolation),
    ..CopDef::new("Style/VariableInterpolation")
};

struct VariableInterpolation;

impl<'a> Cop<'a> for VariableInterpolation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let variables = node
            .child_nodes()
            .filter(|child| child.kind().is_variable() || child.kind().is_reference());
        for variable in variables {
            let source = variable.source();
            let message = format!(
                "Replace interpolated variable `{source}` with expression `#{{{source}}}`."
            );
            cx.add(variable, message, |fix| {
                fix.replace(variable, format!("{{{source}}}"));
            });
        }
    }
}
