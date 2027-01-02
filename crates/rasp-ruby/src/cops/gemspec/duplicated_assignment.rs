use rustc_hash::FxHashMap;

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
        let mut first_equal = FxHashMap::default();
        let mut specifications = FxHashMap::default();
        for node in cx.root.into_iter().flat_map(Node::each_node) {
            if specification_variable(node).is_some() {
                let first = *first_equal.entry(node).or_insert_with(|| node.id());
                specifications.insert(node.id(), first);
            }
        }
        let specification = |node| {
            let node = enclosing_specification(node)?;
            specifications.get(&node.id())
        };
        let assignments = grouped(assignment_method_declarations(cx), |node| {
            (specification(node), node.method_name())
        });
        for nodes in assignments.values() {
            report_repeated(cx, nodes, |node, line| message(node.method_name(), line));
        }
        let indexed = grouped(indexed_assignment_declarations(cx), |node| {
            let attribute = node.receiver().map(Node::method_name);
            (specification(node), attribute, node.first_argument())
        });
        for nodes in indexed.values() {
            report_repeated(cx, nodes, |node, line| {
                let attribute = node.receiver().map_or("", Node::method_name);
                let key = node.first_argument().map_or("", Node::source);
                message(&format!("{attribute}[{key}]="), line)
            });
        }
    }
}
