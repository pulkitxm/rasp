mod class_definition_in_task;
mod definitions;
mod desc;
mod duplicate_namespace;
mod duplicate_task;
mod method_definition_in_task;
mod task_scope;

use crate::ast::Node;
use crate::cop::CopDef;
use crate::kind::Kind;

fn task_name(node: Node<'_>) -> Option<&str> {
    let argument = node.first_argument()?;
    let name = match argument.kind() {
        Kind::Hash if argument.child_count() == 1 => argument.node(0)?.node(0)?,
        _ => argument,
    };
    match name.kind() {
        Kind::Sym => name.sym(0),
        Kind::Str => name.str_value(),
        _ => None,
    }
}

pub static COPS: &[&CopDef] = &[
    &class_definition_in_task::COP,
    &desc::COP,
    &duplicate_namespace::COP,
    &duplicate_task::COP,
    &method_definition_in_task::COP,
];
