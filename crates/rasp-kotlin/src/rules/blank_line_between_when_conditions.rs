use crate::config::{Config, Defaults};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{KindSet, WHEN, WHEN_ENTRY};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct BlankLineBetweenWhenConditions {
    add_blank_lines: bool,
}

pub(super) fn newlines(tree: &Tree, leaf: Node) -> usize {
    tree.leaf_text(leaf).matches('\n').count()
}

pub(super) fn contains_blank_line(tree: &Tree, node: Node) -> bool {
    tree.is_white_space(node) && newlines(tree, node) > 1
}

fn is_preceded_by_comment(tree: &Tree, entry: Node) -> bool {
    tree.siblings_before(entry)
        .find(|sibling| !tree.is_white_space(*sibling))
        .filter(|sibling| tree.is_part_of_comment(*sibling))
        .and_then(|comment| {
            tree.siblings_before(comment)
                .find(|sibling| tree.is_white_space(*sibling))
        })
        .is_some_and(|space| tree.text_contains(space, '\n'))
}

fn add_blank_line_before(tree: &mut Tree, entry: Node, emitter: &mut Emitter) -> Flow {
    let Some(previous) = tree.prev_code_leaf(entry) else {
        return Ok(());
    };
    let last = tree
        .leaves_including_self(previous)
        .take_while(|leaf| !tree.is_white_space_with_newline(*leaf))
        .last()
        .or_crash()?;
    if let Some(space) = tree.next_leaf(last)
        && !contains_blank_line(tree, space)
        && emitter.emit(
            tree.start(space) + 1,
            "Add a blank line between all when-conditions in case at least one multiline when-condition is found in the statement",
        )
    {
        let indent = format!("\n{}", tree.indent(entry));
        tree.upsert_white_space_before(space, &indent);
    }
    Ok(())
}

fn remove_blank_lines_before(tree: &mut Tree, entry: Node, emitter: &mut Emitter) {
    let space = tree
        .prev_code_sibling(entry)
        .map(|previous| tree.last_child_leaf_or_self(previous))
        .and_then(|leaf| tree.next_leaf_where(leaf, |next| tree.is_white_space(next)));
    if let Some(space) = space
        && contains_blank_line(tree, space)
        && emitter.emit(
            tree.start(space) + 1,
            "Unexpected blank lines between when-condition if all when-conditions are single lines",
        )
    {
        let indent = tree.indent(entry);
        tree.upsert_white_space_before(space, &indent);
    }
}

impl Rule for BlankLineBetweenWhenConditions {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHEN])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.add_blank_lines = config.boolean(
            "ij_kotlin_line_break_after_multiline_when_entry",
            &Defaults::all(true),
        );
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != WHEN {
            return Ok(());
        }
        let entries: Vec<Node> = tree
            .children(node)
            .filter(|child| tree.kind(*child) == WHEN_ENTRY)
            .collect();
        let add = self.add_blank_lines
            && entries.iter().any(|entry| {
                tree.text_contains(*entry, '\n') || is_preceded_by_comment(tree, *entry)
            });
        for entry in entries.into_iter().skip(1) {
            if add {
                add_blank_line_before(tree, entry, emitter)?;
            } else {
                remove_blank_lines_before(tree, entry, emitter);
            }
        }
        Ok(())
    }
}
