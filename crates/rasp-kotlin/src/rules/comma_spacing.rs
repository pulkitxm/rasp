use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{GT, RBRACKET, RPAR};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundCommaRule {
    careful: bool,
}

fn is_preceded_by_comment(tree: &Tree, space: Node) -> bool {
    tree.prev_leaf_where(space, |leaf| !tree.is_white_space(leaf))
        .is_some_and(|leaf| tree.is_part_of_comment(leaf))
}

fn move_before_comment(tree: &mut Tree, comma: Node) -> Flow {
    let statement = tree.prev_code_leaf(comma).or_crash()?;
    let copy = tree.copy(comma);
    tree.insert_after(statement, copy);
    if let Some(space) = tree
        .next_leaf(comma)
        .filter(|leaf| tree.is_white_space(*leaf))
    {
        tree.remove(space);
    }
    tree.remove(comma);
    Ok(())
}

impl Rule for SpacingAroundCommaRule {
    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_leaf_element(node)
            || tree.leaf_text(node) != ","
            || tree.is_part_of_string(node)
        {
            return Ok(());
        }
        let is_held = |tree: &Tree| self.careful && tree.is_part_of_comment(node);
        if let Some(space) = tree
            .prev_leaf(node)
            .filter(|leaf| tree.is_white_space(*leaf))
            && emitter.emit_unless(
                is_held(tree),
                tree.start(space),
                "Unexpected spacing before ','",
            )
        {
            if is_preceded_by_comment(tree, space) && tree.is_white_space_with_newline(space) {
                move_before_comment(tree, node)?;
            } else {
                tree.remove(space);
            }
        }
        if let Some(next) = tree.next_leaf(node)
            && !tree.is_white_space(next)
            && !tree.is_any_kind(next, &[RPAR, RBRACKET, GT])
            && emitter.emit_unless(
                is_held(tree),
                tree.start(node) + 1,
                "Missing spacing after ','",
            )
        {
            tree.upsert_white_space_after(node, " ");
        }
        Ok(())
    }
}
