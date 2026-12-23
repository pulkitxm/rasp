use super::multiline_if_else::wrap_branch;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{BLOCK, ELSE, IF, KindSet, THEN};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct IfElseBracingRule {
    indent: String,
}

fn has_bracing(tree: &Tree, node: Option<Node>) -> bool {
    let Some(node) = node else {
        return false;
    };
    match tree.kind(node) {
        BLOCK => true,
        IF => {
            has_bracing(tree, tree.find_child(node, THEN))
                || has_bracing(tree, tree.find_child(node, ELSE))
        }
        _ => has_bracing(tree, tree.first(node)),
    }
}

impl IfElseBracingRule {
    fn wrap(&self, tree: &mut Tree, branch: Node, emitter: &mut Emitter) {
        let start = tree.start(tree.first(branch).unwrap_or(branch));
        if emitter.emit(
            start,
            "All branches of the if statement should be wrapped between braces if at least one branch is wrapped between braces",
        ) {
            wrap_branch(tree, branch, &self.indent);
        }
    }
}

impl Rule for IfElseBracingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[IF])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != IF {
            return Ok(());
        }
        let then_branch = tree.find_child(node, THEN).or_crash()?;
        let Some(else_branch) = tree.find_child(node, ELSE) else {
            return Ok(());
        };
        let outer = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == ELSE)
            .and_then(|parent| tree.parent(parent));
        let then_braced = has_bracing(tree, Some(then_branch));
        let else_braced = has_bracing(tree, Some(else_branch));
        if !then_braced && !else_braced && !has_bracing(tree, outer) {
            return Ok(());
        }
        if !then_braced {
            self.wrap(tree, then_branch, emitter);
        }
        if !else_braced && !tree.is_kind(tree.first(else_branch), IF) {
            self.wrap(tree, else_branch, emitter);
        }
        Ok(())
    }
}
