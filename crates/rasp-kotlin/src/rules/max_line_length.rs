use crate::config::{Config, Defaults, MAX_LINE_LENGTH_OFF};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    COMMA, IDENTIFIER, IMPORT_DIRECTIVE, KDOC, KindSet, PACKAGE_DIRECTIVE, STRING_TEMPLATE,
    WHITE_SPACE,
};
use crate::tree::{Node, Tree};

const IGNORED: KindSet = KindSet::new(&[PACKAGE_DIRECTIVE, IMPORT_DIRECTIVE]);

#[derive(Default)]
pub struct MaxLineLengthRule {
    max_line_length: usize,
    ignore_back_ticked_identifier: bool,
}

impl Rule for MaxLineLengthRule {
    fn before_first_node(&mut self, config: &Config) {
        self.max_line_length = config.max_line_length();
        self.ignore_back_ticked_identifier = config.boolean(
            "ktlint_ignore_back_ticked_identifier",
            &Defaults::all(false),
        );
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if self.max_line_length == MAX_LINE_LENGTH_OFF {
            emitter.stop();
            return Ok(());
        }
        if !tree.is_leaf_element(node)
            || tree.kind(node) == WHITE_SPACE
            || !starts_or_ends_line(tree, tree.next_leaf(node))
            || tree.is_part_of_comment(node) && tree.is_part_of(node, KDOC)
            || self.line_length(tree, node)? <= self.max_line_length
            || is_exempt(tree, node)
        {
            return Ok(());
        }
        let first = tree.leaves_on_line(node).next().or_crash()?;
        emitter.report(
            tree.start(first) + self.max_line_length + 1,
            format!("Exceeded max line length ({})", self.max_line_length),
        );
        Ok(())
    }
}

impl MaxLineLengthRule {
    fn line_length(&self, tree: &Tree, node: Node) -> Flow<usize> {
        if self.ignore_back_ticked_identifier {
            tree.line_length(
                tree.leaves_on_line(node)
                    .filter(|leaf| !is_back_ticked(tree, *leaf)),
            )
        } else {
            tree.line_length(tree.leaves_on_line(node))
        }
    }
}

fn is_back_ticked(tree: &Tree, leaf: Node) -> bool {
    tree.kind(leaf) == IDENTIFIER && tree.leaf_text(leaf).starts_with('`')
}

fn starts_or_ends_line(tree: &Tree, leaf: Option<Node>) -> bool {
    leaf.is_none_or(|leaf| tree.is_white_space_with_newline(leaf))
}

fn is_exempt(tree: &Tree, node: Node) -> bool {
    tree.is_part_of_any(node, &IGNORED)
        || is_part_of_raw_multiline_string(tree, node)
        || is_only_template_on_line(tree, node)
        || (tree.kind(node) == COMMA
            && tree
                .prev_leaf(node)
                .is_some_and(|leaf| is_only_template_on_line(tree, leaf)))
        || (tree.is_part_of_comment(node) && starts_or_ends_line(tree, tree.prev_leaf(node)))
}

fn is_part_of_raw_multiline_string(tree: &Tree, node: Node) -> bool {
    tree.find_parent(node, STRING_TEMPLATE)
        .is_some_and(|template| {
            tree.first(template)
                .is_some_and(|quote| tree.text(quote) == "\"\"\"")
                && tree.text_contains(template, '\n')
        })
}

fn is_only_template_on_line(tree: &Tree, node: Node) -> bool {
    tree.parent(node)
        .filter(|parent| tree.kind(*parent) == STRING_TEMPLATE)
        .is_some_and(|template| starts_or_ends_line(tree, tree.prev_leaf(template)))
}
