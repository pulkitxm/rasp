use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::description::description_text;
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::is_inside_example_group;
use crate::cops::rspec::variable::variable_name;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::configurable_naming::is_valid_name;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    make: |cx| Box::new(VariableName(AllowedPatterns::new(cx))),
    ..CopDef::new("RSpec/VariableName")
};

struct VariableName(AllowedPatterns);

impl<'a> Cop<'a> for VariableName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(variable) = variable_name_node(cx, node) else {
            return;
        };
        let name = description_text(variable);
        if is_inside_example_group(Language::of(cx), node)
            && !self.0.matches(cx, &name)
            && !is_valid_name(cx, node, &name)
        {
            let message = format!("Use {} for variable names.", cx.style());
            cx.offense(variable, message);
        }
    }
}

fn variable_name_node<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    variable_name(cx, node).filter(|name| name.is_any(&[Kind::Sym, Kind::Str]))
}
