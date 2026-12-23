use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{BLOCK, CATCH, COMMENTS, FINALLY, Kind, KindSet, LBRACE, RBRACE, TRY};
use crate::tree::{Node, Tree};

const TRY_CATCH_FINALLY: &[Kind] = &[TRY, CATCH, FINALLY];

#[derive(Default)]
pub struct TryCatchFinallySpacingRule {
    indent: String,
}

fn starts_with_newline(tree: &Tree, node: Node) -> bool {
    tree.is_white_space(node) && tree.leaf_text(node).starts_with('\n')
}

fn check_clause(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    let name = if tree.kind(node) == CATCH {
        "catch"
    } else {
        "finally"
    };
    let leaf = tree
        .prev_leaf_where(node, |leaf| !tree.is_part_of_comment(leaf))
        .or_crash()?;
    if tree.leaf_text(leaf) == " " {
        return Ok(());
    }
    let message = format!("A single space is required before '{name}'");
    if emitter.emit(tree.start(node), message) {
        tree.upsert_white_space_before(node, " ");
    }
    Ok(())
}

impl TryCatchFinallySpacingRule {
    fn check_block(
        &self,
        tree: &mut Tree,
        block: Node,
        parent: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let opening = tree.find_child(block, LBRACE).or_crash()?;
        let next = tree
            .siblings(opening)
            .find(|sibling| !tree.is_part_of_comment(*sibling))
            .or_crash()?;
        if !starts_with_newline(tree, next)
            && emitter.emit(tree.start(opening) + 1, "Expected a newline after '{'")
        {
            let indent = format!("{}{}", tree.indent(parent), self.indent);
            tree.upsert_white_space_after(opening, &indent);
        }
        let closing = tree.find_child(block, RBRACE).or_crash()?;
        let previous = tree
            .siblings_before(closing)
            .find(|sibling| !tree.is_part_of_comment(*sibling))
            .or_crash()?;
        if !starts_with_newline(tree, previous)
            && emitter.emit(tree.start(closing), "Expected a newline before '}'")
        {
            let indent = tree.indent(parent);
            tree.upsert_white_space_before(closing, &indent);
        }
        Ok(())
    }
}

impl Rule for TryCatchFinallySpacingRule {
    fn kinds(&self) -> KindSet {
        COMMENTS.or(KindSet::new(&[BLOCK, CATCH, FINALLY]))
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let parent = tree
            .parent(node)
            .filter(|parent| tree.is_any_kind(*parent, TRY_CATCH_FINALLY));
        if parent.is_some() && tree.is_part_of_comment(node) {
            emitter.report(tree.start(node), "No comment expected at this location");
            return Ok(());
        }
        match (tree.kind(node), parent) {
            (BLOCK, Some(parent)) => self.check_block(tree, node, parent, emitter),
            (CATCH | FINALLY, _) => check_clause(tree, node, emitter),
            _ => Ok(()),
        }
    }
}
