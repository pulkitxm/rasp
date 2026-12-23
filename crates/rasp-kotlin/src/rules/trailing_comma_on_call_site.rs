use crate::config::{Config, Defaults};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    COLLECTION_LITERAL_EXPRESSION, COMMA, FUNCTION_LITERAL, GT, INDICES, KindSet, RBRACKET, RPAR,
    TYPE_ARGUMENT_LIST, VALUE_ARGUMENT, VALUE_ARGUMENT_LIST,
};
use crate::tree::{Node, Tree};

const ALLOWED: Defaults<bool> = Defaults {
    invalid: true,
    official: true,
    intellij: true,
    android: false,
};

#[derive(Default)]
pub struct TrailingCommaOnCallSiteRule {
    allowed: bool,
}

fn closes_list(tree: &Tree, node: Node, parent: Node) -> bool {
    match (tree.kind(node), tree.kind(parent)) {
        (RBRACKET, COLLECTION_LITERAL_EXPRESSION | INDICES) | (GT, TYPE_ARGUMENT_LIST) => true,
        (RPAR, VALUE_ARGUMENT_LIST) => !tree.is_kind(tree.parent(parent), FUNCTION_LITERAL),
        _ => false,
    }
}

fn is_multiline(tree: &Tree, list: Node) -> bool {
    if tree.kind(list) != VALUE_ARGUMENT_LIST {
        return tree.text_contains(list, '\n');
    }
    tree.find_child(list, VALUE_ARGUMENT)
        .is_some_and(|argument| {
            tree.siblings(argument)
                .any(|sibling| tree.is_white_space_with_newline(sibling))
        })
}

impl Rule for TrailingCommaOnCallSiteRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[RBRACKET, GT, RPAR])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.allowed = config.boolean("ij_kotlin_allow_trailing_comma_on_call_site", &ALLOWED);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_any_kind(node, &[RBRACKET, GT, RPAR]) {
            return Ok(());
        }
        let parent = tree.parent(node).or_crash()?;
        if !closes_list(tree, node, parent) {
            return Ok(());
        }
        let is_multiline = is_multiline(tree, parent);
        let previous = tree.prev_code_leaf(node);
        if let Some(comma) = previous.filter(|previous| tree.kind(*previous) == COMMA) {
            let message = format!(
                "Unnecessary trailing comma before '{}'",
                tree.leaf_text(node)
            );
            if !(is_multiline && self.allowed) && emitter.emit(tree.start(comma), message) {
                tree.remove(comma);
            }
            return Ok(());
        }
        if !is_multiline || !self.allowed {
            return Ok(());
        }
        let previous = previous.or_crash()?;
        let message = format!("Missing trailing comma before '{}'", tree.leaf_text(node));
        if emitter.emit(tree.end(previous), message)
            && let Some(before) = tree
                .prev_code_sibling(node)
                .and_then(|sibling| tree.next(sibling))
        {
            let comma = tree.new_leaf(COMMA, ",");
            tree.insert_before(before, comma);
        }
        Ok(())
    }
}
