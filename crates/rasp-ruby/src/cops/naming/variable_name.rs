use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::configurable_naming::{ForbiddenNames, is_listed, is_valid_name};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Lvar,
        Kind::Arg,
        Kind::Blockarg,
        Kind::Kwarg,
        Kind::Restarg,
        Kind::Kwrestarg,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Optarg,
        Kind::Kwoptarg,
        Kind::Gvasgn,
    ],
    make: |cx| {
        Box::new(VariableName {
            allowed_names: cx.config.strings("AllowedIdentifiers"),
            allowed: AllowedPatterns::new(cx),
            forbidden: ForbiddenNames::new(cx),
        })
    },
    ..CopDef::new("Naming/VariableName")
};

struct VariableName {
    allowed_names: Vec<String>,
    allowed: AllowedPatterns,
    forbidden: ForbiddenNames,
}

impl<'a> Cop<'a> for VariableName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(name), Some(range)) = (node.sym(0), node.loc_name()) else {
            return;
        };
        let is_global = node.is(Kind::Gvasgn);
        if !is_global && is_listed(&self.allowed_names, name) {
            return;
        }
        if self.forbidden.contains(cx, name) {
            let message = format!("`{name}` is forbidden, use another name instead.");
            cx.offense(range, message);
        } else if !is_global && !is_valid_name(cx, node, name) && !self.allowed.matches(cx, name) {
            cx.offense(range, format!("Use {} for variable names.", cx.style()));
        }
    }
}
