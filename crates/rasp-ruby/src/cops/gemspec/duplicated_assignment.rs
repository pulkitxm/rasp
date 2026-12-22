use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gemspec_help::{
    assignment_method_declarations, indexed_assignment_declarations, specification_variable,
};
use crate::cops::shared::repeated_declaration::{grouped, report_repeated};

pub static COP: CopDef = CopDef {
    make: |_| Box::new(DuplicatedAssignment),
    ..CopDef::new("Gemspec/DuplicatedAssignment")
};

struct DuplicatedAssignment;

fn enclosing_specification(node: Node<'_>) -> Option<Node<'_>> {
    node.ancestors()
        .find(|block| specification_variable(*block).is_some())
}

fn message(assignment: &str, line: usize) -> String {
    format!("`{assignment}` method calls already given on line {line} of the gemspec.")
}

impl<'a> Cop<'a> for DuplicatedAssignment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let assignments = grouped(assignment_method_declarations(cx), |node| {
            (enclosing_specification(node), node.method_name())
        });
        for nodes in assignments.values() {
            report_repeated(cx, nodes, |node, line| message(node.method_name(), line));
        }
        let indexed: HashMap<_, _> = indexed_assignment_declarations(cx)
            .into_iter()
            .map(|(node, attribute, key)| (node.id(), (node, attribute, key)))
            .collect();
        let mut nodes: Vec<_> = indexed.values().map(|(node, ..)| *node).collect();
        nodes.sort_by_key(|node| node.begin_pos());
        let groups = grouped(nodes, |node| {
            let part = indexed.get(&node.id());
            let key = part.map(|(_, attribute, key)| (*attribute, *key));
            (enclosing_specification(node), key)
        });
        for ((_, key), nodes) in &groups {
            let Some((attribute, _)) = key else {
                continue;
            };
            report_repeated(cx, nodes, |node, line| {
                let key = node.first_argument().map_or("", Node::source);
                message(&format!("{attribute}[{key}]="), line)
            });
        }
    }
}
