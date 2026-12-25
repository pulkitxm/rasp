use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    make: |_| Box::new(OptionalBooleanParameter),
    ..CopDef::new("Style/OptionalBooleanParameter")
};

struct OptionalBooleanParameter;

impl<'a> Cop<'a> for OptionalBooleanParameter {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_allowed_method(cx.config, node.method_name()) {
            return;
        }
        for argument in node.arguments() {
            if !argument.is(Kind::Optarg) {
                continue;
            }
            let (Some(name), Some(default)) = (argument.sym(0), argument.node(1)) else {
                continue;
            };
            if default.kind().is_boolean() {
                let message = format!(
                    "Prefer keyword arguments for arguments with a boolean default value; \
                     use `{name}: {}` instead of `{}`.",
                    default.source(),
                    argument.source()
                );
                cx.offense(argument, message);
            }
        }
    }
}
