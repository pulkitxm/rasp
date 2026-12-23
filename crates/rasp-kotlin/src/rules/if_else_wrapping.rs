use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    BLOCK, COMMENTS, ELSE, ELSE_KEYWORD, IF, IF_KEYWORD, KindSet, LBRACE, RBRACE, RPAR, THEN,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct IfElseWrappingRule {
    indent: String,
}

fn outer_if(tree: &Tree, node: Node) -> Node {
    tree.parents(node)
        .take_while(|parent| tree.is_any_kind(*parent, &[IF, THEN, ELSE]))
        .last()
        .unwrap_or(node)
}

fn is_nested_if(tree: &Tree, node: Node) -> bool {
    [THEN, ELSE].into_iter().any(|kind| {
        tree.find_child(node, kind)
            .is_some_and(|branch| tree.is_kind(tree.first(branch), IF))
    })
}

fn needs_wrapping(tree: &Tree, branch: Node, multiline: bool) -> bool {
    let kind = tree.kind(branch);
    let next_is = |other| tree.is_kind(tree.next_code_leaf(branch), other);
    match kind {
        ELSE => !next_is(IF_KEYWORD),
        ELSE_KEYWORD if multiline => !next_is(IF_KEYWORD) && !next_is(LBRACE),
        _ => true,
    }
}

fn is_empty_branch(tree: &Tree, node: Node) -> bool {
    tree.is_leaf(node) && !tree.is_leaf_element(node)
}

fn is_space_before_comment(tree: &Tree, node: Node) -> bool {
    tree.is_white_space_without_newline(node)
        && tree
            .next_leaf(node)
            .is_some_and(|next| tree.is_part_of_comment(next))
}

fn first_node_to_wrap(tree: &Tree, branch: Node) -> Flow<Node> {
    let Some(block) = tree.find_child(branch, BLOCK) else {
        return Ok(branch);
    };
    tree.children(block)
        .find(|child| {
            tree.kind(*child) != LBRACE
                && !is_space_before_comment(tree, *child)
                && !tree.is_part_of_comment(*child)
        })
        .or_crash()
}

fn visit_comment(tree: &Tree, comment: Node, emitter: &mut Emitter) {
    let misplaced = [(RPAR, THEN), (THEN, ELSE_KEYWORD), (ELSE_KEYWORD, ELSE)]
        .into_iter()
        .any(|(after, before)| tree.between_code_siblings(comment, after, before));
    if misplaced {
        emitter.report(tree.start(comment), "No comment expected at this location");
    }
}

impl IfElseWrappingRule {
    fn wrap(&self, tree: &mut Tree, branch: Node, emitter: &mut Emitter) -> Flow {
        let target = first_node_to_wrap(tree, branch)?;
        let indent = if tree.is_kind(tree.next(target), RBRACE) {
            tree.indent(branch)
        } else {
            let parent = tree.parent(branch).or_crash()?;
            format!("{}{}", tree.indent(parent), self.indent)
        };
        let space = if tree.is_any_kind(target, &[THEN, ELSE, ELSE_KEYWORD]) {
            tree.prev_leaf(target).or_crash()?
        } else {
            target
        };
        if !tree.is_white_space_with_newline(space)
            && emitter.emit(tree.start(target), "Expected a newline")
        {
            if is_empty_branch(tree, target) && !tree.is_white_space(tree.prev(target)) {
                return Err(Crash);
            }
            tree.upsert_white_space_before(target, &indent);
        }
        Ok(())
    }

    fn visit_if(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let outer = outer_if(tree, node);
        let multiline = tree.text_contains(outer, '\n');
        let nested = is_nested_if(tree, outer);
        for kind in [THEN, ELSE_KEYWORD, ELSE] {
            let Some(branch) = tree.find_child(node, kind) else {
                continue;
            };
            if !multiline && tree.has_child(branch, BLOCK) {
                emitter.report(
                    tree.start(branch),
                    format!(
                        "A single line if-statement should be kept simple. The '{}' may not be wrapped in a block.",
                        kind.name()
                    ),
                );
            }
            if (multiline || nested) && needs_wrapping(tree, branch, multiline) {
                self.wrap(tree, branch, emitter)?;
            }
        }
        Ok(())
    }
}

impl Rule for IfElseWrappingRule {
    fn kinds(&self) -> KindSet {
        COMMENTS.or(KindSet::new(&[IF]))
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if kind == IF {
            return self.visit_if(tree, node, emitter);
        }
        if COMMENTS.contains(kind) && tree.is_kind(tree.parent(node), IF) {
            visit_comment(tree, node, emitter);
        }
        Ok(())
    }
}
