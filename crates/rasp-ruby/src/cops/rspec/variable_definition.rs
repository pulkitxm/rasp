use crate::ast::Node;
use crate::config::inspect_sym;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::is_inside_example_group;
use crate::cops::rspec::variable::variable_name;
use crate::kind::Kind;
use crate::util::{inspect, str_text};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |_| Box::new(VariableDefinition),
    ..CopDef::new("RSpec/VariableDefinition")
};

struct VariableDefinition;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let name = variable_name(cx, node)?;
    let style = cx.style();
    let is_offending = if style == "symbols" {
        name.is(Kind::Str)
    } else {
        name.is_any(&[Kind::Sym, Kind::Dsym])
    };
    if !is_offending || !is_inside_example_group(Language::of(cx), node) {
        return None;
    }
    let replacement = match name.kind() {
        Kind::Dsym => name.source().strip_prefix(':')?.to_owned(),
        Kind::Sym => inspect(name.sym(0)?),
        _ => inspect_sym(&str_text(name)),
    };
    let message = format!("Use {style} for variable names.");
    cx.add(name, message, |fix| fix.replace(name, replacement));
    Some(())
}

impl<'a> Cop<'a> for VariableDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
