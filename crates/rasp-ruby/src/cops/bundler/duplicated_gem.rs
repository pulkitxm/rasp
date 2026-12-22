use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gem_declaration::is_gem_declaration;
use crate::cops::shared::repeated_declaration::{grouped, report_repeated};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(DuplicatedGem),
    ..CopDef::new("Bundler/DuplicatedGem")
};

struct DuplicatedGem;

fn is_conditional(nodes: &[Node<'_>]) -> bool {
    let conditional = nodes
        .first()
        .and_then(|first| first.ancestors().find(|parent| !parent.is(Kind::Begin)))
        .and_then(|parent| match parent.kind() {
            Kind::If => Some(parent),
            Kind::When => parent.parent(),
            _ => None,
        });
    let Some(conditional) = conditional else {
        return false;
    };
    let branches: Vec<_> = conditional.branches().into_iter().flatten().collect();
    nodes.iter().all(|node| {
        branches
            .iter()
            .any(|branch| branch == node || branch.child_nodes().any(|child| child == *node))
    })
}

impl<'a> Cop<'a> for DuplicatedGem {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let declarations = cx
            .root
            .into_iter()
            .flat_map(Node::each_node)
            .filter(|node| is_gem_declaration(*node));
        for nodes in grouped(declarations, Node::first_argument).values() {
            if is_conditional(nodes) {
                continue;
            }
            report_repeated(cx, nodes, |node, line| {
                let name = node
                    .first_argument()
                    .and_then(Node::str_value)
                    .unwrap_or_default();
                format!("Gem `{name}` requirements already given on line {line} of the Gemfile.")
            });
        }
    }
}
