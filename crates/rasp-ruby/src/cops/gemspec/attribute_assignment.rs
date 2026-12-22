use std::collections::HashSet;

use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gemspec_help::{
    assignment_method_declarations, indexed_assignment_declarations,
};

pub static COP: CopDef = CopDef {
    make: |_| Box::new(AttributeAssignment),
    ..CopDef::new("Gemspec/AttributeAssignment")
};

struct AttributeAssignment;

impl<'a> Cop<'a> for AttributeAssignment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let assigned: HashSet<&str> = assignment_method_declarations(cx)
            .into_iter()
            .filter_map(|node| node.method_name().strip_suffix('='))
            .collect();
        for (node, attribute, _) in indexed_assignment_declarations(cx) {
            if assigned.contains(attribute) {
                cx.offense(
                    node,
                    "Use consistent style for Gemspec attributes assignment.",
                );
            }
        }
    }
}
